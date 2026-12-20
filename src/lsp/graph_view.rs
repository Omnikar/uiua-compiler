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
    server: Option<ViewServer>,
    port: Option<u16>,
}
impl Viewer {
    pub fn new(port: Option<u16>) -> Self {
        Self { server: None, port }
    }
    pub fn start(&mut self) {
        self.server
            .get_or_insert_with(|| ViewServer::new(self.port));
    }
    pub fn open(&mut self) -> std::io::Result<()> {
        self.start();
        self.server.as_ref().unwrap().open()
    }
    pub fn url(&self) -> Option<String> {
        self.server.as_ref().map(|x| x.url.clone())
    }
    pub fn update_text(&self, text: String) -> Result<(), watch::error::SendError<Option<String>>> {
        self.server.as_ref().map_or(Ok(()), |x| x.update_text(text))
    }
}

pub struct ViewServer {
    pub url: String,
    text: watch::Sender<Option<String>>,
    kill: Option<oneshot::Sender<()>>,
}
impl ViewServer {
    pub fn new(port: Option<u16>) -> Self {
        let (text_tx, text_rx) = watch::channel(None);
        let (kill_tx, kill_rx) = oneshot::channel::<()>();
        let (port_tx, port_rx) = oneshot::channel::<u16>();
        thread::spawn(move || {
            let rt = Runtime::new().unwrap();
            rt.block_on(async {
                let app = Router::new()
                    .route("/", get(handshake))
                    .route("/ws", get(ws_requested))
                    .route("/d3-graphviz.js", get(d3_gv_js))
                    .route("/d3.js", get(d3_js))
                    .route("/graphviz.js", get(wasm_gv_js))
                    .route("/Uiua386.ttf", get(uiua_386_ttf))
                    .with_state(text_rx);
                let listener =
                    tokio::net::TcpListener::bind(format!("0.0.0.0:{}", port.unwrap_or(0)))
                        .await
                        .unwrap();
                port_tx.send(listener.local_addr().unwrap().port()).unwrap();
                axum::serve(listener, app)
                    .with_graceful_shutdown(async move {
                        let _ = kill_rx.await;
                    })
                    .await
                    .unwrap();
            });
        });
        let port = port_rx.blocking_recv().unwrap();
        Self {
            url: format!("http://localhost:{port}"),
            text: text_tx,
            kill: Some(kill_tx),
        }
    }

    pub fn update_text(&self, text: String) -> Result<(), watch::error::SendError<Option<String>>> {
        self.text.send(Some(text))
    }

    pub fn open(&self) -> std::io::Result<()> {
        open::that(&self.url)
    }
}
impl Drop for ViewServer {
    fn drop(&mut self) {
        let _ = self.kill.take().map(|x| x.send(()));
    }
}
async fn ws_requested(
    ws: WebSocketUpgrade,
    State(text_rx): State<watch::Receiver<Option<String>>>,
) -> impl IntoResponse {
    ws.on_upgrade(move |socket| handle_socket(socket, text_rx))
}

async fn handle_socket(mut socket: WebSocket, mut text_rx: watch::Receiver<Option<String>>) {
    loop {
        let current_text = text_rx
            .borrow_and_update()
            .clone()
            .unwrap_or(NO_CONTENT.into());
        if socket
            .send(Message::Text(current_text.into()))
            .await
            .is_err()
        {
            break;
        }
        if text_rx.changed().await.is_err() {
            break;
        }
    }
}

async fn handshake() -> impl IntoResponse {
    Html(include_str!("graph-view.html"))
}

async fn d3_js() -> impl IntoResponse {
    let code = include_str!(concat!(env!("OUT_DIR"), "/external-deps/d3.js"));
    ([(header::CONTENT_TYPE, "application/javascript")], code)
}
async fn wasm_gv_js() -> impl IntoResponse {
    let code = include_str!(concat!(env!("OUT_DIR"), "/external-deps/graphviz.js"));
    ([(header::CONTENT_TYPE, "application/javascript")], code)
}
async fn d3_gv_js() -> impl IntoResponse {
    let code = include_str!(concat!(env!("OUT_DIR"), "/external-deps/d3-graphviz.js"));
    ([(header::CONTENT_TYPE, "application/javascript")], code)
}
async fn uiua_386_ttf() -> impl IntoResponse {
    let code = include_bytes!(concat!(env!("OUT_DIR"), "/external-deps/Uiua386.ttf"));
    ([(header::CONTENT_TYPE, "font/ttf")], code)
}

const NO_CONTENT: &str = r#"<text><text x="20" y="40">No information to display.</text></text>"#;
