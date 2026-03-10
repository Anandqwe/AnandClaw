use std::sync::Arc;
use std::time::Instant;

use axum::{
    extract::{
        ws::{Message as WsMessage, WebSocket, WebSocketUpgrade},
        Path, Query, State,
    },
    http::StatusCode,
    response::IntoResponse,
    routing::{get, post},
    Json, Router,
};
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio::sync::{broadcast, RwLock};
use tower_http::cors::CorsLayer;
use tracing::{debug, info};
use uuid::Uuid;

use crate::pairing::PairingStore;

/// Shared gateway state.
pub struct GatewayState {
    pub started_at: Instant,
    /// Broadcast channel for WebSocket events.
    pub event_tx: broadcast::Sender<WsEvent>,
    /// Pairing code store.
    pub pairing: PairingStore,
    /// Active WebSocket connections count.
    pub ws_connections: RwLock<u32>,
}

impl Default for GatewayState {
    fn default() -> Self {
        Self::new()
    }
}

impl GatewayState {
    pub fn new() -> Self {
        let (event_tx, _) = broadcast::channel(256);
        Self {
            started_at: Instant::now(),
            event_tx,
            pairing: PairingStore::new(),
            ws_connections: RwLock::new(0),
        }
    }

    pub fn uptime_secs(&self) -> u64 {
        self.started_at.elapsed().as_secs()
    }
}

/// Events broadcast to WebSocket clients.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum WsEvent {
    /// Server heartbeat.
    Ping { timestamp: i64 },
    /// Status update.
    StatusUpdate {
        uptime_secs: u64,
        ws_connections: u32,
    },
    /// Agent event forwarded to WS clients.
    AgentEvent { event: serde_json::Value },
    /// Chat message from agent.
    ChatMessage {
        session_id: String,
        role: String,
        content: String,
    },
    /// Error message.
    Error { message: String },
}

/// Start the gateway HTTP/WebSocket server.
pub async fn start_gateway(host: &str, port: u16) -> anyhow::Result<()> {
    let state = Arc::new(GatewayState::new());

    let app = Router::new()
        // Health & status
        .route("/health", get(health))
        .route("/api/v1/status", get(api_status))
        // Pairing
        .route("/api/v1/pair", post(pair_generate))
        .route("/api/v1/pair/verify", post(pair_verify))
        // Webhook receiver
        .route("/webhook/{channel}", post(webhook_receive))
        // OAuth callback
        .route("/auth/callback", get(oauth_callback))
        // WebSocket
        .route("/ws", get(ws_upgrade))
        // Web UI (catch-all for static assets)
        .fallback(get(serve_web_ui))
        .layer(CorsLayer::permissive())
        .with_state(state);

    let addr = format!("{}:{}", host, port);
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    info!("Gateway listening on http://{}", addr);

    axum::serve(listener, app).await?;
    Ok(())
}

// --- Health & Status ---

async fn health() -> Json<serde_json::Value> {
    Json(json!({
        "status": "ok",
        "version": env!("CARGO_PKG_VERSION"),
    }))
}

async fn api_status(State(state): State<Arc<GatewayState>>) -> Json<serde_json::Value> {
    let ws_count = *state.ws_connections.read().await;
    Json(json!({
        "status": "running",
        "uptime_secs": state.uptime_secs(),
        "ws_connections": ws_count,
        "version": env!("CARGO_PKG_VERSION"),
    }))
}

// --- Pairing ---

#[derive(Deserialize)]
struct PairRequest {
    client_name: Option<String>,
}

async fn pair_generate(
    State(state): State<Arc<GatewayState>>,
    Json(req): Json<PairRequest>,
) -> Json<serde_json::Value> {
    let client_name = req.client_name.unwrap_or_else(|| "unknown".to_string());
    let code = state.pairing.generate(&client_name).await;
    info!(code = %code, client = %client_name, "Pairing code generated");
    Json(json!({
        "code": code,
        "expires_in_secs": 300,
    }))
}

#[derive(Deserialize)]
struct PairVerifyRequest {
    code: String,
}

async fn pair_verify(
    State(state): State<Arc<GatewayState>>,
    Json(req): Json<PairVerifyRequest>,
) -> impl IntoResponse {
    match state.pairing.verify(&req.code).await {
        Some(client_name) => {
            let token = Uuid::new_v4().to_string();
            info!(client = %client_name, "Pairing verified");
            (
                StatusCode::OK,
                Json(json!({
                    "verified": true,
                    "client_name": client_name,
                    "token": token,
                })),
            )
        }
        None => (
            StatusCode::UNAUTHORIZED,
            Json(json!({
                "verified": false,
                "error": "Invalid or expired pairing code",
            })),
        ),
    }
}

// --- Webhook ---

async fn webhook_receive(
    State(state): State<Arc<GatewayState>>,
    Path(channel): Path<String>,
    Json(body): Json<serde_json::Value>,
) -> impl IntoResponse {
    debug!(channel = %channel, "Webhook received");

    // Forward as event to WebSocket clients
    let event = WsEvent::AgentEvent {
        event: json!({
            "source": "webhook",
            "channel": channel,
            "data": body,
        }),
    };
    let _ = state.event_tx.send(event);

    (StatusCode::OK, Json(json!({ "received": true })))
}

// --- OAuth Callback ---

#[derive(Deserialize)]
struct OAuthCallbackParams {
    code: Option<String>,
    state: Option<String>,
    error: Option<String>,
}

