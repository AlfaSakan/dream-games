use std::time::{Duration, Instant};

use serde::Serialize;

use crate::{
    deck::{Card, Deck, hand_value},
    messages::{Outcome, RoundPlayerResult, ServerMessage},
};

const MIN_BET: u32 = 10;
const MAX_BET: u32 = 500;
const STARTING_CHIPS: u32 = 1000;
const TOP_UP_AMOUNT: u32 = 200;
const MAX_PLAYERS: usize = 5;
const BETTING_DURATION: Duration = Duration::from_secs(15);
const RESULT_PAUSE: Duration = Duration::from_secs(3);

// ── Phase ────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Waiting,
    Betting,
    Playing,
    RoundResult,
}

// ── PlayerStatus ─────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum PlayerStatus {
    /// Sitting out this round (no bet / not ready).
    Waiting,
    /// In the betting window, hasn't bet yet.
    Betting,
    /// It is this player's turn to hit/stand.
    Playing,
    /// Player has stood.
    Standing,
    /// Player busted (>21).
    Bust,
    /// Player has a natural blackjack (21 on first two cards).
    Blackjack,
}

// ── Player ───────────────────────────────────────────────────────────────────

pub struct Player {
    pub seat: u8,
    pub chips: u32,
    pub hand: Vec<Card>,
    pub bet: u32,
    pub status: PlayerStatus,
    pub ready: bool,
}

impl Player {
    pub fn new(seat: u8) -> Self {
        Self {
            seat,
            chips: STARTING_CHIPS,
            hand: Vec::new(),
            bet: 0,
            status: PlayerStatus::Waiting,
            ready: false,
        }
    }

    pub fn hand_value(&self) -> u32 {
        hand_value(&self.hand)
    }
}

// ── Wire types (serialised and sent to clients) ───────────────────────────────

#[derive(Debug, Clone, Serialize)]
pub struct PlayerInfo {
    pub seat: u8,
    pub chips: u32,
    pub bet: u32,
    pub hand: Vec<Card>,
    pub hand_value: u32,
    pub status: PlayerStatus,
}

#[derive(Debug, Clone, Serialize)]
pub struct DealerInfo {
    pub hand: Vec<Card>,
    /// Value of visible (face-up) dealer cards only.
    pub hand_value: u32,
}

// ── GameState ─────────────────────────────────────────────────────────────────

pub struct GameState {
    pub phase: Phase,
    pub players: Vec<Player>,
    pub dealer_hand: Vec<Card>,
    deck: Deck,
    current_seat_idx: Option<usize>,
    betting_deadline: Option<Instant>,
    result_deadline: Option<Instant>,
    last_results: Vec<RoundPlayerResult>,
}

impl GameState {
    pub fn new() -> Self {
        let mut deck = Deck::new();
        deck.shuffle();
        Self {
            phase: Phase::Waiting,
            players: Vec::new(),
            dealer_hand: Vec::new(),
            deck,
            current_seat_idx: None,
            betting_deadline: None,
            result_deadline: None,
            last_results: Vec::new(),
        }
    }

    // ── Player management ────────────────────────────────────────────────────

    /// Add a player to the next available seat. Returns false if table is full.
    pub fn add_player(&mut self, seat: u8) -> bool {
        if self.players.len() >= MAX_PLAYERS { return false; }
        if self.players.iter().any(|p| p.seat == seat) { return false; }
        let mut player = Player::new(seat);
        // Join mid-betting: let them bet this round
        if self.phase == Phase::Betting {
            player.status = PlayerStatus::Betting;
            player.ready = true;
        }
        self.players.push(player);
        self.players.sort_by_key(|p| p.seat);
        true
    }

    pub fn remove_player(&mut self, seat: u8) {
        // Capture whether the leaving player is the current one BEFORE removal.
        let current_player_leaving = self.current_seat_idx
            .and_then(|idx| self.players.get(idx))
            .is_some_and(|p| p.seat == seat);

        self.players.retain(|p| p.seat != seat);

        // Re-sync current_seat_idx if the active player left, or if their index
        // became out-of-bounds after the Vec shrank.
        let idx_stale = self.current_seat_idx.is_some_and(|idx| idx >= self.players.len());
        if current_player_leaving || idx_stale {
            self.current_seat_idx = self.players.iter().position(|p| p.status == PlayerStatus::Playing);
            if self.current_seat_idx.is_none() && self.phase == Phase::Playing {
                self.start_dealer_turn();
            }
        }

        // If nobody left, reset
        if self.players.is_empty() {
            *self = Self::new();
        }
    }

    // ── Ready / betting ──────────────────────────────────────────────────────

    pub fn mark_ready(&mut self, seat: u8) {
        if let Some(p) = self.players.iter_mut().find(|p| p.seat == seat) {
            p.ready = true;
        }
        if self.phase == Phase::Waiting {
            let ready = self.players.iter().filter(|p| p.ready).count();
            if ready >= 1 {
                self.start_betting();
            }
        }
    }

