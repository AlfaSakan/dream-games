use std::time::{Duration, Instant};

use shared::{PuckState, Vec2};

use crate::{
    messages::{Phase, Score, ServerMessage},
    physics,
};

const WINNING_SCORE: u32 = 7;
const ROUND_END_PAUSE: Duration = Duration::from_secs(2);

pub struct GameState {
    pub puck: PuckState,
    pub p1: Vec2,
    pub p2: Vec2,
    p1_prev: Vec2,
    p2_prev: Vec2,
    pub score: Score,
    pub round: u32,
    pub phase: Phase,
    p1_ready: bool,
    p2_ready: bool,
    round_end_at: Option<Instant>,
}

impl GameState {
    pub fn new() -> Self {
        Self {
            puck: PuckState { x: 400.0, y: 200.0, vx: 0.0, vy: 0.0 },
            p1: Vec2 { x: 60.0, y: 200.0 },
            p2: Vec2 { x: 740.0, y: 200.0 },
            p1_prev: Vec2 { x: 60.0, y: 200.0 },
            p2_prev: Vec2 { x: 740.0, y: 200.0 },
            score: Score { p1: 0, p2: 0 },
            round: 1,
            phase: Phase::Waiting,
            p1_ready: false,
            p2_ready: false,
            round_end_at: None,
        }
    }

    /// Advance the game by one tick. Returns an extra message to send (e.g. `MatchResult`).
    #[allow(clippy::similar_names)] // p1_vx/p1_vy and p2_vx/p2_vy are intentionally symmetric
    pub fn tick(&mut self, dt: f32) -> Option<ServerMessage> {
        // Auto-resume from RoundEnd after pause
        if self.phase == Phase::RoundEnd {
            if let Some(end_at) = self.round_end_at {
                if Instant::now() >= end_at {
                    self.phase = Phase::Playing;
                    self.puck = physics::reset_puck();
                    self.round_end_at = None;
                }
            }
            return None;
        }

        if self.phase != Phase::Playing {
            return None;
        }

        // Compute mallet velocities from positional delta
        let (p1_vx, p1_vy, p2_vx, p2_vy) = (
            (self.p1.x - self.p1_prev.x) / dt,
            (self.p1.y - self.p1_prev.y) / dt,
            (self.p2.x - self.p2_prev.x) / dt,
            (self.p2.y - self.p2_prev.y) / dt,
        );

        self.p1_prev = Vec2 { x: self.p1.x, y: self.p1.y };
        self.p2_prev = Vec2 { x: self.p2.x, y: self.p2.y };

        // Mallet collisions
        physics::apply_mallet_collision(&mut self.puck, self.p1.x, self.p1.y, p1_vx, p1_vy);
        physics::apply_mallet_collision(&mut self.puck, self.p2.x, self.p2.y, p2_vx, p2_vy);

        // Physics step
        let result = physics::step_puck(&mut self.puck, dt);

        if let Some(scorer) = result.goal_scored {
            match scorer {
                1 => self.score.p1 += 1,
                _ => self.score.p2 += 1,
            }

            if self.score.p1 >= WINNING_SCORE || self.score.p2 >= WINNING_SCORE {
                self.phase = Phase::MatchEnd;
                let winner = if self.score.p1 >= WINNING_SCORE { 1 } else { 2 };
                return Some(ServerMessage::MatchResult { winner });
            }

            self.round += 1;
            self.phase = Phase::RoundEnd;
            self.round_end_at = Some(Instant::now() + ROUND_END_PAUSE);
            // Reset puck to center while paused
            self.puck = PuckState { x: 400.0, y: 200.0, vx: 0.0, vy: 0.0 };
        }

        None
    }

    /// Update mallet position for the given player slot, clamped to their half.
    pub fn set_mallet(&mut self, slot: u8, x: f32, y: f32) {
        let half = physics::TABLE_W / 2.0;
        let clamped_x = match slot {
            1 => x.clamp(physics::MALLET_R, half - physics::MALLET_R),
            _ => x.clamp(half + physics::MALLET_R, physics::TABLE_W - physics::MALLET_R),
        };
        let clamped_y = y.clamp(physics::MALLET_R, physics::TABLE_H - physics::MALLET_R);

        if slot == 1 {
            self.p1.x = clamped_x;
            self.p1.y = clamped_y;
        } else {
            self.p2.x = clamped_x;
            self.p2.y = clamped_y;
        }
    }

    /// Mark a player ready. When both are ready, transition to Playing.
    pub fn mark_ready(&mut self, slot: u8) {
        match slot {
            1 => self.p1_ready = true,
            _ => self.p2_ready = true,
        }
        if self.p1_ready && self.p2_ready && self.phase == Phase::Waiting {
            self.phase = Phase::Playing;
            self.puck = physics::reset_puck();
        }
    }

    /// Handle a rematch request — reset everything and mark the requesting player ready.
    pub fn handle_rematch(&mut self, slot: u8) {
        *self = Self::new();
        self.mark_ready(slot);
    }

    pub fn to_state_message(&self) -> ServerMessage {
        ServerMessage::State {
            puck: PuckState {
                x: self.puck.x,
                y: self.puck.y,
                vx: self.puck.vx,
                vy: self.puck.vy,
            },
            p1: Vec2 { x: self.p1.x, y: self.p1.y },
            p2: Vec2 { x: self.p2.x, y: self.p2.y },
            score: Score { p1: self.score.p1, p2: self.score.p2 },
            round: self.round,
            phase: self.phase.clone(),
        }
    }
}
