use std::thread::{self};

use axum::{
    Router,
    extract::{
        State,
        ws::{Message, WebSocket, WebSocketUpgrade},
    },
    response::{Html, IntoResponse},
    routing::get,
};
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
    Html(INDEX)
}

const INDEX: &str = r#"
<!DOCTYPE html>
<html>
    <head>
        <title>uiuac-lsp</title>
         <style>
            html, body {
                margin: 0;
                padding: 0;
                width: 100%;
                height: 100%;
                overflow: hidden;
            }
            svg {
                position: fixed;
                top: 0;
                left: 0;
                width: 100vw;
                height: 100vh;
                display: block;
            }
        </style>
    </head>
    <body>
        <svg></svg>
        <script>
            const ws = new WebSocket(`/ws`);
            ws.onmessage = (event) => {
                const s = document.querySelector("svg");
                s.outerHTML = event.data;
            };
        </script>
    </body>
</html>
"#;

const NO_SVG: &str = r#"<svg><text x="20" y="40">No informationt to display.</text></svg>"#;
