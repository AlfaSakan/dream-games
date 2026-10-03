use super::{GridPosition, PoisonStatus};

/// Wira's state as the map's hero unit (ADR-0004) — a movable position and
/// his automatic attack's cooldown (see [`GameState::resolve_wira_attack`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WiraState {
    pub position: GridPosition,
    pub skill_cooldown: u32,
}

/// Flat damage Wira's automatic attack deals to every enemy within
/// [`WIRA_ATTACK_RANGE`] (Chebyshev distance) of his current position.
/// Placeholder economy value (see [`TowerKind::place_cost`]): higher than
/// any single tower tick (tier-3 `MenaraTombak` deals 10/tick, tier-3
/// `MenaraPemanah` deals 6/tick) so the burst reads as a hero "ultimate"
/// rather than another tower tick in manual playtest.
pub const WIRA_ATTACK_DAMAGE: u32 = 12;

/// Range (Chebyshev distance, in cells) of Wira's automatic attack from his
/// current position. Placeholder economy value: between `MenaraTombak`'s
/// melee-only range (1) and `MenaraPemanah`'s ranged reach (3), so the
/// burst visibly covers a small cluster of cells without matching the
/// best tower's range outright.
pub const WIRA_ATTACK_RANGE: u32 = 2;

/// Cooldown, in [`GameState::advance_tick`] calls (each
/// [`TICK_DURATION_SECS`] long), before Wira can attack again once he's just
/// hit something. Placeholder economy value: 6 ticks * 0.5s = 3.0s — long
/// enough to read as "on cooldown" in a manual playtest, short enough to
/// fire more than once per wave.
pub const WIRA_ATTACK_COOLDOWN_TICKS: u32 = 6;

/// A ranged tower's shot fired this tick: the damage (and any poison
/// payload) it carries, to be applied by [`GameState::apply_ranged_hit`]
/// once the Bevy layer's cosmetic projectile actually reaches the enemy —
/// see [`GameState::tower_attack_targets`]. If that enemy is already gone by
/// then (killed by another hit, or through the gate) the hit simply
/// evaporates: [`GameState::apply_ranged_hit`] is a no-op when `target_id`
/// no longer resolves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TowerAttackTarget {
    pub origin: GridPosition,
    pub target_id: u32,
    pub damage: i32,
    pub poison: Option<PoisonStatus>,
}

/// Why a `move_wira` call was rejected. Mirrors [`TowerActionError`]: every
/// rejection leaves `GameState` untouched.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WiraMoveError {
    /// The target cell lies outside the grid.
    OutOfBounds,
    /// The target cell is on the enemy path, which must stay walkable
    /// (ADR-0004).
    CellOnPath,
    /// A tower already stands on the target cell.
    CellOccupied,
}
