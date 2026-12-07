use std::collections::HashMap;

use lsp_server::{Connection, ErrorCode, Message, Notification, Response};
use lsp_types::{
    Diagnostic, DiagnosticSeverity, DidChangeTextDocumentParams, DidCloseTextDocumentParams,
    DidOpenTextDocumentParams, Position, PublishDiagnosticsParams, Range, ServerCapabilities,
    TextDocumentSyncCapability, TextDocumentSyncKind, Uri,
};

use crate::{
    analysis::{self, construct_tir, error::Msg},
    data_flow::{self, construct_uir},
};

struct Document {
    version: i32,
    text: String,
}

pub fn run_lsp() -> Result<(), Box<dyn std::error::Error>> {
    let (connection, io_threads) = Connection::stdio();

    let capabilities = ServerCapabilities {
        text_document_sync: Some(TextDocumentSyncCapability::Kind(TextDocumentSyncKind::FULL)),
        ..Default::default()
    };

    connection.initialize(serde_json::to_value(capabilities)?)?;

    let mut documents = HashMap::new();

    for msg in &connection.receiver {
        match handle_message(msg, &mut documents, &connection) {
            Ok(should_exit) => {
                if should_exit {
                    break;
                }
            }
            Err(e) => eprintln!("{e}"),
        }
    }

    drop(connection);
    io_threads.join()?;

    Ok(())
}

fn handle_message(
    msg: Message,
    documents: &mut HashMap<Uri, Document>,
    connection: &Connection,
) -> Result<bool, Box<dyn std::error::Error>> {
    match msg {
        Message::Request(request) => {
            if connection.handle_shutdown(&request)? {
                return Ok(true);
            }

            let response = Response::new_err(
                request.id,
                ErrorCode::MethodNotFound as i32,
                format!("Unsupported request: {}", request.method),
            );

            connection.sender.send(response.into())?;
        }
        Message::Response(_response) => {}
        Message::Notification(notification) => match &*notification.method {
            "textDocument/didOpen" => {
                let params: DidOpenTextDocumentParams =
                    notification.extract("textDocument/didOpen")?;

                let doc = params.text_document;

                let diagnostics = analyze(&doc.text)?;

                documents.insert(
                    doc.uri.clone(),
                    Document {
                        version: doc.version,
                        text: doc.text,
                    },
                );

                publish_diagnostics(diagnostics, doc.uri, doc.version, connection)?;
            }
            "textDocument/didChange" => {
                let params: DidChangeTextDocumentParams =
                    notification.extract("textDocument/didChange")?;

                let doc = &params.text_document;

                let Some(change) = params.content_changes.into_iter().last() else {
                    return Ok(false);
                };

                let Some(stored_doc) = documents.get_mut(&doc.uri) else {
                    return Ok(false);
                };

                stored_doc.text = change.text;
                stored_doc.version = doc.version;

                let diagnostics = analyze(&stored_doc.text)?;
                publish_diagnostics(diagnostics, doc.uri.clone(), doc.version, connection)?;
            }
            "textDocument/didClose" => {
                let params: DidCloseTextDocumentParams =
                    notification.extract("textDocument/didClose")?;

                documents.remove(&params.text_document.uri);
            }
            "exit" => return Ok(true),
            _ => {}
        },
    }

    Ok(false)
}

#[derive(thiserror::Error, Debug)]
#[error("The compiler panicked")]
struct CompilerPanicked;

fn analyze(text: &str) -> Result<Vec<Diagnostic>, Box<dyn std::error::Error>> {
    match std::panic::catch_unwind(|| analyze_inner(text)) {
        Ok(res) => res,
        Err(_) => Err(Box::new(CompilerPanicked)),
    }
}

fn analyze_inner(text: &str) -> Result<Vec<Diagnostic>, Box<dyn std::error::Error>> {
    let loc_to_pos = |loc: uiua::Loc| Position {
        line: loc.line.saturating_sub(1) as u32,
        character: loc.col.saturating_sub(1) as u32,
    };

    let mk_diag = |span: &uiua::CodeSpan, msg: String, severity| Diagnostic {
        range: Range {
            start: loc_to_pos(span.start),
            end: loc_to_pos(span.end),
        },
        severity: Some(severity),
        code: None,
        code_description: None,
        source: None,
        message: msg,
        related_information: None,
        tags: None,
        data: None,
    };

    let uir = match uiua::Compiler::with_backend(uiua::NativeSys)
        .pre_eval_mode(uiua::PreEvalMode::Lazy)
        .load_str(text)
        .map_err(data_flow::Error::from)
        .and_then(|compiler| construct_uir(&compiler.finish()))
    {
        Ok(result) => result,
        Err(data_flow::Error::UiuaError(err)) => {
            return Ok(
                if let uiua::UiuaErrorKind::Run { message, .. } = *err.kind
                    && let Some(span) = message.span.code()
                {
                    let diag = mk_diag(&span, message.value, DiagnosticSeverity::ERROR);
                    vec![diag]
                } else {
                    Vec::new()
                },
            );
        }
        _ => return Ok(Vec::new()),
    };

    let tir = construct_tir(&uir);

    let mut diagnostics = Vec::new();
    if let Err(analysis::Error::FancyError(err)) = tir
        && let Some(span) = err.span.clone().code()
    {
        let (parent_msg, source_msg, input_msgs) = err.messages();

        diagnostics.push(mk_diag(&span, parent_msg, DiagnosticSeverity::ERROR));
        diagnostics.push(mk_diag(
            &span,
            source_msg.plain(),
            DiagnosticSeverity::INFORMATION,
        ));

        for (input_span, input_msg) in err.input_spans.iter().cloned().zip(input_msgs) {
            if let Some(input_span) = input_span.code()
                && input_span.src == uiua::InputSrc::Str(0)
            {
                diagnostics.push(mk_diag(
                    &input_span,
                    input_msg.plain(),
                    DiagnosticSeverity::INFORMATION,
                ));
            };
        }
    }

    Ok(diagnostics)
}

fn publish_diagnostics(
    diagnostics: Vec<Diagnostic>,
    uri: Uri,
    version: i32,
    connection: &Connection,
) -> Result<(), Box<dyn std::error::Error>> {
    let params = PublishDiagnosticsParams::new(uri, diagnostics, Some(version));

    let notification = Notification::new("textDocument/publishDiagnostics".to_owned(), params);

    connection.sender.send(notification.into())?;

    Ok(())
}
