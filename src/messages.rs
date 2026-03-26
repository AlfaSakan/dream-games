use serde::{Deserialize, Serialize};

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ClientMessage {
    Move { x: f32, y: f32 },
    Ready,
    Rematch,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerMessage {
    State {
        puck: PuckState,
        p1: Vec2,
        p2: Vec2,
        score: Score,
        round: u32,
        phase: Phase,
    },
    RoomJoined {
        player_slot: u8,
        room_id: String,
    },
    OpponentJoined,
    MatchResult {
        winner: u8,
    },
}

#[derive(Debug, Clone, Serialize)]
pub struct PuckState {
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
}

#[derive(Debug, Clone, Serialize)]
pub struct Vec2 {
    pub x: f32,
    pub y: f32,
}

#[derive(Debug, Clone, Serialize)]
pub struct Score {
    pub p1: u32,
    pub p2: u32,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Waiting,
    Playing,
    RoundEnd,
    MatchEnd,
}
