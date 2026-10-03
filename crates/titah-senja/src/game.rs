//! Pure-Rust game-logic seam: no Bevy dependency.
//!
//! `GameState` is the single boundary through which the Bevy layer talks to
//! game rules, mirroring `crypt-crawler`'s `game.rs`/`combat.rs` split (see
//! issue #32 and ADR-0004). All rule logic for tower placement, enemy
//! movement/combat, Wira's skill, and wave progression belongs here in later
//! tickets — never in a Bevy `System`/`Component`.

/// A single cell on the fixed grid, in grid (not world/pixel) coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GridPosition {
    pub x: i32,
    pub y: i32,
}

/// Chebyshev (grid) distance between `a` and `b`: the number of grid steps
/// (including diagonals) to get from one to the other. Shared by every
/// range check in this file (tower attack range, Wira's skill range) so
/// range semantics can't drift between them. `pub(crate)` so the Bevy layer
/// can reuse the exact same semantics for the tower range indicator and
/// attack-projectile triggering, instead of duplicating the formula.
pub(crate) fn chebyshev_distance(a: GridPosition, b: GridPosition) -> i32 {
    (a.x - b.x).abs().max((a.y - b.y).abs())
}

/// Wira's meta-progression tier (`CONTEXT.md`): advances once per Babak
/// completed, each unlocking new Tower Archetypes and/or Wira skills.
/// Variant order matches campaign order so `PartialOrd`/`Ord` express
/// "is the player's rank high enough" directly (`self.rank >=
/// kind.unlock_rank()`). Only `Prajurit` is reachable today — Babak I
/// (`levels::babak_1_levels`) never grants higher — but `TowerKind`
/// already needs `Kopral` for [`TowerKind::MenaraSumpitan`], so the full
/// progression is declared now rather than piecemeal per Babak.
// `Kapten`/`Komandan`/`Panglima` aren't constructed until later Babak
// tickets grant them — declared now so `Ord` reflects the whole
// progression rather than being extended (and silently re-ordered) later.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Rank {
    Prajurit,
    Kopral,
    Kapten,
    Komandan,
    Panglima,
}

mod actions;
mod enemy;
#[cfg(test)]
mod tests;
mod tick;
mod tower;
mod wave;
mod wira;

pub use enemy::*;
pub use tower::*;
pub use wave::*;
pub use wira::*;

/// The full simulation state for one Titah Senja level: grid, fixed path,
/// placed towers, active enemies, Wira, wave progress, and the two resources
/// (Emas, Nyawa Rakyat) from `CONTEXT.md`'s domain vocabulary.
#[derive(Debug, Clone, PartialEq)]
pub struct GameState {
    pub grid_width: i32,
    pub grid_height: i32,
    /// Ordered path cells from spawn to the kingdom's gate (ADR-0004: level
    /// data, never recomputed from tower placement).
    pub path: Vec<GridPosition>,
    pub towers: Vec<PlacedTower>,
    pub enemies: Vec<EnemyUnit>,
    /// The [`EnemyUnit::id`] the next spawned enemy gets. Monotonic and
    /// never rewound, so an id is never reused within a level — a projectile
    /// still chasing a dead enemy's id can't be silently re-pointed at a
    /// fresh one.
    pub next_enemy_id: u32,
    pub wira: WiraState,
    /// [`EnemyUnit::id`]s Wira's automatic attack hit on the most recent
    /// `advance_tick` call (see [`GameState::resolve_wira_attack`]), empty
    /// otherwise. Purely a hand-off to the Bevy layer for
    /// `sync::spawn_attack_projectiles`'s visual feedback — nothing in
    /// `GameState` itself reads it back. Ids rather than positions because
    /// the projectile chases the enemy as it keeps moving, so the cell it
    /// stood in when the hit landed is already stale by the next frame.
    pub wira_attack_targets: Vec<u32>,
    /// One [`TowerAttackTarget`] per ranged shot fired this tick (see
    /// [`GameState::resolve_tower_damage`]), empty otherwise — including,
    /// for a splash archetype (e.g. [`TowerKind::MenaraLantaka`], see
    /// [`TowerKind::splash_radius`]), one extra entry per enemy caught in
    /// the primary target's splash radius, all sharing that shot's
    /// `origin`. A hand-off to `sync::spawn_attack_projectiles`, which
    /// launches the matching cosmetic projectile(s) and, once each one
    /// actually reaches its enemy, calls back into
    /// [`GameState::apply_ranged_hit`] with that entry's `damage`/`poison`
    /// — so a ranged hit lands exactly when its shot visually does, not on
    /// a tick-count guess.
    pub tower_attack_targets: Vec<TowerAttackTarget>,
    /// [`EnemyUnit::id`]s a *melee* tower ([`TowerKind::MenaraTombak`])
    /// damaged on the most recent `advance_tick` call, empty otherwise.
    /// Same hand-off role as [`GameState::tower_attack_targets`], but these
    /// hits are instant and have no travel distance, so
    /// `sync::spawn_attack_projectiles` draws a non-moving impact burst at
    /// the enemy rather than a flying projectile.
    pub melee_attack_targets: Vec<u32>,
    /// Level-authored wave sequence (ADR-0004-style: level data, not
    /// hardcoded logic). Empty means no waves at all.
    pub waves: Vec<Wave>,
    /// Which `waves` entry `wave_phase` refers to. Equal to `waves.len()`
    /// once `wave_phase` is `Finished`.
    pub wave_index: u32,
    /// Seconds remaining in the current `wave_phase`'s timer.
    pub wave_timer: f32,
    pub wave_phase: WavePhase,
    pub emas: u32,
    pub nyawa_rakyat: u32,
    /// What `nyawa_rakyat` started the level at — the denominator the Bevy
    /// layer needs to draw "how much is left" as a proportion, since
    /// starting Nyawa Rakyat is per-level authored data (see
    /// `levels::LevelDefinition::starting_nyawa_rakyat`), not a constant.
    pub max_nyawa_rakyat: u32,
    /// The player's current [`Rank`], gating which `TowerKind`s
    /// [`GameState::place_tower`] accepts. Babak I (`levels.rs`) always
    /// builds levels at `Rank::Prajurit`; higher ranks are granted by later
    /// Babak's own tickets (not yet implemented).
    pub rank: Rank,
}

/// Whether a level is still being played, won, or lost — see
/// [`GameState::outcome`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LevelOutcome {
    InProgress,
    Victory,
    Defeat,
}
