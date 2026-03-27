use serde::{Deserialize, Serialize};

use crate::game::{DealerInfo, Phase, PlayerInfo};

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ClientMessage {
    Ready,
    Bet { amount: u32 },
    Hit,
    Stand,
    Double,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerMessage {
    TableJoined {
        seat: u8,
        chips: u32,
        table_id: String,
    },
    PlayerJoined {
        seat: u8,
    },
    PlayerLeft {
        seat: u8,
    },
    State {
        phase: Phase,
        players: Vec<PlayerInfo>,
        dealer: DealerInfo,
        current_seat: Option<u8>,
        /// Unix milliseconds when the betting window closes (null outside betting phase).
        betting_ends_at: Option<u64>,
    },
    RoundResult {
        results: Vec<RoundPlayerResult>,
    },
    Error {
        message: String,
    },
}

#[derive(Debug, Clone, Serialize)]
pub struct RoundPlayerResult {
    pub seat: u8,
    pub outcome: Outcome,
    pub chips_delta: i32,
    pub chips: u32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Win,
    Blackjack,
    Lose,
    Push,
    Bust,
}
