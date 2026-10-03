use super::GridPosition;

/// Every Enemy Archetype in the game (`CONTEXT.md`): the three regular
/// Babak I archetypes — two disguised Pasukan Bayangan combat manifestations
/// plus one ordinary human soldier — followed by Babak I's mini-boss and
/// Babak II's scout. Ranged-attack behavior for Pemanah Bayangan (hinted at
/// in issue #36's description) is deliberately out of scope here — it
/// differs from the other regular archetypes only in stats, not behavior,
/// until a later ticket adds enemy-initiated attacks on towers/Wira.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnemyKind {
    /// Melee "robber" manifestation of Pasukan Bayangan. Issue #36's own
    /// reference point for "moderate HP" among the three archetypes.
    PerampokBayangan,
    /// Ranged-flavored "archer" manifestation of Pasukan Bayangan. Traded
    /// HP for speed here (a skirmisher read) since its ranged attack isn't
    /// implemented yet.
    PemanahBayangan,
    /// Ordinary neighboring-kingdom human soldier (`CONTEXT.md`'s Prajurit
    /// Rival).
    PrajuritRival,
    /// Babak I's mini-boss (issue #41): a heavily-armored Pasukan Bayangan
    /// commander closing out level 3's final wave. Mechanically distinct
    /// from the three regular archetypes above by stats alone (much higher
    /// HP and gate damage, slower approach) rather than new behavior, per
    /// the issue's own preference for a wave-data entry over new engine
    /// code.
    KomandanBayangan,
    /// Babak II's scout (issue #35): a fast, fragile Pasukan Bayangan
    /// manifestation that races the path ahead of the heavier archetypes.
    /// The "not fully human" visual tell is reserved for later asset work —
    /// like [`Self::KomandanBayangan`], it is distinguished from the regular
    /// archetypes by stats alone (lowest HP, highest speed) rather than any
    /// new movement or targeting behavior, per ADR-0004.
    ///
    /// Not referenced by any wave in [`crate::levels`] yet: wave composition
    /// using this archetype is tracked separately (issue #40), so the
    /// variant is deliberately unconstructed outside tests for now.
    #[allow(dead_code, reason = "wave data using this archetype lands in #40")]
    PengintaiBayangan,
}

impl EnemyKind {
    /// Max HP. Placeholder economy value (see [`TowerKind::place_cost`]):
    /// Perampok Bayangan is the issue's stated "moderate HP" melee
    /// baseline; Pemanah Bayangan trades HP for speed as a skirmisher;
    /// Prajurit Rival sits between the two as a disciplined-but-unarmored
    /// regular.
    #[must_use]
    pub fn max_hp(self) -> i32 {
        match self {
            Self::PerampokBayangan => 30,
            Self::PemanahBayangan => 15,
            Self::PrajuritRival => 20,
            Self::KomandanBayangan => 120,
            Self::PengintaiBayangan => 8,
        }
    }

    /// Movement speed in grid cells per second. Placeholder economy value
    /// (see [`TowerKind::place_cost`]): Pemanah Bayangan is fastest to read
    /// as a light skirmisher despite not attacking at range yet; Prajurit
    /// Rival is a brisk regular; Perampok Bayangan is the slow,
    /// heavy-hitting-on-arrival baseline.
    ///
    /// Pengintai Bayangan's placeholder `2.0` is exactly
    /// `1.0 / TICK_DURATION_SECS`, so it consumes a whole cell per fixed
    /// tick and [`EnemyUnit::progress`] lands back on `0.0` every time —
    /// the scout is the one archetype the render layer never samples
    /// mid-cell, so it steps tile-to-tile instead of gliding. Harmless for
    /// the stats-only scope of issue #35, but any balancing pass should
    /// pick a speed that isn't a multiple of `1.0 / TICK_DURATION_SECS`.
    #[must_use]
    pub fn speed(self) -> f32 {
        match self {
            Self::PerampokBayangan => 1.0,
            Self::PemanahBayangan => 1.5,
            Self::PrajuritRival => 1.2,
            Self::KomandanBayangan => 0.7,
            Self::PengintaiBayangan => 2.0,
        }
    }