async fn oauth_callback(Query(params): Query<OAuthCallbackParams>) -> impl IntoResponse {
    if let Some(error) = params.error {
        return (
            StatusCode::BAD_REQUEST,
            axum::response::Html(format!(
                "<html><body><h2>Authentication Failed</h2><p>{}</p></body></html>",
                html_escape(&error)
            )),
        );
    }

    match (params.code, params.state) {
        (Some(_code), Some(_state)) => {
            info!("OAuth callback received");
            // Store the code for the auth flow to pick up.
            // In practice, the CLI auth flow listens on its own port (1455),
            // but this endpoint exists for gateway-based auth flows.
            (
                StatusCode::OK,
                axum::response::Html(
                    "<html><body>\
                    <h2>Authentication Successful</h2>\
                    <p>You can close this window.</p>\
                    <script>window.close();</script>\
                    </body></html>"
                        .to_string(),
                ),
            )
        }
        _ => (
            StatusCode::BAD_REQUEST,
            axum::response::Html(
                "<html><body><h2>Missing parameters</h2></body></html>".to_string(),
            ),
        ),
    }
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

// --- WebSocket ---

async fn ws_upgrade(
    State(state): State<Arc<GatewayState>>,
    ws: WebSocketUpgrade,
) -> impl IntoResponse {
    ws.on_upgrade(move |socket| handle_ws(socket, state))
}

async fn handle_ws(socket: WebSocket, state: Arc<GatewayState>) {
    let (mut ws_tx, mut ws_rx) = socket.split();
    let mut event_rx = state.event_tx.subscribe();

    // Track connection
    {
        let mut count = state.ws_connections.write().await;
        *count += 1;
        info!(connections = *count, "WebSocket client connected");
    }

    // Send welcome message
    let welcome = json!({
        "type": "connected",
        "version": env!("CARGO_PKG_VERSION"),
        "uptime_secs": state.uptime_secs(),
    });
    let _ = ws_tx
        .send(WsMessage::Text(welcome.to_string().into()))
        .await;

    let _state_clone = state.clone();

    // Forward broadcast events → WebSocket client
    let mut send_task = tokio::spawn(async move {
        loop {
            tokio::select! {
                Ok(event) = event_rx.recv() => {
                    if let Ok(text) = serde_json::to_string(&event) {
                        if ws_tx.send(WsMessage::Text(text.into())).await.is_err() {
                            break;
                        }
                    }
                }
                _ = tokio::time::sleep(std::time::Duration::from_secs(30)) => {
                    // Heartbeat ping
                    let ping = WsEvent::Ping {
                        timestamp: chrono::Utc::now().timestamp(),
                    };
                    if let Ok(text) = serde_json::to_string(&ping) {
                        if ws_tx.send(WsMessage::Text(text.into())).await.is_err() {
                            break;
                        }
                    }
                }
            }
        }
    });

    // Receive messages from client
    let state_for_recv = state.clone();
    let mut recv_task = tokio::spawn(async move {
        while let Some(Ok(msg)) = ws_rx.next().await {
            match msg {
                WsMessage::Text(text) => {
                    debug!(msg = %text, "WebSocket message received");
                    // Parse incoming commands
                    if let Ok(cmd) = serde_json::from_str::<serde_json::Value>(&text) {
                        handle_ws_command(&state_for_recv, cmd).await;
                    }
                }
                WsMessage::Close(_) => break,
                _ => {}
            }
        }
    });

    // Wait for either task to finish
    tokio::select! {
        _ = &mut send_task => recv_task.abort(),
        _ = &mut recv_task => send_task.abort(),
    }

    // Track disconnection
    {
        let mut count = state.ws_connections.write().await;
        *count = count.saturating_sub(1);
        info!(connections = *count, "WebSocket client disconnected");
    }
}

/// Handle incoming WebSocket commands.
async fn handle_ws_command(state: &GatewayState, cmd: serde_json::Value) {
    let cmd_type = cmd.get("type").and_then(|v| v.as_str()).unwrap_or("");
    match cmd_type {
        "ping" => {
            let _ = state.event_tx.send(WsEvent::Ping {
                timestamp: chrono::Utc::now().timestamp(),
            });
        }
        "status" => {
            let ws_count = *state.ws_connections.read().await;
            let _ = state.event_tx.send(WsEvent::StatusUpdate {
                uptime_secs: state.uptime_secs(),
                ws_connections: ws_count,
            });
        }
        _ => {
            debug!(cmd_type, "Unknown WebSocket command");
        }
    }
}

// --- Web UI Fallback ---

async fn serve_web_ui(req: axum::extract::Request) -> impl IntoResponse {
    let path = req.uri().path().to_string();

    // Serve embedded web UI assets
    match path.as_str() {
        "/" | "/index.html" => (
            StatusCode::OK,
            [("content-type", "text/html; charset=utf-8")],
            anandclaw_web::index_html(),
        ),
        "/style.css" => (
            StatusCode::OK,
            [("content-type", "text/css; charset=utf-8")],
            anandclaw_web::style_css(),
        ),
        "/chat.js" => (
            StatusCode::OK,
            [("content-type", "application/javascript; charset=utf-8")],
            anandclaw_web::chat_js(),
        ),
        "/dashboard.js" => (
            StatusCode::OK,
            [("content-type", "application/javascript; charset=utf-8")],
            anandclaw_web::dashboard_js(),
        ),
        _ => (
            StatusCode::NOT_FOUND,
            [("content-type", "text/plain")],
            "Not Found",
        ),
    }
}
