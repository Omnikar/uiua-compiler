use axum::{
    Router,
    extract::{
        State,
        ws::{Message, WebSocket, WebSocketUpgrade},
    },
    http::header,
    response::{Html, IntoResponse},
    routing::get,
};
use std::thread;
use tokio::{
    runtime::Runtime,
    sync::{oneshot, watch},
};

pub struct Viewer {
    svg: watch::Sender<Option<String>>,
    kill: Option<oneshot::Sender<()>>,
}
impl Viewer {
    pub fn new() -> Self {
        let (svg_tx, svg_rx) = watch::channel(None);
        let (kill_tx, kill_rx) = oneshot::channel::<()>();
        thread::spawn(move || {
            let rt = Runtime::new().unwrap();
            rt.block_on(async {
                let app = Router::new()
                    .route("/", get(handshake))
                    .route("/ws", get(ws_requested))
                    .route("/d3-graphviz.js", get(d3_gv_js))
                    .route("/d3.js", get(d3_js))
                    .route("/graphviz.js", get(wasm_gv_js))
                    .with_state(svg_rx);
                let listener = tokio::net::TcpListener::bind("0.0.0.0:3000").await.unwrap();
                open::that("http://localhost:3000").unwrap();
                axum::serve(listener, app)
                    .with_graceful_shutdown(async move {
                        let _ = kill_rx.await;
                    })
                    .await
                    .unwrap();
            });
        });
        Self {
            svg: svg_tx,
            kill: Some(kill_tx),
        }
    }

    pub fn update_svg(&self, svg: String) -> Result<(), watch::error::SendError<Option<String>>> {
        self.svg.send(Some(svg))
    }
}
impl Drop for Viewer {
    fn drop(&mut self) {
        let _ = self.kill.take().map(|x| x.send(()));
    }
}
async fn ws_requested(
    ws: WebSocketUpgrade,
    State(svg_rx): State<watch::Receiver<Option<String>>>,
) -> impl IntoResponse {
    ws.on_upgrade(move |socket| handle_socket(socket, svg_rx))
}

async fn handle_socket(mut socket: WebSocket, mut svg_rx: watch::Receiver<Option<String>>) {
    loop {
        let current_svg = svg_rx.borrow_and_update().clone().unwrap_or(NO_SVG.into());
        if socket
            .send(Message::Text(current_svg.into()))
            .await
            .is_err()
        {
            break;
        }
        if svg_rx.changed().await.is_err() {
            break;
        }
    }
}

async fn handshake() -> impl IntoResponse {
    Html(include_str!("graph-view.html"))
}

async fn d3_js() -> impl IntoResponse {
    let code = include_str!(concat!(env!("OUT_DIR"), "/js/d3.js"));
    ([(header::CONTENT_TYPE, "application/javascript")], code)
}
async fn wasm_gv_js() -> impl IntoResponse {
    let code = include_str!(concat!(env!("OUT_DIR"), "/js/graphviz.js"));
    ([(header::CONTENT_TYPE, "application/javascript")], code)
}
async fn d3_gv_js() -> impl IntoResponse {
    let code = include_str!(concat!(env!("OUT_DIR"), "/js/d3-graphviz.js"));
    ([(header::CONTENT_TYPE, "application/javascript")], code)
}

const NO_SVG: &str = r#"<svg><text x="20" y="40">No information to display.</text></svg>"#;