    /// Nyawa Rakyat lost when this enemy reaches the gate. Placeholder
    /// economy value: scales with [`EnemyKind::max_hp`] — the bulkier the
    /// enemy, the costlier a leak.
    #[must_use]
    #[allow(
        clippy::match_same_arms,
        reason = "one arm per archetype keeps the placeholder economy table \
                  readable and independently tunable; Pemanah Bayangan and \
                  Pengintai Bayangan share the minimum leak cost only by \
                  coincidence"
    )]
    pub fn gate_damage(self) -> u32 {
        match self {
            Self::PerampokBayangan => 3,
            Self::PemanahBayangan => 1,
            Self::PrajuritRival => 2,
            Self::KomandanBayangan => 10,
            Self::PengintaiBayangan => 1,
        }
    }

    /// Emas awarded when this enemy is killed by tower damage. Placeholder
    /// economy value: tougher kills pay more, with Pengintai Bayangan the
    /// deliberate exception — it is the frailest archetype but also the
    /// hardest to land damage on inside its short time in range, so it pays
    /// a speed premium rather than tracking [`EnemyKind::max_hp`].
    #[must_use]
    pub fn emas_reward(self) -> u32 {
        match self {
            Self::PerampokBayangan => 8,
            Self::PemanahBayangan => 4,
            Self::PrajuritRival => 5,
            Self::KomandanBayangan => 40,
            Self::PengintaiBayangan => 6,
        }
    }
}

/// An enemy walking the fixed path (ADR-0004: level-authored, never
/// rerouted). `position`/`path_index` stay on [`GridPosition`]'s integer
/// grid-coordinate convention — combat/range/gate checks only ever look at
/// the last fully-reached cell. `progress` is a purely cosmetic sub-cell
/// interpolation fraction toward the next cell, read only by the Bevy
/// render layer; no combat or gate logic consults it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EnemyUnit {
    /// Stable identity for this enemy, unique within its [`GameState`] and
    /// never reused (see [`GameState::next_enemy_id`]). `enemies` is a
    /// `Vec` mutated by `retain`, so neither index nor `position` survives a
    /// tick — the Bevy layer needs this to keep one `Entity` per logical
    /// enemy across ticks (`sync::sync_enemies`) and to let a projectile
    /// home toward the enemy it was actually fired at
    /// (`sync::update_projectiles`).
    pub id: u32,
    pub kind: EnemyKind,
    pub hp: i32,
    /// The path cell this enemy last fully reached.
    pub position: GridPosition,
    /// Index into `GameState::path` of `position`.
    pub path_index: usize,
    /// `0.0..1.0` fraction of the way from `path[path_index]` toward
    /// `path[path_index + 1]`. Cosmetic only.
    pub progress: f32,
    /// This enemy's active poison damage-over-time, if any (#31: the first
    /// status effect in the game — a small, additive extension of
    /// `EnemyUnit`, not a redesign). Applied/refreshed by
    /// [`GameState::resolve_tower_damage`], ticked down by
    /// [`GameState::resolve_poison_damage`].
    pub poison: Option<PoisonStatus>,
}

/// An enemy's active poison damage-over-time: how much it deals each tick
/// and how many ticks remain. A fresh hit from a poison-applying tower
/// (e.g. [`TowerKind::MenaraSumpitan`]) **refreshes** this outright
/// (replaces `magnitude`/`remaining_ticks`) rather than stacking multiple
/// instances — see [`GameState::resolve_tower_damage`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PoisonStatus {
    pub magnitude: i32,
    pub remaining_ticks: u32,
}

/// How many [`GameState::advance_tick`] calls a poison application lasts.
/// Placeholder economy value (see [`TowerKind::place_cost`]).
pub const POISON_DURATION_TICKS: u32 = 4;

impl EnemyUnit {
    pub(super) fn spawn(id: u32, kind: EnemyKind, path: &[GridPosition]) -> Self {
        Self {
            id,
            kind,
            hp: kind.max_hp(),
            position: path[0],
            path_index: 0,
            progress: 0.0,
            poison: None,
        }
    }
}
