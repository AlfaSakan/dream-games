mod game;
mod messages;
mod physics;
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

use crate::room::{broadcast, Room};

type RoomMap = Arc<RwLock<HashMap<String, Arc<Room>>>>;

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("air_hockey=debug,info")),
        )
        .init();

    let rooms: RoomMap = Arc::new(RwLock::new(HashMap::new()));

    let cors = CorsLayer::new()
        .allow_origin([
            "http://localhost:3002".parse::<HeaderValue>().expect("valid origin"),
            "http://localhost:5173".parse::<HeaderValue>().expect("valid origin"),
        ])
        .allow_methods([Method::GET, Method::POST, Method::OPTIONS])
        .allow_headers(tower_http::cors::Any);

    let app = Router::new()
        .route("/rooms", post(create_room))
        .route("/rooms/:id/ws", get(ws_handler))
        .layer(cors)
        .with_state(rooms);

    let listener = tokio::net::TcpListener::bind("0.0.0.0:8081")
        .await
        .expect("Failed to bind port 8081");

    info!("Air Hockey server listening on 0.0.0.0:8081");
    axum::serve(listener, app).await.expect("Server error");
}

async fn create_room(State(rooms): State<RoomMap>) -> impl IntoResponse {
    let id = nanoid::nanoid!(8);
    let room = Arc::new(Room::new(id.clone()));

    // Spawn 60Hz physics loop for this room
    let room_clone = room.clone();
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_millis(17));
        loop {
            interval.tick().await;

            let extra_msg = {
                let mut state = room_clone.state.write().await;
                state.tick(0.016_667)
            };

            if let Some(msg) = extra_msg {
                broadcast(&room_clone.p1_tx, &room_clone.p2_tx, &msg).await;
            }

            let state_msg = {
                let state = room_clone.state.read().await;
                state.to_state_message()
            };
            broadcast(&room_clone.p1_tx, &room_clone.p2_tx, &state_msg).await;
        }
    });

    rooms.write().await.insert(id.clone(), room);

    info!(room_id = %id, "Room created");
    axum::Json(json!({ "room_id": id }))
}

async fn ws_handler(
    Path(id): Path<String>,
    State(rooms): State<RoomMap>,
    ws: WebSocketUpgrade,
) -> impl IntoResponse {
    info!(room_id = %id, "WebSocket upgrade request received");
    let room = rooms.read().await.get(&id).cloned();

    if let Some(r) = room {
        info!(room_id = %id, "Room found — upgrading to WebSocket");
        ws.on_upgrade(move |socket| async move {
            room::add_player(r, socket).await;
        })
    } else {
        warn!(room_id = %id, "Room not found — closing connection");
        ws.on_upgrade(|mut socket| async move {
            let _ = socket.send(axum::extract::ws::Message::Close(None)).await;
        })
    }
}