    pub fn place_bet(&mut self, seat: u8, amount: u32) -> Result<(), &'static str> {
        if self.phase != Phase::Betting {
            return Err("Not in betting phase");
        }
        let idx = self.players.iter().position(|p| p.seat == seat)
            .ok_or("Player not found")?;
        {
            let p = &self.players[idx];
            if p.status != PlayerStatus::Betting {
                return Err("Already placed a bet");
            }
            if !(MIN_BET..=MAX_BET).contains(&amount) {
                return Err("Bet must be between 10 and 500");
            }
            if amount > p.chips {
                return Err("Insufficient chips");
            }
        }
        self.players[idx].bet = amount;
        self.check_betting_complete();
        Ok(())
    }

    fn check_betting_complete(&mut self) {
        let still_waiting = self.players.iter()
            .any(|p| p.status == PlayerStatus::Betting && p.bet == 0);
        if still_waiting { return; }
        let has_bettor = self.players.iter().any(|p| p.bet > 0);
        if has_bettor {
            self.start_dealing();
        }
    }

    // ── Game actions ─────────────────────────────────────────────────────────

    pub fn hit(&mut self, seat: u8) -> Result<(), &'static str> {
        let idx = self.current_player_idx_for(seat)?;
        let card = self.deck.deal().ok_or("Deck is empty")?;
        self.players[idx].hand.push(card);
        let value = self.players[idx].hand_value();
        if value > 21 {
            self.players[idx].status = PlayerStatus::Bust;
            self.advance_to_next_player();
        } else if value == 21 {
            // Auto-stand at 21
            self.players[idx].status = PlayerStatus::Standing;
            self.advance_to_next_player();
        }
        Ok(())
    }

    pub fn stand(&mut self, seat: u8) -> Result<(), &'static str> {
        let idx = self.current_player_idx_for(seat)?;
        self.players[idx].status = PlayerStatus::Standing;
        self.advance_to_next_player();
        Ok(())
    }

    pub fn double_down(&mut self, seat: u8) -> Result<(), &'static str> {
        let idx = self.current_player_idx_for(seat)?;
        {
            let p = &self.players[idx];
            if p.hand.len() != 2 {
                return Err("Can only double on the first two cards");
            }
            if p.chips < p.bet {
                return Err("Insufficient chips to double");
            }
        }
        let extra = self.players[idx].bet;
        self.players[idx].chips -= extra;
        self.players[idx].bet *= 2;
        let card = self.deck.deal().ok_or("Deck is empty")?;
        self.players[idx].hand.push(card);
        let value = self.players[idx].hand_value();
        if value > 21 {
            self.players[idx].status = PlayerStatus::Bust;
        } else {
            self.players[idx].status = PlayerStatus::Standing;
        }
        self.advance_to_next_player();
        Ok(())
    }

    // ── Tick — handles timer-based transitions ────────────────────────────────

    /// Returns an optional `RoundResult` message to broadcast when a round ends.
    pub fn tick(&mut self) -> Option<ServerMessage> {
        match self.phase {
            Phase::Betting => {
                let expired = self.betting_deadline.is_some_and(|d| Instant::now() >= d);
                if expired {
                    // Players who didn't bet sit out
                    for p in &mut self.players {
                        if p.status == PlayerStatus::Betting && p.bet == 0 {
                            p.status = PlayerStatus::Waiting;
                        }
                    }
                    self.betting_deadline = None;
                    let has_bettor = self.players.iter().any(|p| p.bet > 0);
                    if has_bettor {
                        self.start_dealing();
                    } else {
                        // Nobody bet — give them another window
                        self.betting_deadline = Some(Instant::now() + BETTING_DURATION);
                    }
                }
                None
            }
            Phase::RoundResult => {
                let expired = self.result_deadline.is_some_and(|d| Instant::now() >= d);
                if expired {
                    let results = std::mem::take(&mut self.last_results);
                    self.result_deadline = None;
                    // All seated players stay in for the next round
                    for p in &mut self.players {
                        p.ready = true;
                    }
                    self.start_betting();
                    return Some(ServerMessage::RoundResult { results });
                }
                None
            }
            _ => None,
        }
    }

    // ── State snapshot ────────────────────────────────────────────────────────

    pub fn to_state_message(&self) -> ServerMessage {
        let betting_ends_at = self.betting_deadline.map(|deadline| {
            let remaining = deadline.saturating_duration_since(Instant::now());
            #[allow(clippy::cast_possible_truncation)]
            let now_ms = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as u64;
            #[allow(clippy::cast_possible_truncation)]
            let rem_ms = remaining.as_millis() as u64;
            now_ms + rem_ms
        });

        ServerMessage::State {
            phase: self.phase.clone(),
            players: self.players.iter().map(|p| PlayerInfo {
                seat: p.seat,
                chips: p.chips,
                bet: p.bet,
                hand: p.hand.clone(),
                hand_value: p.hand_value(),
                status: p.status.clone(),
            }).collect(),
            dealer: DealerInfo {
                hand: self.dealer_hand.clone(),
                hand_value: hand_value(&self.dealer_hand),
            },
            current_seat: self.current_seat_idx.and_then(|i| self.players.get(i).map(|p| p.seat)),
            betting_ends_at,
        }
    }

    // ── Private helpers ───────────────────────────────────────────────────────

    fn start_betting(&mut self) {
        self.phase = Phase::Betting;
        self.betting_deadline = Some(Instant::now() + BETTING_DURATION);
        self.dealer_hand.clear();
        self.last_results.clear();
        for p in &mut self.players {
            p.hand.clear();
            p.bet = 0;
            if p.ready {
                if p.chips == 0 {
                    p.chips = TOP_UP_AMOUNT;
                }
                p.status = PlayerStatus::Betting;
            } else {
                p.status = PlayerStatus::Waiting;
            }
        }
    }

    fn start_dealing(&mut self) {
        self.phase = Phase::Playing;
        self.betting_deadline = None;

        // Reshuffle when running low
        if self.deck.len() < 20 {
            self.deck = Deck::new();
            self.deck.shuffle();
        }

        // Deduct bets and deal two cards to each bettor
        for p in &mut self.players {
            if p.bet > 0 {
                p.chips -= p.bet;
                p.status = PlayerStatus::Playing;
            } else {
                p.status = PlayerStatus::Waiting;
            }
        }
        for p in &mut self.players {
            if p.status == PlayerStatus::Playing {
                if let Some(c) = self.deck.deal() { p.hand.push(c); }
                if let Some(c) = self.deck.deal() { p.hand.push(c); }
            }
        }

        // Dealer: one face-up, one face-down
        if let Some(c) = self.deck.deal() { self.dealer_hand.push(c); }
        if let Some(mut c) = self.deck.deal() {
            c.face_up = false;
            self.dealer_hand.push(c);
        }

        // Natural blackjack check (must be exactly the initial 2 cards)
        for p in &mut self.players {
            if p.status == PlayerStatus::Playing && p.hand.len() == 2 && hand_value(&p.hand) == 21 {
                p.status = PlayerStatus::Blackjack;
            }
        }

        self.advance_to_next_player();
    }

    fn advance_to_next_player(&mut self) {
        let next = self.players.iter().position(|p| p.status == PlayerStatus::Playing);
        self.current_seat_idx = next;
        if next.is_none() {
            self.start_dealer_turn();
        }
    }

    fn start_dealer_turn(&mut self) {
        // Reveal hole card
        for c in &mut self.dealer_hand {
            c.face_up = true;
        }

        // Dealer hits below 17, stands on 17+
        loop {
            let value = hand_value(&self.dealer_hand);
            if value >= 17 { break; }
            match self.deck.deal() {
                Some(c) => self.dealer_hand.push(c),
                None => break,
            }
        }

        self.settle_round();
    }

    fn settle_round(&mut self) {
        let dealer_value = hand_value(&self.dealer_hand);
        let dealer_bust = dealer_value > 21;
        let dealer_bj = dealer_value == 21 && self.dealer_hand.len() == 2;

        let mut results = Vec::new();

        for p in &mut self.players {
            if p.bet == 0 { continue; }

            let pv = p.hand_value();
            let player_bj = pv == 21 && p.hand.len() == 2 && p.status == PlayerStatus::Blackjack;
            let player_bust = pv > 21 || p.status == PlayerStatus::Bust;

            let (outcome, payout): (Outcome, u32) = if player_bust {
                (Outcome::Bust, 0)
            } else if player_bj && dealer_bj {
                (Outcome::Push, p.bet) // both blackjack → push
            } else if player_bj {
                (Outcome::Blackjack, p.bet + p.bet * 3 / 2) // 3:2
            } else if dealer_bust || pv > dealer_value {
                (Outcome::Win, p.bet * 2)
            } else if pv == dealer_value {
                (Outcome::Push, p.bet)
            } else {
                (Outcome::Lose, 0)
            };

            p.chips += payout;
            #[allow(clippy::cast_possible_wrap)]
            let chips_delta = payout as i32 - p.bet as i32;

            if p.chips == 0 {
                p.chips = TOP_UP_AMOUNT;
            }

            results.push(RoundPlayerResult {
                seat: p.seat,
                outcome,
                chips_delta,
                chips: p.chips,
            });
        }

        self.last_results = results;
        self.phase = Phase::RoundResult;
        self.result_deadline = Some(Instant::now() + RESULT_PAUSE);
    }

    fn current_player_idx_for(&self, seat: u8) -> Result<usize, &'static str> {
        if self.phase != Phase::Playing {
            return Err("Not in playing phase");
        }
        let idx = self.current_seat_idx.ok_or("No active player")?;
        let p = self.players.get(idx).ok_or("Invalid player index")?;
        if p.seat != seat {
            return Err("Not your turn");
        }
        Ok(idx)
    }
}
