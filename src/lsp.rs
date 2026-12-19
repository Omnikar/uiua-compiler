mod graph_view;
mod graph_builder;

use lsp_server::{Connection, ErrorCode, Message, Notification, Response};
use lsp_textdocument::{FullTextDocument, TextDocuments};
use lsp_types::{
    Diagnostic, DiagnosticSeverity, DidChangeTextDocumentParams, DidOpenTextDocumentParams,
    ExecuteCommandOptions, ExecuteCommandParams, MessageType, Position, PublishDiagnosticsParams,
    Range, ServerCapabilities, ShowMessageParams, TextDocumentSyncCapability, TextDocumentSyncKind,
    Uri, WorkDoneProgressOptions,
    notification::{Notification as _, ShowMessage},
    request::{ExecuteCommand, Request},
};

use crate::{
    analysis::{self, construct_tir, error::Msg},
    data_flow::{self, construct_uir},
    lsp::graph_builder::Graph,
    uir,
};
use graph_view::Viewer;

#[derive(thiserror::Error, Debug)]
pub enum LspError {
    #[error("The compiler panicked")]
    CompilerPanicked,
    #[error("{0}")]
    Other(#[from] Box<dyn std::error::Error>),
}

impl LspError {
    fn other<E: std::error::Error + 'static>(err: E) -> Self {
        Self::Other(Box::new(err))
    }
}

pub fn run_lsp(open_viewer: bool) -> Result<(), LspError> {
    let (connection, io_threads) = Connection::stdio();

    let capabilities = ServerCapabilities {
        text_document_sync: Some(TextDocumentSyncCapability::Kind(
            TextDocumentSyncKind::INCREMENTAL,
        )),
        execute_command_provider: Some(ExecuteCommandOptions {
            commands: vec![
                concat!(env!("CARGO_BIN_NAME"), ".start_graph_view").to_owned(),
                concat!(env!("CARGO_BIN_NAME"), ".open_graph_view").to_owned(),
            ],
            work_done_progress_options: WorkDoneProgressOptions::default(),
        }),
        ..Default::default()
    };

    connection
        .initialize(serde_json::to_value(capabilities).unwrap())
        .map_err(LspError::other)?;

    let mut documents = TextDocuments::new();

    let mut viewer = if open_viewer {
        let viewer = Viewer::new();
        let _ = viewer.open();
        Some(viewer)
    } else {
        None
    };

    for msg in &connection.receiver {
        match handle_message(msg, &mut documents, &connection, &mut viewer) {
            Ok(should_exit) => {
                if should_exit {
                    break;
                }
            }
            Err(LspError::CompilerPanicked) => {}
            Err(e) => eprintln!("{e}"),
        }
    }

    drop(connection);
    io_threads.join().map_err(LspError::other)?;

    Ok(())
}

fn handle_message(
    msg: Message,
    documents: &mut TextDocuments,
    connection: &Connection,
    viewer: &mut Option<Viewer>,
) -> Result<bool, LspError> {
    match msg {
        Message::Request(request) => {
            if connection
                .handle_shutdown(&request)
                .map_err(LspError::other)?
            {
                return Ok(true);
            }

            let response = if request.method == ExecuteCommand::METHOD {
                let (id, params) = request
                    .extract::<ExecuteCommandParams>(ExecuteCommand::METHOD)
                    .unwrap();
                match params.command.as_str().strip_prefix(env!("CARGO_BIN_NAME")) {
                    Some(cmd @ (".start_graph_view" | ".open_graph_view")) => {
                        let viewer = viewer.get_or_insert_with(Viewer::new);
                        if cmd == ".open_graph_view" {
                            let _ = viewer.open();
                        }
                        let notification = Notification::new(
                            ShowMessage::METHOD.to_owned(),
                            ShowMessageParams {
                                typ: MessageType::INFO,
                                message: viewer.url.clone(),
                            },
                        );
                        let _ = connection.sender.send(Message::Notification(notification));
                        Response::new_ok(id, serde_json::Value::Null)
                    }
                    _ => Response::new_err(
                        id,
                        ErrorCode::MethodNotFound as i32,
                        format!("Command does not exist: {}", params.command),
                    ),
                }
            } else {
                Response::new_err(
                    request.id,
                    ErrorCode::MethodNotFound as i32,
                    format!("Unsupported request: {}", request.method),
                )
            };

            connection
                .sender
                .send(response.into())
                .map_err(LspError::other)?;
        }
        Message::Response(_response) => {}
        Message::Notification(notification) => {
            documents.listen(&notification.method, &notification.params);
            match &*notification.method {
                "textDocument/didOpen" => {
                    let params: DidOpenTextDocumentParams = notification
                        .extract("textDocument/didOpen")
                        .map_err(LspError::other)?;

                    let uri = &params.text_document.uri;
                    let Some(doc) = documents.get_document(uri) else {
                        return Ok(false);
                    };

                    run_analysis_routines(doc, uri.clone(), None, connection, viewer)?;
                }
                "textDocument/didChange" => {
                    let params: DidChangeTextDocumentParams = notification
                        .extract("textDocument/didChange")
                        .map_err(LspError::other)?;

                    let Some(last_change) = params.content_changes.into_iter().last() else {
                        return Ok(false);
                    };

                    let uri = &params.text_document.uri;
                    let Some(doc) = documents.get_document(uri) else {
                        return Ok(false);
                    };

                    run_analysis_routines(doc, uri.clone(), last_change.range, connection, viewer)?;
                }
                "exit" => return Ok(true),
                _ => {}
            }
        }
    }

    Ok(false)
}

