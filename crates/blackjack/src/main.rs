mod deck;
mod game;
mod messages;
mod room;

use std::{collections::HashMap, sync::Arc, time::Duration};

use axum::{
    Router,
    extract::{Path, State, WebSocketUpgrade},
    http::{HeaderValue, Method},
    response::IntoResponse,
    routing::{get, post},
};
use serde_json::json;
use tokio::sync::RwLock;
use tower_http::cors::CorsLayer;
use tracing::{info, warn};
use tracing_subscriber::EnvFilter;

use crate::room::{broadcast_all, Room};

type TableMap = Arc<RwLock<HashMap<String, Arc<Room>>>>;

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("blackjack=debug,info")),
        )
        .init();

    let tables: TableMap = Arc::new(RwLock::new(HashMap::new()));

    let cors = CorsLayer::new()
        .allow_origin([
            "http://localhost:3002".parse::<HeaderValue>().expect("valid origin"),
            "http://localhost:5173".parse::<HeaderValue>().expect("valid origin"),
        ])
        .allow_methods([Method::GET, Method::POST, Method::OPTIONS])
        .allow_headers(tower_http::cors::Any);

    let app = Router::new()
        .route("/tables", post(create_table))
        .route("/tables/:id/ws", get(ws_handler))
        .layer(cors)
        .with_state(tables);

    let listener = tokio::net::TcpListener::bind("0.0.0.0:8082")
        .await
        .expect("Failed to bind port 8082");

    info!("Blackjack server listening on 0.0.0.0:8082");
    axum::serve(listener, app).await.expect("Server error");
}

async fn create_table(State(tables): State<TableMap>) -> impl IntoResponse {
    let id = nanoid::nanoid!(8);
    let room = Arc::new(Room::new(id.clone()));

    // 2 Hz tick loop — sufficient for 15 s betting timer and 3 s result pause
    let room_clone = room.clone();
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_millis(500));
        loop {
            interval.tick().await;

            let extra_msg = {
                let mut state = room_clone.state.write().await;
                state.tick()
            };

            if let Some(msg) = extra_msg {
                broadcast_all(&room_clone.senders, &msg).await;
                // Skip state broadcast this tick; next tick will send the new state.
                // This ensures the RoundResult overlay isn't immediately overwritten
                // by the following State(Betting) message in the same JS event loop tick.
            } else {
                let state_msg = {
                    let state = room_clone.state.read().await;
                    state.to_state_message()
                };
                broadcast_all(&room_clone.senders, &state_msg).await;
            }
        }
    });

    tables.write().await.insert(id.clone(), room);
    info!(table_id = %id, "Blackjack table created");
    axum::Json(json!({ "table_id": id }))
}

async fn ws_handler(
    Path(id): Path<String>,
    State(tables): State<TableMap>,
    ws: WebSocketUpgrade,
) -> impl IntoResponse {
    info!(table_id = %id, "WebSocket upgrade request");
    let room = tables.read().await.get(&id).cloned();

    if let Some(r) = room {
        info!(table_id = %id, "Table found — upgrading");
        ws.on_upgrade(move |socket| async move {
            room::add_player(r, socket).await;
        })
    } else {
        warn!(table_id = %id, "Table not found — closing connection");
        ws.on_upgrade(|mut socket| async move {
            let _ = socket.send(axum::extract::ws::Message::Close(None)).await;
        })
    }
}
