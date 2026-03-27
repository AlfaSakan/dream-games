use std::{collections::HashMap, sync::Arc};

use axum::extract::ws::{Message, WebSocket};
use futures_util::{SinkExt, StreamExt, stream::SplitSink};
use tokio::sync::{Mutex, RwLock};
use tracing::{error, info, warn};

use crate::{
    game::GameState,
    messages::{ClientMessage, ServerMessage},
};

pub type Sender = Arc<Mutex<SplitSink<WebSocket, Message>>>;
pub type SenderMap = Arc<Mutex<HashMap<u8, Sender>>>;

pub struct Room {
    pub id: String,
    pub state: Arc<RwLock<GameState>>,
    pub senders: SenderMap,
}

impl Room {
    pub fn new(id: String) -> Self {
        Self {
            id,
            state: Arc::new(RwLock::new(GameState::new())),
            senders: Arc::new(Mutex::new(HashMap::new())),
        }
    }
}

/// Assign a WebSocket to the next available seat (1–5).
pub async fn add_player(room: Arc<Room>, ws: WebSocket) -> Option<u8> {
    // Find the lowest available seat
    let seat = {
        let state = room.state.read().await;
        let taken: std::collections::HashSet<u8> = state.players.iter().map(|p| p.seat).collect();
        (1u8..=5).find(|s| !taken.contains(s))
    };

    let Some(seat) = seat else {
        // Table is full — notify the client before closing
        let (mut sink, _) = ws.split();
        let msg = serde_json::to_string(&ServerMessage::Error { message: "Table is full".to_owned() })
            .unwrap_or_default();
        let _ = sink.send(Message::Text(msg)).await;
        return None;
    };

    let (sink, mut stream) = ws.split();
    let sender: Sender = Arc::new(Mutex::new(sink));

    // Register in game state
    {
        let mut state = room.state.write().await;
        state.add_player(seat);
    }

    // Register sender
    room.senders.lock().await.insert(seat, sender.clone());

    info!(table_id = %room.id, seat, "Player joined blackjack table");

    // Send table_joined to the new player
    let chips = {
        let state = room.state.read().await;
        state.players.iter().find(|p| p.seat == seat).map_or(1000, |p| p.chips)
    };
    send_to(&sender, &ServerMessage::TableJoined {
        seat,
        chips,
        table_id: room.id.clone(),
    }).await;

    // Send current state to the new player
    let state_msg = room.state.read().await.to_state_message();
    send_to(&sender, &state_msg).await;

    // Notify others
    broadcast_except(&room.senders, seat, &ServerMessage::PlayerJoined { seat }).await;

    // Read loop
    let room_clone = room.clone();
    tokio::spawn(async move {
        while let Some(Ok(msg)) = stream.next().await {
            match msg {
                Message::Text(text) => {
                    match serde_json::from_str::<ClientMessage>(&text) {
                        Ok(client_msg) => {
                            handle_client_message(&room_clone, seat, client_msg).await;
                        }
                        Err(_) => {
                            warn!(table_id = %room_clone.id, seat, raw = %text, "Malformed message");
                        }
                    }
                }
                Message::Close(_) => {
                    info!(table_id = %room_clone.id, seat, "Player disconnected");
                    break;
                }
                _ => {}
            }
        }

        // Clean up
        room_clone.senders.lock().await.remove(&seat);
        room_clone.state.write().await.remove_player(seat);
        broadcast_all(&room_clone.senders, &ServerMessage::PlayerLeft { seat }).await;
    });

    Some(seat)
}

async fn handle_client_message(room: &Arc<Room>, seat: u8, msg: ClientMessage) {
    let result: Result<(), &'static str> = match msg {
        ClientMessage::Ready => {
            room.state.write().await.mark_ready(seat);
            Ok(())
        }
        ClientMessage::Bet { amount } => {
            room.state.write().await.place_bet(seat, amount)
        }
        ClientMessage::Hit => {
            room.state.write().await.hit(seat)
        }
        ClientMessage::Stand => {
            room.state.write().await.stand(seat)
        }
        ClientMessage::Double => {
            room.state.write().await.double_down(seat)
        }
    };

    if let Err(e) = result {
        warn!(table_id = %room.id, seat, error = e, "Client action rejected");
        let sender = room.senders.lock().await.get(&seat).cloned();
        if let Some(s) = sender {
            send_to(&s, &ServerMessage::Error { message: e.to_string() }).await;
        }
    } else {
        let state_msg = room.state.read().await.to_state_message();
        broadcast_all(&room.senders, &state_msg).await;
    }
}

pub async fn send_to(sender: &Sender, msg: &ServerMessage) {
    match serde_json::to_string(msg) {
        Ok(json) => {
            if let Err(e) = sender.lock().await.send(Message::Text(json)).await {
                error!(error = %e, "Failed to send to player");
            }
        }
        Err(e) => error!(error = %e, "Serialization failed"),
    }
}

pub async fn broadcast_all(senders: &SenderMap, msg: &ServerMessage) {
    let json = match serde_json::to_string(msg) {
        Ok(j) => j,
        Err(e) => { error!(error = %e, "Serialization failed"); return; }
    };
    // Clone the list under the lock, then release the lock before sending.
    // This prevents a slow client from blocking all other players.
    let list: Vec<Sender> = senders.lock().await.values().cloned().collect();
    for sender in list {
        if let Err(e) = sender.lock().await.send(Message::Text(json.clone())).await {
            error!(error = %e, "Broadcast send failed");
        }
    }
}

async fn broadcast_except(senders: &SenderMap, exclude_seat: u8, msg: &ServerMessage) {
    let json = match serde_json::to_string(msg) {
        Ok(j) => j,
        Err(e) => { error!(error = %e, "Serialization failed"); return; }
    };
    let list: Vec<(u8, Sender)> = senders.lock().await
        .iter()
        .filter(|&(&seat, _)| seat != exclude_seat)
        .map(|(&seat, s)| (seat, s.clone()))
        .collect();
    for (seat, sender) in list {
        if let Err(e) = sender.lock().await.send(Message::Text(json.clone())).await {
            error!(error = %e, "Broadcast send failed for seat {seat}");
        }
    }
}
