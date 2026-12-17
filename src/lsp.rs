mod graph_view;

use lsp_server::{Connection, ErrorCode, Message, Notification, Response};
use lsp_textdocument::TextDocuments;
use lsp_types::{
    Diagnostic, DiagnosticSeverity, DidChangeTextDocumentParams, DidOpenTextDocumentParams,
    ExecuteCommandOptions, ExecuteCommandParams, Position, PublishDiagnosticsParams, Range,
    ServerCapabilities, TextDocumentSyncCapability, TextDocumentSyncKind, Uri,
    WorkDoneProgressOptions,
    request::{ExecuteCommand, Request},
};

use crate::{
    analysis::{self, construct_tir, error::Msg},
    data_flow::{self, construct_uir},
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

pub fn run_lsp(run_viewer: bool) -> Result<(), LspError> {
    let (connection, io_threads) = Connection::stdio();

    let capabilities = ServerCapabilities {
        text_document_sync: Some(TextDocumentSyncCapability::Kind(
            TextDocumentSyncKind::INCREMENTAL,
        )),
        execute_command_provider: Some(ExecuteCommandOptions {
            commands: vec![concat!(env!("CARGO_BIN_NAME"), ".open_graph_view").to_owned()],
            work_done_progress_options: WorkDoneProgressOptions::default(),
        }),
        ..Default::default()
    };

    connection
        .initialize(serde_json::to_value(capabilities).unwrap())
        .map_err(LspError::other)?;

    let mut documents = TextDocuments::new();

    let mut viewer = run_viewer.then(Viewer::new);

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
                match params.command.as_str() {
                    "uiuac.open_graph_view" => {
                        *viewer = Some(Viewer::new());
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

                    let doc = params.text_document;

                    let diagnostics = analyze(&doc.text);

                    if let Ok(diagnostics) = diagnostics {
                        publish_diagnostics(diagnostics, doc.uri, doc.version, connection)?;
                    }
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

                    let content = doc.get_content(None);

                    if let Some(vw) = viewer
                        && let Some(svg) = data_flow(content, last_change.range)
                    {
                        let _ = vw.update_svg(svg);
                    }

                    if let Ok(diagnostics) = analyze(content) {
                        publish_diagnostics(diagnostics, uri.clone(), doc.version(), connection)?;
                    }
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

fn analyze(text: &str) -> Result<Vec<Diagnostic>, LspError> {
    let panic_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let result =
        std::panic::catch_unwind(|| analyze_inner(text)).map_err(|_| LspError::CompilerPanicked);
    std::panic::set_hook(panic_hook);
    result
}

fn analyze_inner(text: &str) -> Vec<Diagnostic> {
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
            return if let uiua::UiuaErrorKind::Run { message, .. } = *err.kind
                && let Some(span) = message.span.code()
            {
                let diag = mk_diag(&span, message.value, DiagnosticSeverity::ERROR);
                vec![diag]
            } else {
                Vec::new()
            };
        }
        _ => return Vec::new(),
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
            }
        }
    }

    diagnostics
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
            P::Impl(impl_prim) => format!("{impl_prim:?}(…)"),
        },
        N::Call(function) => match &function.id {
            uiua::FunctionId::Primitive(prim) => prim.to_string(),
            uiua::FunctionId::Named(name) => name.to_string(),
            _ => String::new(),
        },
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

pub fn data_flow(text: &str, change_range: Option<Range>) -> Option<String> {
    use graphlay::{Edge, GraphBuilder, LayoutOptions, Node, PortHint, Size, layout, svg};

    let uir = uiua::Compiler::with_backend(uiua::NativeSys)
        .pre_eval_mode(uiua::PreEvalMode::Lazy)
        .load_str(text)
        .map_err(data_flow::Error::from)
        .and_then(|compiler| construct_uir(&compiler.finish()))
        .ok()?;

    let func = change_range
        .and_then(|change_range| {
            let funcs_spans = collect_funcs_spans(&uir);
            funcs_spans.into_iter().find_map(|(func, spans)| {
                spans
                    .into_iter()
                    .any(|span| range_intersects_codespan(change_range, &span))
                    .then_some(func)
            })
        })
        .or(uir.main.as_ref().map(|(func, _)| func))?;

    let mut builder = GraphBuilder::new();

    let mut node_mapping = std::collections::HashMap::new();
    let mut outs_counts = std::collections::HashMap::new();
    let mut ins_counts = std::collections::HashMap::new();
    for node_idx in func.graph.node_indices() {
        let label = display_uir_node(&func.graph[node_idx]);
        let new_node_id = builder.add_node(Node {
            size: Size::new(120.0, 52.0),
            key: Some(label),
            ..Default::default()
        });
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
        #[expect(clippy::cast_precision_loss)]
        let port_pos = |num: usize, i: usize| {
            let num = num as f64 - 1.0;
            let i = i as f64;
            0.6 * 2.0 * (i - num / 2.0) / num.max(1.0)
        };

        let a = node_mapping[&source];
        let b = node_mapping[&receiver];
        builder.add_edge(Edge {
            source_port: Some(PortHint::Offset {
                side: graphlay::Side::Bottom,
                t: port_pos(n_outs, out_i),
            }),
            target_port: Some(PortHint::Offset {
                side: graphlay::Side::Top,
                t: port_pos(n_ins, in_i),
            }),
            ..Edge::new(a, b)
        });
    }

    let graph = builder.build();

    let mut options = LayoutOptions::layered_default();
    options.direction = graphlay::Direction::TopBottom;
    // options.wrap.viewport_aspect = 16.0 / 9.0;
    // options.tuning.wrap.min_gain = 1.05;
    // options.tuning.wrap.max_rows = 6;
    options.coords.branch_style = graphlay::BranchStyle::Symmetric;
    options.coords.branch_bands = false;
    options.effort = graphlay::Effort::Thorough;
    // options.seed = 0;
    let mut drawing = layout(&graph, &options).unwrap();
    // for placement in &drawing.nodes {
    //     eprintln!(
    //         "({:.0}, {:.0}) in layer {:?}",
    //         placement.center.x, placement.center.y, placement.rank
    //     );
    // }
    // for route in &drawing.edges {
    //     eprintln!("{:?}: {} points", route.kind, route.points.len());
    // }
    let y_sum = drawing.bounds.min.y + drawing.bounds.max.y;

    for node in &mut drawing.nodes {
        node.center.y = y_sum - node.center.y;
    }

    for edge in &mut drawing.edges {
        for point in &mut edge.points {
            point.y = y_sum - point.y;
        }
    }

    let scene = svg::sketch_scene(&graph, &drawing, &svg::SketchOptions::default());
    let output = svg::render(
        &scene,
        &svg::Theme::default(),
        &svg::HeuristicMeasurer::new(),
    );

    Some(output)
}