fn loc_to_pos(loc: uiua::Loc) -> Position {
    Position {
        line: loc.line.saturating_sub(1).into(),
        character: loc.col.saturating_sub(1).into(),
    }
}

fn range_intersects_codespan(range: Range, span: &uiua::CodeSpan) -> bool {
    span.contains_line_col(
        range.start.line as usize + 1,
        range.start.character as usize + 1,
    ) || span.contains_line_col(
        range.end.line as usize + 1,
        range.end.character as usize + 1,
    )
}

fn catch_panic<Out>(f: impl FnOnce() -> Out + std::panic::UnwindSafe) -> Result<Out, LspError> {
    let panic_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let result = std::panic::catch_unwind(f).map_err(|_| LspError::CompilerPanicked);
    std::panic::set_hook(panic_hook);
    result
}

fn run_analysis_routines(
    doc: &FullTextDocument,
    uri: Uri,
    change_range: Option<Range>,
    connection: &Connection,
    viewer: &mut Option<Viewer>,
) -> Result<(), LspError> {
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

    let code = doc.get_content(None);

    let mut diags = Vec::new();

    if let Some(uir) = match catch_panic(|| {
        uiua::Compiler::with_backend(uiua::NativeSys)
            .pre_eval_mode(uiua::PreEvalMode::Lazy)
            .load_str(code)
            .map_err(data_flow::Error::from)
            .and_then(|compiler| construct_uir(&compiler.finish()))
    })? {
        Ok(uir) => Some(uir),
        Err(data_flow::Error::UiuaError(err)) => {
            if let uiua::UiuaErrorKind::Run { message, .. } = *err.kind
                && let Some(span) = message.span.code()
            {
                diags.push(mk_diag(&span, message.value, DiagnosticSeverity::ERROR));
            }
            None
        }
        Err(_) => None,
    } {
        if let Some(viewer) = viewer
            && let Some(dot) = make_graph_view(&uir, change_range)
        {
            let _ = viewer.update_text(dot);
        }

        let tir_result = catch_panic(|| construct_tir(&uir));

        if let Ok(Err(analysis::Error::FancyError(err))) = tir_result
            && let Some(span) = err.span.clone().code()
        {
            let (parent_msg, source_msg, input_msgs) = err.messages();

            diags.push(mk_diag(&span, parent_msg, DiagnosticSeverity::ERROR));
            diags.push(mk_diag(
                &span,
                source_msg.plain(),
                DiagnosticSeverity::INFORMATION,
            ));

            for (input_span, input_msg) in err.input_spans.iter().cloned().zip(input_msgs) {
                if let Some(input_span) = input_span.code()
                    && input_span.src == uiua::InputSrc::Str(0)
                {
                    diags.push(mk_diag(
                        &input_span,
                        input_msg.plain(),
                        DiagnosticSeverity::INFORMATION,
                    ));
                }
            }
        }
    }

    publish_diagnostics(diags, uri, doc.version(), connection)?;

    Ok(())
}

fn publish_diagnostics(
    diagnostics: Vec<Diagnostic>,
    uri: Uri,
    version: i32,
    connection: &Connection,
) -> Result<(), LspError> {
    let params = PublishDiagnosticsParams::new(uri, diagnostics, Some(version));

    let notification = Notification::new("textDocument/publishDiagnostics".to_owned(), params);

    connection
        .sender
        .send(notification.into())
        .map_err(LspError::other)?;

    Ok(())
}

