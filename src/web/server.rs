use anyhow::Result;
use axum::{
    Json, Router,
    extract::{
        State, WebSocketUpgrade,
        ws::{Message, WebSocket},
    },
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tokio::sync::{broadcast, RwLock};
use tower_http::{cors::CorsLayer, services::ServeDir};
use uuid::Uuid;

use crate::agent::AgentKind;
use crate::task::Priority;

use super::state::{StateSnapshot, WsEvent};

/// Shared state between the web server and the main App.
/// Updated by App on every significant event.
pub struct WebShared {
    pub snapshot: RwLock<StateSnapshot>,
    pub broadcast: broadcast::Sender<WsEvent>,
}

impl WebShared {
    pub fn new() -> Arc<Self> {
        let (tx, _) = broadcast::channel(256);
        Arc::new(Self {
            snapshot: RwLock::new(StateSnapshot {
                agents: vec![],
                pending: vec![],
                running: vec![],
                done: vec![],
                mcp_servers: vec![],
                skills_count: 0,
                log_tail: vec![],
                total_cost_usd: 0.0,
            }),
            broadcast: tx,
        })
    }

    pub async fn update(&self, snapshot: StateSnapshot) {
        *self.snapshot.write().await = snapshot.clone();
        let _ = self.broadcast.send(WsEvent::StateSync(snapshot));
    }

    pub fn emit(&self, event: WsEvent) {
        let _ = self.broadcast.send(event);
    }
}

/// Request body for POST /api/task
#[derive(Deserialize)]
pub struct CreateTaskRequest {
    pub title: String,
    pub description: String,
    pub agent: String,
    pub priority: Option<String>,
}

/// Response for POST /api/task
#[derive(Serialize)]
pub struct CreateTaskResponse {
    pub task_id: Uuid,
}

/// Shared channel for web→app task creation
pub type TaskSender = tokio::sync::mpsc::Sender<WebTaskRequest>;

#[derive(Debug)]
pub struct WebTaskRequest {
    pub title: String,
    pub description: String,
    pub agent: AgentKind,
    pub priority: Priority,
    pub reply: tokio::sync::oneshot::Sender<Uuid>,
}

pub struct AppState {
    pub shared: Arc<WebShared>,
    pub task_tx: TaskSender,
    pub static_dir: Option<std::path::PathBuf>,
}

pub async fn run_server(
    port: u16,
    shared: Arc<WebShared>,
    task_tx: TaskSender,
    static_dir: Option<std::path::PathBuf>,
) -> Result<()> {
    let state = Arc::new(AppState { shared, task_tx, static_dir: static_dir.clone() });

    let api_router = Router::new()
        .route("/state", get(get_state))
        .route("/task", post(create_task))
        .route("/ws", get(ws_handler));

    let mut app = Router::new()
        .nest("/api", api_router)
        .layer(CorsLayer::permissive())
        .with_state(state);

    // Serve frontend static files if built
    if let Some(dir) = static_dir {
        if dir.exists() {
            app = app.fallback_service(ServeDir::new(dir).append_index_html_on_directories(true));
        }
    }

    // AO_BIND=0.0.0.0 to expose on all interfaces (required in Docker)
    let bind_ip: std::net::IpAddr = std::env::var("AO_BIND")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST));
    let addr = std::net::SocketAddr::from((bind_ip, port));
    tracing::info!("Web server listening on http://{}", addr);

    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;
    Ok(())
}

async fn get_state(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let snap = state.shared.snapshot.read().await.clone();
    Json(snap)
}

async fn create_task(
    State(state): State<Arc<AppState>>,
    Json(req): Json<CreateTaskRequest>,
) -> Response {
    let agent = parse_agent(&req.agent);
    let priority = match req.priority.as_deref() {
        Some("critical") => Priority::Critical,
        Some("high") => Priority::High,
        Some("low") => Priority::Low,
        _ => Priority::Normal,
    };

    let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
    let web_req = WebTaskRequest {
        title: req.title,
        description: req.description,
        agent,
        priority,
        reply: reply_tx,
    };

    if state.task_tx.send(web_req).await.is_err() {
        return (StatusCode::SERVICE_UNAVAILABLE, "App channel closed").into_response();
    }

    match reply_rx.await {
        Ok(task_id) => Json(CreateTaskResponse { task_id }).into_response(),
        Err(_) => (StatusCode::INTERNAL_SERVER_ERROR, "No reply from app").into_response(),
    }
}

async fn ws_handler(
    ws: WebSocketUpgrade,
    State(state): State<Arc<AppState>>,
) -> impl IntoResponse {
    ws.on_upgrade(move |socket| handle_ws(socket, state))
}

async fn handle_ws(mut socket: WebSocket, state: Arc<AppState>) {
    // Send current state on connect
    {
        let snap = state.shared.snapshot.read().await.clone();
        let msg = serde_json::to_string(&WsEvent::StateSync(snap)).unwrap_or_default();
        if socket.send(Message::Text(msg.into())).await.is_err() {
            return;
        }
    }

    let mut rx = state.shared.broadcast.subscribe();

    loop {
        tokio::select! {
            event = rx.recv() => {
                match event {
                    Ok(ev) => {
                        let msg = match serde_json::to_string(&ev) {
                            Ok(s) => s,
                            Err(_) => continue,
                        };
                        if socket.send(Message::Text(msg.into())).await.is_err() {
                            break;
                        }
                    }
                    Err(broadcast::error::RecvError::Closed) => break,
                    Err(broadcast::error::RecvError::Lagged(n)) => {
                        tracing::warn!("WS client lagged {} events", n);
                    }
                }
            }
            msg = socket.recv() => {
                match msg {
                    Some(Ok(Message::Text(text))) => {
                        // Handle incoming WS messages from client (e.g. task creation)
                        handle_ws_message(&text, &state).await;
                    }
                    Some(Ok(Message::Close(_))) | None => break,
                    _ => {}
                }
            }
        }
    }
}

async fn handle_ws_message(text: &str, state: &Arc<AppState>) {
    #[derive(Deserialize)]
    struct WsCmd {
        cmd: String,
        agent: Option<String>,
        title: Option<String>,
        description: Option<String>,
        priority: Option<String>,
    }

    if let Ok(cmd) = serde_json::from_str::<WsCmd>(text) {
        if cmd.cmd == "create_task" {
            let agent = parse_agent(cmd.agent.as_deref().unwrap_or("coder"));
            let priority = match cmd.priority.as_deref() {
                Some("high") => Priority::High,
                Some("critical") => Priority::Critical,
                _ => Priority::Normal,
            };
            let (reply_tx, _) = tokio::sync::oneshot::channel();
            let _ = state.task_tx.send(WebTaskRequest {
                title: cmd.title.unwrap_or_default(),
                description: cmd.description.unwrap_or_default(),
                agent,
                priority,
                reply: reply_tx,
            }).await;
        }
    }
}

fn parse_agent(s: &str) -> AgentKind {
    match s.to_lowercase().as_str() {
        "coder" | "coderagent" => AgentKind::CoderAgent,
        "test" | "testengineer" => AgentKind::TestEngineer,
        "bug" | "bugprophet" => AgentKind::BugProphet,
        "review" | "codereviewer" => AgentKind::CodeReviewer,
        "scout" | "contextscout" => AgentKind::ContextScout,
        "doc" | "docwriter" => AgentKind::DocWriter,
        "qa" | "qaarchitect" => AgentKind::QAArchitect,
        "knowledge" | "knowledgekeeper" => AgentKind::KnowledgeKeeper,
        other => AgentKind::Custom(other.to_string()),
    }
}
