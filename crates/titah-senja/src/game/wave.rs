use super::enemy::EnemyKind;

/// One archetype-batch within a [`Wave`]: how many of `kind` spawn and the
/// gap (seconds) between each spawn within this batch.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WaveEntry {
    pub kind: EnemyKind,
    pub count: u32,
    pub spawn_interval: f32,
}

/// One level-authored wave: an ordered sequence of [`WaveEntry`] batches,
/// plus the countdown (seconds) shown before it auto-starts.
#[derive(Debug, Clone, PartialEq)]
pub struct Wave {
    pub entries: Vec<WaveEntry>,
    pub countdown: f32,
}

/// Where a level's wave sequence currently stands. `GameState::wave_index`
/// names which [`Wave`] this refers to; `GameState::wave_timer` holds the
/// seconds remaining in whichever phase-specific timer is active
/// (countdown-to-start while `Countdown`, countdown-to-next-spawn while
/// `Spawning`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum WavePhase {
    /// Counting down to `waves[wave_index]` auto-starting.
    Countdown,
    /// `waves[wave_index]` is spawning: `entry` indexes which `WaveEntry`
    /// is currently being spawned, `spawned` counts how many of it have
    /// appeared so far.
    Spawning { entry: usize, spawned: u32 },
    /// `wave_index == waves.len()`: no more waves to start. Enemies already
    /// on the path may still be alive.
    Finished,
}

/// Length of one game-simulation tick in seconds. The Bevy layer must drive
/// [`GameState::advance_tick`] via `FixedUpdate`/`Time<Fixed>` at this rate
/// — tower damage numbers ([`TowerKind::base_damage`]) are calibrated as
/// "damage per tick," so calling `advance_tick` at any other cadence
/// changes effective DPS. Placeholder economy value (see
/// [`TowerKind::place_cost`]).
pub const TICK_DURATION_SECS: f32 = 0.5;

/// Flat Emas bonus for triggering the next wave early via
/// [`GameState::start_next_wave`]. Placeholder economy value: roughly half
/// a tier-1 `MenaraTombak` placement — enough to feel rewarding without
/// trivializing the wait.
pub const EARLY_WAVE_BONUS_EMAS: u32 = 10;

/// Why a `start_next_wave` call was rejected. Mirrors [`TowerActionError`]:
/// every rejection leaves `GameState` untouched.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WaveActionError {
    /// A wave is already `Spawning`; there is no countdown to skip.
    WaveAlreadyInProgress,
    /// `wave_phase` is `Finished` — no more waves exist.
    NoMoreWaves,
}