fn display_uir_node(node: &crate::uir::Node) -> String {
    use crate::uir::Node as N;
    use crate::uir::Prim as P;
    match node {
        N::Input | N::Output => String::new(),
        N::Constant(value) => value.to_string(),
        N::FuncPrim(prim) => match prim {
            P::Prim(prim) => prim.to_string(),
            // TODO
            P::Impl(impl_prim) => format!("{impl_prim:?}"),
        },
        N::ModPrim(prim, functions) => match prim {
            P::Prim(prim) => match functions
                .iter()
                .map(|func| {
                    if func.graph.node_count() == 3 {
                        for node in func.graph.node_weights() {
                            if !matches!(node, N::Input | N::Output) {
                                return Some(display_uir_node(node));
                            }
                        }
                        None
                    } else {
                        None
                    }
                })
                .collect::<Option<String>>()
            {
                Some(funcs_str) => format!("{prim}{funcs_str}"),
                None => format!("{prim}(…)"),
            },
            // TODO
            P::Impl(impl_prim) => format!("{impl_prim:?}(…)"),
        },
        N::Call(function) => match &function.id {
            uiua::FunctionId::Primitive(prim) => prim.to_string(),
            uiua::FunctionId::Named(name) => name.to_string(),
            _ => String::new(),
        },
        N::CoupleN { n, boxed } => format!(
            "{}{}",
            if *boxed { '□' } else { '⊟' },
            uiua::SUBSCRIPT_DIGITS[*n]
        ),
        N::FormatString {
            parts,
            pattern_match,
        } => format!(
            r#"{}$"{}""#,
            if *pattern_match { "°" } else { "" },
            parts.join("_")
        ),
    }
}

fn collect_funcs_spans(uir: &uir::Uir) -> Vec<(&uir::Function, Vec<uiua::CodeSpan>)> {
    let mut funcs = Vec::new();

    for binding in &uir.bindings {
        collect_funcs_spans_rec(&binding.func, &mut funcs);
    }
    if let Some((main, _)) = &uir.main {
        collect_funcs_spans_rec(main, &mut funcs);
    }

    funcs
        .into_iter()
        .map(|(func, span_idxs)| {
            (
                func,
                span_idxs
                    .into_iter()
                    .filter_map(|span_i| uir.spans[span_i].clone().code())
                    .collect(),
            )
        })
        .collect()
}

fn collect_funcs_spans_rec<'a>(
    func: &'a uir::Function,
    vec: &mut Vec<(&'a uir::Function, Vec<usize>)>,
) {
    let mut spans = Vec::new();

    for node_idx in func.graph.node_indices() {
        use uir::Node as N;
        match &func.graph[node_idx] {
            N::Constant(_) | N::FuncPrim(_) | N::Call(_)
                if let Some(span_i) = func.spans.get(&node_idx) =>
            {
                spans.push(*span_i);
            }
            N::ModPrim(_, functions) => {
                for subfunc in functions {
                    collect_funcs_spans_rec(subfunc, vec);
                }
                if let Some(span_i) = func.spans.get(&node_idx) {
                    spans.push(*span_i);
                }
            }
            _ => {}
        }
    }

    vec.push((func, spans));
}

fn make_graph_view(uir: &uir::Uir, change_range: Option<Range>) -> Option<String> {
    let func = change_range
        .and_then(|change_range| {
            let funcs_spans = collect_funcs_spans(uir);
            funcs_spans.into_iter().find_map(|(func, spans)| {
                spans
                    .into_iter()
                    .any(|span| range_intersects_codespan(change_range, &span))
                    .then_some(func)
            })
        })
        .or(uir.main.as_ref().map(|(func, _)| func))?;

    let mut graph = Graph::new();
    let mut node_mapping = std::collections::HashMap::new();
    let mut outs_counts = std::collections::HashMap::new();
    let mut ins_counts = std::collections::HashMap::new();
    for node_idx in func.graph.node_indices() {
        let label = display_uir_node(&func.graph[node_idx]);
        let new_node_id = graph.add_node(
            label,
            format!("{:?}", func.graph[node_idx])
                .chars()
                .filter(char::is_ascii_alphanumeric)
                .collect::<String>(),
        );
        node_mapping.insert(node_idx, new_node_id);

        let n_outs = func
            .graph
            .edges_directed(node_idx, petgraph::Direction::Incoming)
            .map(|e| e.weight().0)
            .max()
            .map_or(0, |x| x + 1);
        outs_counts.insert(node_idx, n_outs);
        let n_ins = func.graph.edges(node_idx).count();
        ins_counts.insert(node_idx, n_ins);
    }

    for edge_idx in func.graph.edge_indices() {
        let (receiver, source) = func.graph.edge_endpoints(edge_idx).unwrap();
        let n_outs = outs_counts[&source];
        let n_ins = ins_counts[&receiver];
        let (out_i, in_i) = func.graph[edge_idx];
        let port_pos = |num: usize, i: usize| {
            let i: isize = i.try_into().unwrap();
            let num: isize = num.try_into().unwrap();
            let mut x = i - num / 2;
            if num % 2 == 0 && x >= 0 {
                x += 1;
            }
            x
        };
        let a = node_mapping[&source].clone();
        let b = node_mapping[&receiver].clone();
        graph.add_edge(a, b, port_pos(n_outs, out_i), port_pos(n_ins, in_i));
    }

    Some(graph.dot_str())
}
