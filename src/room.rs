use std::sync::Arc;

use axum::extract::ws::{Message, WebSocket};
use futures_util::stream::SplitSink;
use futures_util::{SinkExt, StreamExt};
use tokio::sync::{Mutex, RwLock};
use tracing::{error, info, warn};

use crate::{
    game::GameState,
    messages::{ClientMessage, ServerMessage},
};

pub type Sender = Arc<Mutex<SplitSink<WebSocket, Message>>>;

pub struct Room {
    pub id: String,
    pub state: Arc<RwLock<GameState>>,
    pub p1_tx: Arc<Mutex<Option<Sender>>>,
    pub p2_tx: Arc<Mutex<Option<Sender>>>,
}

impl Room {
    pub fn new(id: String) -> Self {
        Self {
            id,
            state: Arc::new(RwLock::new(GameState::new())),
            p1_tx: Arc::new(Mutex::new(None)),
            p2_tx: Arc::new(Mutex::new(None)),
        }
    }
}

/// Assign a WebSocket connection to an available player slot in the room.
/// Returns the assigned slot (1 or 2), or None if the room is full.
pub async fn add_player(room: Arc<Room>, ws: WebSocket) -> Option<u8> {
    // Determine slot
    let slot = {
        let p1 = room.p1_tx.lock().await;
        let p2 = room.p2_tx.lock().await;
        match (p1.is_some(), p2.is_some()) {
            (false, _) => 1u8,
            (true, false) => 2u8,
            (true, true) => {
                warn!(room_id = %room.id, "Room is full — rejecting new connection");
                // Send close frame before dropping the WebSocket
                let (mut sink, _) = ws.split();
                let _ = sink.send(Message::Close(None)).await;
                return None;
            }
        }
    };

    info!(room_id = %room.id, slot, "Player assigned to slot");

    let (sink, mut stream) = ws.split();
    let sender: Sender = Arc::new(Mutex::new(sink));

    // Register sender
    if slot == 1 {
        *room.p1_tx.lock().await = Some(sender.clone());
    } else {
        *room.p2_tx.lock().await = Some(sender.clone());
    }

    // Send room_joined to new player
    let join_msg = ServerMessage::RoomJoined {
        player_slot: slot,
        room_id: room.id.clone(),
    };
    send_to(&sender, &join_msg).await;

    // Notify existing player (if any)
    let opponent_tx = if slot == 1 {
        room.p2_tx.lock().await.clone()
    } else {
        room.p1_tx.lock().await.clone()
    };
    if let Some(opp) = opponent_tx {
        info!(room_id = %room.id, "Notifying existing player of new opponent");
        send_to(&opp, &ServerMessage::OpponentJoined).await;
    }

    // Spawn read loop for this player
    let room_clone = room.clone();
    tokio::spawn(async move {
        while let Some(Ok(msg)) = stream.next().await {
            match msg {
                Message::Text(text) => {
                    if let Ok(client_msg) = serde_json::from_str::<ClientMessage>(&text) {
                        handle_client_message(&room_clone, slot, client_msg).await;
                    } else {
                        warn!(
                            room_id = %room_clone.id,
                            slot,
                            raw = %text,
                            "Received unknown or malformed client message"
                        );
                    }
                }
                Message::Close(_) => {
                    info!(room_id = %room_clone.id, slot, "Received WebSocket close frame");
                    break;
                }
                _ => {}
            }
        }

        // Player disconnected — clear their sender and reset room state
        info!(room_id = %room_clone.id, slot, "Player disconnected — resetting room");
        if slot == 1 {
            *room_clone.p1_tx.lock().await = None;
        } else {
            *room_clone.p2_tx.lock().await = None;
        }
        let mut state = room_clone.state.write().await;
        *state = GameState::new();
    });

    Some(slot)
}

async fn handle_client_message(room: &Arc<Room>, slot: u8, msg: ClientMessage) {
    match msg {
        ClientMessage::Move { x, y } => {
            let mut state = room.state.write().await;
            state.set_mallet(slot, x, y);
        }
        ClientMessage::Ready => {
            info!(room_id = %room.id, slot, "Player marked ready");
            let mut state = room.state.write().await;
            state.mark_ready(slot);
        }
        ClientMessage::Rematch => {
            info!(room_id = %room.id, slot, "Player requested rematch");
            let mut state = room.state.write().await;
            state.handle_rematch(slot);
        }
    }
}

/// Send a message to a single player, logging any errors.
pub async fn send_to(sender: &Sender, msg: &ServerMessage) {
    match serde_json::to_string(msg) {
        Ok(json) => {
            if let Err(e) = sender.lock().await.send(Message::Text(json)).await {
                error!(error = %e, "Failed to send message to player");
            }
        }
        Err(e) => {
            error!(error = %e, "Failed to serialize ServerMessage");
        }
    }
}

/// Broadcast a message to both players, logging any per-player errors.
pub async fn broadcast(
    p1_tx: &Arc<Mutex<Option<Sender>>>,
    p2_tx: &Arc<Mutex<Option<Sender>>>,
    msg: &ServerMessage,
) {
    match serde_json::to_string(msg) {
        Ok(json) => {
            for slot_tx in [p1_tx, p2_tx] {
                if let Some(sender) = slot_tx.lock().await.as_ref() {
                    if let Err(e) = sender.lock().await.send(Message::Text(json.clone())).await {
                        error!(error = %e, "Broadcast send failed for a player");
                    }
                }
            }
        }
        Err(e) => {
            error!(error = %e, "Failed to serialize ServerMessage for broadcast");
        }
    }
}
