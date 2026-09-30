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

/// Rank Prajurit's two Tower Archetypes (`CONTEXT.md`): a melee
/// adjacent-only tower and a ranged one. Later Rank unlock more.
// Shared "Menara" prefix is the domain vocabulary (`CONTEXT.md`: every
// Tower Archetype is a "Menara ..."), not an accidental naming collision.
#[allow(clippy::enum_variant_names)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TowerKind {
    /// Melee Tower Archetype: cheap, hits hard, adjacent cells only.
    MenaraTombak,
    /// Ranged Tower Archetype: pricier, lower damage, reaches further.
    MenaraPemanah,
    /// Rank Kopral's ranged status-effect Tower Archetype (#31): applies a
    /// poison damage-over-time on top of its instant hit, rather than
    /// relying on instant damage alone.
    MenaraSumpitan,
    /// Rank Kopral's `AoE`/splash Tower Archetype (#33): damages every enemy
    /// within a splash radius of its primary target, not just the primary
    /// target.
    MenaraLantaka,
}

/// The highest tier a tower can be upgraded to (`CONTEXT.md`: every Tower
/// Archetype has a 3-tier upgrade path).
pub const MAX_TOWER_TIER: u8 = 3;

/// Share of a tower's total Emas spend that `sell_tower` refunds, as a
/// percentage. Placeholder economy value (see [`TowerKind::place_cost`]).
pub const SELL_REFUND_PERCENT: u32 = 50;

impl TowerKind {
    /// Emas charged to place a tier-1 tower of this archetype.
    ///
    /// **Placeholder economy.** These numbers, [`TowerKind::base_damage`],
    /// [`TowerKind::range`], [`TowerKind::upgrade_cost`], the tier damage
    /// multipliers in [`tower_stats`], and [`SELL_REFUND_PERCENT`] are
    /// first-pass, tunable values for this ticket (#34) — the same
    /// placeholder posture as `levels::babak_1_levels`'s geometry, not
    /// final balance. Balance passes belong to the Babak I authoring
    /// tickets.
    #[must_use]
    pub fn place_cost(self) -> u32 {
        match self {
            Self::MenaraTombak => 20,
            Self::MenaraPemanah => 30,
            Self::MenaraSumpitan => 25,
            Self::MenaraLantaka => 35,
        }
    }

    /// Damage of a tier-1 tower of this archetype, before tier scaling.
    /// Placeholder economy value (see [`TowerKind::place_cost`]).
    #[must_use]
    pub fn base_damage(self) -> u32 {
        match self {
            Self::MenaraTombak => 5,
            Self::MenaraPemanah => 4,
            // Low: MenaraSumpitan's power is meant to come from its poison
            // DoT (see `poison_magnitude`), not its instant hit.
            Self::MenaraSumpitan => 2,
            // Moderate: MenaraLantaka's power is meant to come from how many
            // enemies its splash reaches (see `splash_radius`), not from a
            // big per-hit number.
            Self::MenaraLantaka => 3,
        }
    }

    /// Attack range in grid cells. Fixed per archetype — tiers scale damage
    /// only, so a melee tower never becomes ranged.
    /// Placeholder economy value (see [`TowerKind::place_cost`]).
    #[must_use]
    pub fn range(self) -> u32 {
        match self {
            Self::MenaraTombak => 1,
            Self::MenaraPemanah | Self::MenaraSumpitan | Self::MenaraLantaka => 3,
        }
    }

    /// The minimum [`Rank`] required to place this archetype (`CONTEXT.md`:
    /// each Rank unlocks new Tower Archetypes). Checked by
    /// [`GameState::place_tower`].
    #[must_use]
    pub fn unlock_rank(self) -> Rank {
        match self {
            Self::MenaraTombak | Self::MenaraPemanah => Rank::Prajurit,
            Self::MenaraSumpitan | Self::MenaraLantaka => Rank::Kopral,
        }
    }

    /// Fixed cooldown, in seconds, a ranged tower of this archetype takes
    /// after firing before it can fire again — flat across all 3 tiers
    /// (only damage scales with tier, via [`tower_stats`]) and independent
    /// of the target's distance; see [`GameState::resolve_tower_damage`].
    /// Placeholder economy value (see [`TowerKind::place_cost`]):
    /// `MenaraSumpitan` is deliberately slower than `MenaraPemanah` since its
    /// power is meant to come from poison `DoT`, not fire-rate, matching its
    /// low [`TowerKind::base_damage`].
    #[must_use]
    pub fn attack_cooldown_secs(self) -> f32 {
        match self {
            // Melee never reads this — it has no travel delay and fires
            // every tick it has a target in range instead.
            Self::MenaraTombak => 0.0,
            Self::MenaraPemanah => 1.0,
            Self::MenaraSumpitan => 1.5,
            // Slower than the single-target archetypes: its power comes from
            // hitting several enemies per shot, not from rate of fire.
            Self::MenaraLantaka => 2.0,
        }
    }

    /// Poison damage-per-tick a tier-`tier` tower of this archetype applies
    /// on hit, or `None` for archetypes without a poison `DoT`. Scales with
    /// tier using the same halves-multiplier idiom as [`tower_stats`]'s
    /// instant-damage scaling, for consistency. Placeholder economy value
    /// (see [`TowerKind::place_cost`]).
    #[must_use]
    pub fn poison_magnitude(self, tier: u8) -> Option<u32> {
        /// Base (tier-1) poison damage per tick, before tier scaling.
        const BASE_POISON_MAGNITUDE: u32 = 4;

        match self {
            Self::MenaraTombak | Self::MenaraPemanah | Self::MenaraLantaka => None,
            Self::MenaraSumpitan => {
                let tier = tier.clamp(1, MAX_TOWER_TIER);
                let damage_halves = u32::from(tier) + 1;
                Some(BASE_POISON_MAGNITUDE * damage_halves / 2)
            }
        }
    }

    /// Splash radius (Chebyshev distance) a tier-`tier` tower of this
    /// archetype damages around its primary target, or `None` for
    /// archetypes without splash. Flat placeholder — balancing is out of
    /// scope for this ticket (see [`TowerKind::place_cost`]).
    #[must_use]
    pub fn splash_radius(self, _tier: u8) -> Option<u32> {
        match self {
            Self::MenaraTombak | Self::MenaraPemanah | Self::MenaraSumpitan => None,
            Self::MenaraLantaka => Some(1),
        }
    }

    /// Emas charged to upgrade a tower of this archetype from `from_tier` to
    /// `from_tier + 1`, or `None` when `from_tier` is already
    /// [`MAX_TOWER_TIER`] (or out of range).
    ///
    /// Placeholder economy value (see [`TowerKind::place_cost`]): the cost is
    /// `place_cost * from_tier`, so later tiers get progressively pricier.
    #[must_use]
    pub fn upgrade_cost(self, from_tier: u8) -> Option<u32> {
        if from_tier == 0 || from_tier >= MAX_TOWER_TIER {
            return None;
        }
        Some(self.place_cost() * u32::from(from_tier))
    }

    /// One-line flavor text shown in the building info panel.
    #[must_use]
    pub fn description(self) -> &'static str {
        match self {
            Self::MenaraTombak => {
                "Menara jarak dekat: murah dan kuat, hanya menjangkau sel bersebelahan."
            }
            Self::MenaraPemanah => {
                "Menara jarak jauh: lebih mahal dan lemah, tapi jangkauannya lebih luas."
            }
            Self::MenaraSumpitan => {
                "Menara racun: damage instan kecil, tapi menambahkan racun yang terus \
                 melukai musuh selama beberapa giliran."
            }
            Self::MenaraLantaka => {
                "Menara ledakan: damage sedang, tapi melukai semua musuh di sekitar \
                 target utama."
            }
        }
    }
}

/// A tower's combat numbers at a given tier. Pure data for now: no combat
/// system consumes it yet (#36 is blocked), so nothing here is wired into
/// an attack loop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TowerStats {
    pub damage: u32,
    pub range: u32,
}

/// Combat numbers for `kind` at `tier`, scaling damage only.
///
/// Placeholder economy values (see [`TowerKind::place_cost`]): tier 1/2/3
/// multiply base damage by 1.0x/1.5x/2.0x, floored. The multiplier is
/// expressed as halves (`2/2`, `3/2`, `4/2`) so the math stays integer.
/// Tiers outside `1..=MAX_TOWER_TIER` are clamped into range.
#[must_use]
pub fn tower_stats(kind: TowerKind, tier: u8) -> TowerStats {
    let tier = tier.clamp(1, MAX_TOWER_TIER);
    let damage_halves = u32::from(tier) + 1;
    TowerStats {
        damage: kind.base_damage() * damage_halves / 2,
        range: kind.range(),
    }
}

/// A tower placed on the grid: which archetype, how far up its 3-tier
/// upgrade path it is, and the running total of Emas sunk into it
/// (placement + every upgrade), which is what `sell_tower` refunds from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlacedTower {
    pub position: GridPosition,
    pub kind: TowerKind,
    /// Always in `1..=MAX_TOWER_TIER`.
    pub tier: u8,
    pub emas_spent: u32,
    /// Seconds remaining before this tower can attack again. Only ranged
    /// towers ([`TowerKind::MenaraPemanah`]/[`TowerKind::MenaraSumpitan`])
    /// ever set this above zero — melee ([`TowerKind::MenaraTombak`]) fires
    /// every tick since its damage is instant with no travel delay to wait
    /// out. Set on firing to [`TowerKind::attack_cooldown_secs`], a fixed
    /// value per archetype independent of the target's distance. A shot's
    /// actual damage now lands whenever the Bevy layer's cosmetic
    /// projectile reaches the enemy (see [`GameState::apply_ranged_hit`]),
    /// which this cooldown has no coupling to — a tower can have more than
    /// one of its shots in flight at once if its range/cooldown allow it.
    /// Decremented by [`TICK_DURATION_SECS`] once per
    /// [`GameState::advance_tick`] call,
    /// regardless of that call's own `dt` argument — matching how
    /// [`Wira::skill_cooldown`] and [`PoisonStatus::remaining_ticks`] already
    /// count ticks rather than wall-clock time.
    pub cooldown_secs: f32,
}

/// Why a `place_tower`/`upgrade_tower`/`sell_tower` call was rejected. Every
/// rejection leaves `GameState` untouched, so the Bevy layer can surface the
/// reason without having to undo anything.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TowerActionError {
    /// The target cell lies outside the grid.
    OutOfBounds,
    /// The target cell is on the enemy path, which must stay walkable
    /// (ADR-0004: the path is fixed level data, never re-routed around
    /// towers).
    CellOnPath,
    /// Another tower already stands on the target cell, or Wira does
    /// (see [`GameState::place_tower`]).
    CellOccupied,
    /// The target cell holds no tower to upgrade or sell.
    NoTowerAtCell,
    /// The tower is already at [`MAX_TOWER_TIER`].
    AlreadyMaxTier,
    /// The player cannot afford the placement or upgrade.
    NotEnoughEmas,
    /// The player's [`Rank`] is below `kind`'s [`TowerKind::unlock_rank`].
    RankTooLow,
}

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
    fn spawn(id: u32, kind: EnemyKind, path: &[GridPosition]) -> Self {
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

impl GameState {
    pub(crate) fn is_path_cell(&self, position: GridPosition) -> bool {
        self.path.contains(&position)
    }

    fn is_in_bounds(&self, position: GridPosition) -> bool {
        position.x >= 0
            && position.y >= 0
            && position.x < self.grid_width
            && position.y < self.grid_height
    }

    /// The tower standing on `position`, if any.
    #[must_use]
    pub fn tower_at(&self, position: GridPosition) -> Option<&PlacedTower> {
        self.towers.iter().find(|t| t.position == position)
    }

    fn tower_index_at(&self, position: GridPosition) -> Option<usize> {
        self.towers.iter().position(|t| t.position == position)
    }

    /// Places a tier-1 tower of `kind` on `position`, charging its
    /// [`TowerKind::place_cost`] in Emas.
    ///
    /// # Errors
    ///
    /// Rejects (leaving `self` untouched) when the cell is off-grid, on the
    /// enemy path, already occupied (by another tower or by Wira — see
    /// [`GameState::move_wira`], which rejects the mirror image: moving
    /// Wira onto a tower-occupied cell), or unaffordable.
    pub fn place_tower(
        &mut self,
        position: GridPosition,
        kind: TowerKind,
    ) -> Result<(), TowerActionError> {
        if !self.is_in_bounds(position) {
            return Err(TowerActionError::OutOfBounds);
        }
        if self.is_path_cell(position) {
            return Err(TowerActionError::CellOnPath);
        }
        if self.tower_at(position).is_some() || position == self.wira.position {
            return Err(TowerActionError::CellOccupied);
        }
        if kind.unlock_rank() > self.rank {
            return Err(TowerActionError::RankTooLow);
        }
        let cost = kind.place_cost();
        if self.emas < cost {
            return Err(TowerActionError::NotEnoughEmas);
        }

        self.emas -= cost;
        self.towers.push(PlacedTower {
            position,
            kind,
            tier: 1,
            emas_spent: cost,
            cooldown_secs: 0.0,
        });
        Ok(())
    }

    /// Upgrades the tower on `position` by one tier, charging
    /// [`TowerKind::upgrade_cost`] and adding it to the tower's
    /// `emas_spent`. Returns the tower's new tier.
    ///
    /// # Errors
    ///
    /// Rejects (leaving `self` untouched) when the cell holds no tower, the
    /// tower is already at [`MAX_TOWER_TIER`], or the upgrade is
    /// unaffordable.
    pub fn upgrade_tower(&mut self, position: GridPosition) -> Result<u8, TowerActionError> {
        let index = self
            .tower_index_at(position)
            .ok_or(TowerActionError::NoTowerAtCell)?;
        let tower = &self.towers[index];
        let cost = tower
            .kind
            .upgrade_cost(tower.tier)
            .ok_or(TowerActionError::AlreadyMaxTier)?;
        if self.emas < cost {
            return Err(TowerActionError::NotEnoughEmas);
        }

        self.emas -= cost;
        let tower = &mut self.towers[index];
        tower.tier += 1;
        tower.emas_spent += cost;
        Ok(tower.tier)
    }

    /// Sells the tower on `position`, removing it from the grid and
    /// refunding [`SELL_REFUND_PERCENT`] of every Emas spent on it
    /// (placement plus upgrades), floored. Returns the refund.
    ///
    /// # Errors
    ///
    /// Rejects (leaving `self` untouched) when the cell holds no tower.
    pub fn sell_tower(&mut self, position: GridPosition) -> Result<u32, TowerActionError> {
        let index = self
            .tower_index_at(position)
            .ok_or(TowerActionError::NoTowerAtCell)?;
        let tower = self.towers.remove(index);
        let refund = tower.emas_spent * SELL_REFUND_PERCENT / 100;
        self.emas += refund;
        Ok(refund)
    }

    /// Moves Wira to `position`, the player-directed repositioning distinct
    /// from a fixed tower placement (ADR-0004: Wira is not confined once
    /// placed). Teleports instantly — no movement cooldown or pathing.
    ///
    /// # Errors
    ///
    /// Rejects (leaving `self` untouched) when the target cell is
    /// off-grid, on the enemy path, or occupied by a tower. Enemies
    /// standing on the target cell do **not** block the move — enemies
    /// aren't grid-blocking obstacles anywhere else in this file (see
    /// [`GameState::place_tower`], which likewise only checks path/tower
    /// occupancy).
    pub fn move_wira(&mut self, position: GridPosition) -> Result<(), WiraMoveError> {
        if !self.is_in_bounds(position) {
            return Err(WiraMoveError::OutOfBounds);
        }
        if self.is_path_cell(position) {
            return Err(WiraMoveError::CellOnPath);
        }
        if self.tower_index_at(position).is_some() {
            return Err(WiraMoveError::CellOccupied);
        }

        self.wira.position = position;
        Ok(())
    }

    /// Ends the current countdown early and starts `waves[wave_index]`
    /// immediately, awarding [`EARLY_WAVE_BONUS_EMAS`] for skipping the
    /// wait. Returns the bonus awarded.
    ///
    /// # Errors
    ///
    /// Rejects (leaving `self` untouched) when no wave is currently
    /// counting down: a wave is already `Spawning`, or all waves are
    /// `Finished`.
    pub fn start_next_wave(&mut self) -> Result<u32, WaveActionError> {
        match self.wave_phase {
            WavePhase::Countdown => {
                self.wave_phase = WavePhase::Spawning {
                    entry: 0,
                    spawned: 0,
                };
                // The first enemy spawns on the very next tick.
                self.wave_timer = 0.0;
                self.emas += EARLY_WAVE_BONUS_EMAS;
                Ok(EARLY_WAVE_BONUS_EMAS)
            }
            WavePhase::Spawning { .. } => Err(WaveActionError::WaveAlreadyInProgress),
            WavePhase::Finished => Err(WaveActionError::NoMoreWaves),
        }
    }

    /// Advances the simulation by `dt` seconds: spawns any enemies now due
    /// from the active wave (and advances the wave countdown/auto-starts
    /// the next wave when it elapses), moves enemies along the fixed path,
    /// resolves tower damage and Wira's automatic attack against enemies in
    /// range, ticks down active poison statuses (see
    /// [`GameState::resolve_poison_damage`]), removes dead enemies
    /// (awarding Emas), and removes gate-reaching enemies (reducing Nyawa
    /// Rakyat).
    pub fn advance_tick(&mut self, dt: f32) {
        self.advance_wave_timer(dt);
        self.move_enemies(dt);
        self.resolve_tower_damage();
        self.resolve_wira_attack();
        self.resolve_poison_damage();
        self.resolve_deaths();
    }

    /// Resolves Wira's automatic attack for one tick. While
    /// `wira.skill_cooldown` is above zero, only decrements it (cooldown is
    /// tick-counted, not seconds, matching how tower damage is calibrated as
    /// "per tick" at [`TICK_DURATION_SECS`] rather than per `dt`-second
    /// call). Once it's zero, Wira attacks the instant an enemy is within
    /// [`WIRA_ATTACK_RANGE`], dealing [`WIRA_ATTACK_DAMAGE`] to every enemy
    /// in range and restarting the cooldown — staying ready (cooldown 0)
    /// rather than firing at nothing when no enemy is near, unlike a
    /// player-triggered skill that always consumes its use.
    /// [`GameState::wira_attack_targets`] records who was just hit, purely
    /// for `sync::spawn_attack_projectiles`'s visual feedback — which draws
    /// a non-moving impact burst (shockwave) at each victim rather than a
    /// flying projectile, since Wira strikes at melee range and his damage
    /// is instant (unlike a ranged tower's shot; see
    /// [`GameState::apply_ranged_hit`]).
    fn resolve_wira_attack(&mut self) {
        self.wira_attack_targets.clear();
        if self.wira.skill_cooldown > 0 {
            self.wira.skill_cooldown -= 1;
            return;
        }

        let range = i32::try_from(WIRA_ATTACK_RANGE).unwrap_or(i32::MAX);
        let damage = i32::try_from(WIRA_ATTACK_DAMAGE).unwrap_or(i32::MAX);
        for enemy in &mut self.enemies {
            if chebyshev_distance(self.wira.position, enemy.position) <= range {
                enemy.hp -= damage;
                self.wira_attack_targets.push(enemy.id);
            }
        }
        if !self.wira_attack_targets.is_empty() {
            self.wira.skill_cooldown = WIRA_ATTACK_COOLDOWN_TICKS;
        }
    }

    /// Ticks the countdown/spawn timer down by `dt` and, each time it
    /// crosses zero, drives the wave state machine forward: starts the next
    /// wave once its countdown elapses, and spawns enemies (via
    /// [`GameState::try_spawn_due_enemy`]) once it's `Spawning` — so this
    /// mutates `enemies`, not just the timer fields.
    fn advance_wave_timer(&mut self, dt: f32) {
        if self.waves.is_empty() {
            self.wave_phase = WavePhase::Finished;
            return;
        }
        if matches!(self.wave_phase, WavePhase::Finished) {
            return;
        }

        self.wave_timer -= dt;
        while self.wave_timer <= 0.0 {
            if matches!(self.wave_phase, WavePhase::Finished) {
                self.wave_timer = 0.0;
                break;
            }
            if matches!(self.wave_phase, WavePhase::Countdown) {
                self.wave_phase = WavePhase::Spawning {
                    entry: 0,
                    spawned: 0,
                };
            }
            self.try_spawn_due_enemy();
        }
    }

    /// Spawns one enemy for the current wave's active `WaveEntry`, then
    /// advances `spawned`/`entry`/`wave_index`, transitioning to the next
    /// entry, the next wave's `Countdown`, or `Finished` as each is
    /// exhausted, resetting `wave_timer` to the relevant next-phase
    /// duration.
    fn try_spawn_due_enemy(&mut self) {
        let wave_index = self.wave_index as usize;
        let Some(wave) = self.waves.get(wave_index) else {
            self.wave_phase = WavePhase::Finished;
            self.wave_timer = 0.0;
            return;
        };
        let WavePhase::Spawning { entry, spawned } = self.wave_phase else {
            return;
        };
        let Some(wave_entry) = wave.entries.get(entry) else {
            self.advance_to_next_wave();
            return;
        };

        let id = self.next_enemy_id;
        self.next_enemy_id += 1;
        self.enemies
            .push(EnemyUnit::spawn(id, wave_entry.kind, &self.path));
        let spawned = spawned + 1;
        if spawned >= wave_entry.count {
            let next_entry = entry + 1;
            if next_entry >= wave.entries.len() {
                self.advance_to_next_wave();
            } else {
                self.wave_phase = WavePhase::Spawning {
                    entry: next_entry,
                    spawned: 0,
                };
                self.wave_timer = wave.entries[next_entry].spawn_interval;
            }
        } else {
            self.wave_phase = WavePhase::Spawning { entry, spawned };
            self.wave_timer = wave_entry.spawn_interval;
        }
    }

    /// Moves `wave_index` past the just-completed wave, entering the next
    /// wave's `Countdown` or `Finished` if there isn't one.
    fn advance_to_next_wave(&mut self) {
        self.wave_index += 1;
        if let Some(next_wave) = self.waves.get(self.wave_index as usize) {
            self.wave_phase = WavePhase::Countdown;
            self.wave_timer = next_wave.countdown;
        } else {
            self.wave_phase = WavePhase::Finished;
            self.wave_timer = 0.0;
        }
    }

    /// Advances every enemy's path position by `dt`, removing (and
    /// deducting [`EnemyKind::gate_damage`] from `nyawa_rakyat` for) any
    /// that walk past the last path cell this call.
    fn move_enemies(&mut self, dt: f32) {
        let path = &self.path;
        let mut nyawa_lost = 0u32;
        self.enemies.retain_mut(|enemy| {
            enemy.progress += enemy.kind.speed() * dt;
            while enemy.progress >= 1.0 {
                if enemy.path_index + 1 < path.len() {
                    enemy.path_index += 1;
                    enemy.position = path[enemy.path_index];
                    enemy.progress -= 1.0;
                } else {
                    nyawa_lost += enemy.kind.gate_damage();
                    return false;
                }
            }
            true
        });
        self.nyawa_rakyat = self.nyawa_rakyat.saturating_sub(nyawa_lost);
    }

    /// Resolves each tower's one attack per tick against the single nearest
    /// enemy within its [`tower_stats`] range (Chebyshev distance). Ties
    /// (equal distance) resolve to whichever enemy comes first in
    /// `self.enemies`.
    ///
    /// Melee ([`TowerKind::MenaraTombak`]) hits land instantly: the target
    /// is adjacent, so there's nothing to travel. Its victims go into
    /// [`GameState::melee_attack_targets`], which the Bevy layer draws as a
    /// non-moving impact burst.
    ///
    /// Ranged towers instead *queue* a [`TowerAttackTarget`] carrying the
    /// damage (and any [`TowerKind::poison_magnitude`] payload, which
    /// **refreshes** the target's [`PoisonStatus`] outright rather than
    /// stacking) — [`GameState::apply_ranged_hit`] applies it once the
    /// Bevy layer's cosmetic projectile actually reaches the enemy, so the
    /// hit lands exactly when the shot visually does rather than on a
    /// tick-count guess. [`GameState`] itself never decides *when* that is;
    /// it only ever records that a shot was fired.
    ///
    /// For a splash archetype (e.g. [`TowerKind::MenaraLantaka`], see
    /// [`TowerKind::splash_radius`]), the primary target's queued
    /// `TowerAttackTarget` is followed by one *extra* entry — same
    /// `damage`, no poison, no falloff — for every other enemy within that
    /// radius of the primary target's cell (measured from the target, not
    /// the tower, and evaluated once at fire time). Each extra entry is a
    /// full ranged shot in its own right: it gets its own cosmetic
    /// projectile and lands via [`GameState::apply_ranged_hit`] exactly
    /// like the primary one. No archetype has both poison and splash, so
    /// the two never interact.
    ///
    /// A ranged tower also takes a cooldown ([`PlacedTower::cooldown_secs`])
    /// fixed per [`TowerKind`] ([`TowerKind::attack_cooldown_secs`]) and
    /// stays silent until it expires — independent of the target's distance.
    /// Melee has no travel time and so no cooldown: it still fires every
    /// tick its target is in range.
    fn resolve_tower_damage(&mut self) {
        self.tower_attack_targets.clear();
        self.melee_attack_targets.clear();
        // Disjoint-field destructuring: the loop needs `&mut` towers (for
        // `cooldown_secs`) at the same time as `&mut` enemies and the
        // hand-off vectors, which the borrow checker can't see as disjoint
        // through `&mut self`.
        let Self {
            towers,
            enemies,
            tower_attack_targets,
            melee_attack_targets,
            ..
        } = self;
        for tower in towers.iter_mut() {
            if tower.cooldown_secs > 0.0 {
                tower.cooldown_secs = (tower.cooldown_secs - TICK_DURATION_SECS).max(0.0);
                continue;
            }
            let stats = tower_stats(tower.kind, tower.tier);
            let damage = i32::try_from(stats.damage).unwrap_or(i32::MAX);
            let range = i32::try_from(stats.range).unwrap_or(i32::MAX);
            let nearest = enemies
                .iter_mut()
                .filter(|enemy| chebyshev_distance(tower.position, enemy.position) <= range)
                .min_by_key(|enemy| chebyshev_distance(tower.position, enemy.position));
            let Some(enemy) = nearest else {
                continue;
            };
            let poison = tower
                .kind
                .poison_magnitude(tower.tier)
                .map(|magnitude| PoisonStatus {
                    magnitude: i32::try_from(magnitude).unwrap_or(i32::MAX),
                    remaining_ticks: POISON_DURATION_TICKS,
                });
            if matches!(tower.kind, TowerKind::MenaraTombak) {
                enemy.hp -= damage;
                if let Some(poison) = poison {
                    enemy.poison = Some(poison);
                }
                melee_attack_targets.push(enemy.id);
                continue;
            }
            let primary_id = enemy.id;
            let primary_position = enemy.position;
            tower_attack_targets.push(TowerAttackTarget {
                origin: tower.position,
                target_id: primary_id,
                damage,
                poison,
            });
            if let Some(radius) = tower.kind.splash_radius(tower.tier) {
                let radius = i32::try_from(radius).unwrap_or(i32::MAX);
                for other in enemies.iter() {
                    if other.id == primary_id
                        || chebyshev_distance(primary_position, other.position) > radius
                    {
                        continue;
                    }
                    tower_attack_targets.push(TowerAttackTarget {
                        origin: tower.position,
                        target_id: other.id,
                        damage,
                        poison: None,
                    });
                }
            }
            tower.cooldown_secs = tower.kind.attack_cooldown_secs();
        }
    }

    /// Applies a ranged shot's damage (and poison refresh, if it carried
    /// one) to the enemy `target_id` — called by the Bevy layer's
    /// `sync::update_projectiles` the moment its cosmetic projectile
    /// actually reaches the target, so a ranged hit lands in step with what
    /// the player sees rather than on a tick-count estimate. A no-op if
    /// `target_id` no longer resolves in `self.enemies` (killed by
    /// something else, or through the gate, before the shot arrived): the
    /// hit simply evaporates, same as before.
    pub fn apply_ranged_hit(&mut self, target_id: u32, damage: i32, poison: Option<PoisonStatus>) {
        let Some(enemy) = self.enemies.iter_mut().find(|enemy| enemy.id == target_id) else {
            return;
        };
        enemy.hp -= damage;
        if let Some(poison) = poison {
            enemy.poison = Some(poison);
        }
    }

    /// Applies each poisoned enemy's [`PoisonStatus::magnitude`] as damage,
    /// decrements `remaining_ticks`, and clears the status once it reaches
    /// zero. Runs once per [`GameState::advance_tick`], independent of
    /// `dt`, matching how [`resolve_tower_damage`] applies damage "per
    /// tick" rather than per second.
    fn resolve_poison_damage(&mut self) {
        for enemy in &mut self.enemies {
            let Some(status) = enemy.poison.as_mut() else {
                continue;
            };
            enemy.hp -= status.magnitude;
            status.remaining_ticks = status.remaining_ticks.saturating_sub(1);
            if status.remaining_ticks == 0 {
                enemy.poison = None;
            }
        }
    }

    /// Removes every enemy with `hp <= 0`, awarding
    /// [`EnemyKind::emas_reward`] for each.
    fn resolve_deaths(&mut self) {
        let mut emas_gained = 0u32;
        self.enemies.retain(|enemy| {
            if enemy.hp <= 0 {
                emas_gained += enemy.kind.emas_reward();
                false
            } else {
                true
            }
        });
        self.emas += emas_gained;
    }

    /// Whether the level has resolved to victory or defeat, or is still
    /// being played. A pure read: callers (the Bevy layer, or tests) check
    /// this after each [`GameState::advance_tick`] rather than `GameState`
    /// pushing an event when it changes.
    #[must_use]
    pub fn outcome(&self) -> LevelOutcome {
        // Checked first: a Nyawa Rakyat wipe on the very tick the last wave
        // finishes is still a loss, not a last-second win.
        if self.nyawa_rakyat == 0 {
            LevelOutcome::Defeat
        } else if matches!(self.wave_phase, WavePhase::Finished) && self.enemies.is_empty() {
            LevelOutcome::Victory
        } else {
            LevelOutcome::InProgress
        }
    }
}

/// Whether a level is still being played, won, or lost — see
/// [`GameState::outcome`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LevelOutcome {
    InProgress,
    Victory,
    Defeat,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A minimal fixture: a 3x3 grid with a straight 3-cell path, mirroring
    /// `crypt-crawler::combat_tests`'s hand-built minimal-state style rather
    /// than exercising a full `levels::babak_1_levels` layout.
    fn minimal_state() -> GameState {
        GameState {
            grid_width: 3,
            grid_height: 3,
            path: vec![
                GridPosition { x: 0, y: 1 },
                GridPosition { x: 1, y: 1 },
                GridPosition { x: 2, y: 1 },
            ],
            towers: Vec::new(),
            enemies: Vec::new(),
            next_enemy_id: 0,
            wira: WiraState {
                position: GridPosition { x: 0, y: 1 },
                skill_cooldown: 0,
            },
            wira_attack_targets: Vec::new(),
            tower_attack_targets: Vec::new(),
            melee_attack_targets: Vec::new(),
            waves: Vec::new(),
            wave_index: 0,
            wave_timer: 0.0,
            wave_phase: WavePhase::Finished,
            emas: 10,
            nyawa_rakyat: 5,
            max_nyawa_rakyat: 5,
            rank: Rank::Prajurit,
        }
    }

    /// `minimal_state()` plus a single two-entry wave, for wave/spawn/tick
    /// tests. Countdown is short (2.0s) so tests don't need many ticks to
    /// reach `Spawning`.
    fn state_with_one_wave() -> GameState {
        let mut state = minimal_state();
        state.waves = vec![Wave {
            countdown: 2.0,
            entries: vec![
                WaveEntry {
                    kind: EnemyKind::PrajuritRival,
                    count: 2,
                    spawn_interval: 1.0,
                },
                WaveEntry {
                    kind: EnemyKind::PerampokBayangan,
                    count: 1,
                    spawn_interval: 1.0,
                },
            ],
        }];
        state.wave_timer = 2.0;
        state.wave_phase = WavePhase::Countdown;
        state
    }

    #[test]
    fn minimal_fixture_has_no_towers_or_enemies_yet() {
        let state = minimal_state();
        assert!(state.towers.is_empty());
        assert!(state.enemies.is_empty());
    }

    #[test]
    fn is_path_cell_true_for_path_and_false_for_off_path() {
        let state = minimal_state();
        assert!(state.is_path_cell(GridPosition { x: 1, y: 1 }));
        assert!(!state.is_path_cell(GridPosition { x: 1, y: 0 }));
    }

    #[test]
    fn place_tower_puts_the_selected_archetype_on_an_open_cell() {
        let mut state = minimal_state();
        state.emas = 50;

        let position = GridPosition { x: 1, y: 0 };
        assert_eq!(
            state.place_tower(position, TowerKind::MenaraPemanah),
            Ok(())
        );

        assert_eq!(
            state.towers,
            vec![PlacedTower {
                position,
                kind: TowerKind::MenaraPemanah,
                tier: 1,
                emas_spent: 30,
                cooldown_secs: 0.0,
            }]
        );
        assert_eq!(state.emas, 20);
    }

    #[test]
    fn place_tower_is_rejected_on_an_occupied_cell_leaving_state_unchanged() {
        let mut state = minimal_state();
        state.emas = 100;
        let position = GridPosition { x: 1, y: 0 };
        state
            .place_tower(position, TowerKind::MenaraTombak)
            .expect("first placement on an open cell should succeed");

        let before = state.clone();
        assert_eq!(
            state.place_tower(position, TowerKind::MenaraPemanah),
            Err(TowerActionError::CellOccupied)
        );
        assert_eq!(state, before);
    }

    #[test]
    fn place_tower_is_rejected_on_wiras_cell_leaving_state_unchanged() {
        let mut state = minimal_state();
        state.emas = 100;
        // Wira starts on a path cell in `minimal_state()`, which is already
        // rejected as `CellOnPath` — move him to open ground first so this
        // test exercises the Wira-occupancy check specifically.
        state
            .move_wira(GridPosition { x: 1, y: 0 })
            .expect("move to an open cell should succeed");
        let before = state.clone();

        assert_eq!(
            state.place_tower(state.wira.position, TowerKind::MenaraTombak),
            Err(TowerActionError::CellOccupied)
        );
        assert_eq!(state, before);
    }

    #[test]
    fn place_tower_is_rejected_on_a_path_cell_leaving_state_unchanged() {
        let mut state = minimal_state();
        state.emas = 100;
        let before = state.clone();

        assert_eq!(
            state.place_tower(GridPosition { x: 1, y: 1 }, TowerKind::MenaraTombak),
            Err(TowerActionError::CellOnPath)
        );
        assert_eq!(state, before);
    }

    #[test]
    fn place_tower_is_rejected_outside_the_grid_leaving_state_unchanged() {
        let mut state = minimal_state();
        state.emas = 100;
        let before = state.clone();

        assert_eq!(
            state.place_tower(GridPosition { x: 3, y: 0 }, TowerKind::MenaraTombak),
            Err(TowerActionError::OutOfBounds)
        );
        assert_eq!(state, before);
    }

    #[test]
    fn place_tower_is_rejected_without_enough_emas_leaving_state_unchanged() {
        let mut state = minimal_state();
        state.emas = 19;
        let before = state.clone();

        assert_eq!(
            state.place_tower(GridPosition { x: 1, y: 0 }, TowerKind::MenaraTombak),
            Err(TowerActionError::NotEnoughEmas)
        );
        assert_eq!(state, before);
    }

    #[test]
    fn place_tower_is_rejected_below_the_archetypes_unlock_rank_leaving_state_unchanged() {
        let mut state = minimal_state();
        state.emas = 100;
        assert_eq!(state.rank, Rank::Prajurit);
        let before = state.clone();

        assert_eq!(
            state.place_tower(GridPosition { x: 1, y: 0 }, TowerKind::MenaraSumpitan),
            Err(TowerActionError::RankTooLow)
        );
        assert_eq!(state, before);
    }

    #[test]
    fn place_tower_accepts_menara_sumpitan_once_rank_kopral_is_reached() {
        let mut state = minimal_state();
        state.emas = 100;
        state.rank = Rank::Kopral;

        let position = GridPosition { x: 1, y: 0 };
        assert_eq!(
            state.place_tower(position, TowerKind::MenaraSumpitan),
            Ok(())
        );
        assert_eq!(
            state.tower_at(position).unwrap().kind,
            TowerKind::MenaraSumpitan
        );
    }

    #[test]
    fn place_tower_accepts_menara_lantaka_once_rank_kopral_is_reached() {
        let mut state = minimal_state();
        state.emas = 100;
        state.rank = Rank::Kopral;

        let position = GridPosition { x: 1, y: 0 };
        assert_eq!(
            state.place_tower(position, TowerKind::MenaraLantaka),
            Ok(())
        );
        assert_eq!(
            state.tower_at(position).unwrap().kind,
            TowerKind::MenaraLantaka
        );
    }

    #[test]
    fn menara_lantaka_walks_through_exactly_three_tiers_and_sells_for_partial_refund() {
        let mut state = minimal_state();
        state.emas = 200;
        state.rank = Rank::Kopral;
        let position = GridPosition { x: 0, y: 0 };
        state
            .place_tower(position, TowerKind::MenaraLantaka)
            .expect("placement on an open cell should succeed");
        assert_eq!(state.emas, 165);

        // tier 1 -> 2 costs base_place_cost * 1 == 35
        assert_eq!(state.upgrade_tower(position), Ok(2));
        assert_eq!(state.emas, 130);
        // tier 2 -> 3 costs base_place_cost * 2 == 70
        assert_eq!(state.upgrade_tower(position), Ok(3));
        assert_eq!(state.emas, 60);
        assert_eq!(
            state.upgrade_tower(position),
            Err(TowerActionError::AlreadyMaxTier)
        );

        // 50% of the 35 + 35 + 70 = 140 Emas spent on this tower.
        assert_eq!(state.sell_tower(position), Ok(70));
        assert_eq!(state.emas, 130);
        assert!(state.towers.is_empty());
    }

    #[test]
    fn menara_lantaka_splash_hits_every_enemy_within_radius_and_excludes_enemies_outside() {
        let mut state = minimal_state();
        state.emas = 100;
        state.rank = Rank::Kopral;
        // Out of Wira's `WIRA_ATTACK_RANGE` so his automatic attack doesn't
        // add unrelated damage — this test is only about tower splash.
        state.wira.position = GridPosition { x: -10, y: -10 };
        let tower_position = GridPosition { x: 0, y: 0 };
        state
            .place_tower(tower_position, TowerKind::MenaraLantaka)
            .expect("placement on an open cell should succeed");
        // Primary target: nearest to the tower (Chebyshev distance 1).
        state.enemies.push(EnemyUnit {
            id: 1,
            kind: EnemyKind::PerampokBayangan,
            hp: 30,
            position: GridPosition { x: 1, y: 1 },
            path_index: 1,
            progress: 0.0,
            poison: None,
        });
        // Distance 1 from the *primary target*, so inside its splash radius.
        state.enemies.push(EnemyUnit {
            id: 2,
            kind: EnemyKind::PerampokBayangan,
            hp: 30,
            position: GridPosition { x: 2, y: 1 },
            path_index: 2,
            progress: 0.0,
            poison: None,
        });
        // Distance 2 from the primary target: in the tower's range, but
        // outside the splash radius.
        state.enemies.push(EnemyUnit {
            id: 3,
            kind: EnemyKind::PerampokBayangan,
            hp: 30,
            position: GridPosition { x: 3, y: 1 },
            path_index: 2,
            progress: 0.0,
            poison: None,
        });

        state.advance_tick(0.0);

        // Like every ranged tower, nothing is damaged yet just from
        // `advance_tick` — `resolve_tower_damage` only queues the shots for
        // the Bevy layer to fire visually (see `GameState::apply_ranged_hit`).
        let damage = i32::try_from(tower_stats(TowerKind::MenaraLantaka, 1).damage).unwrap();
        assert_eq!(state.enemies[0].hp, 30);
        assert_eq!(state.enemies[1].hp, 30);
        assert_eq!(state.enemies[2].hp, 30);
        // One `tower_attack_targets` entry per enemy actually hit (primary
        // plus the one in-radius splash victim, both from the same tower
        // cell), so `sync::spawn_attack_projectiles` fires a shot at each —
        // the out-of-radius enemy gets no entry at all. Splash never applies
        // poison, since no archetype has both.
        assert_eq!(
            state.tower_attack_targets,
            vec![
                TowerAttackTarget {
                    origin: tower_position,
                    target_id: 1,
                    damage,
                    poison: None,
                },
                TowerAttackTarget {
                    origin: tower_position,
                    target_id: 2,
                    damage,
                    poison: None,
                },
            ]
        );

        // The Bevy layer applies each recorded hit once its projectile
        // actually reaches its target — simulated here directly.
        for target in state.tower_attack_targets.clone() {
            state.apply_ranged_hit(target.target_id, target.damage, target.poison);
        }
        assert_eq!(state.enemies[0].hp, 30 - damage);
        assert_eq!(state.enemies[1].hp, 30 - damage);
        assert_eq!(state.enemies[2].hp, 30);
        assert!(state.enemies.iter().all(|enemy| enemy.poison.is_none()));
    }

    #[test]
    fn menara_sumpitan_walks_through_exactly_three_tiers_and_sells_for_partial_refund() {
        let mut state = minimal_state();
        state.emas = 100;
        state.rank = Rank::Kopral;
        let position = GridPosition { x: 0, y: 0 };
        state
            .place_tower(position, TowerKind::MenaraSumpitan)
            .expect("placement on an open cell should succeed");
        assert_eq!(state.emas, 75);

        // tier 1 -> 2 costs base_place_cost * 1 == 25
        assert_eq!(state.upgrade_tower(position), Ok(2));
        assert_eq!(state.emas, 50);
        // tier 2 -> 3 costs base_place_cost * 2 == 50
        assert_eq!(state.upgrade_tower(position), Ok(3));
        assert_eq!(state.emas, 0);
        assert_eq!(
            state.upgrade_tower(position),
            Err(TowerActionError::AlreadyMaxTier)
        );

        // 50% of the 25 + 25 + 50 = 100 Emas spent on this tower.
        assert_eq!(state.sell_tower(position), Ok(50));
        assert_eq!(state.emas, 50);
        assert!(state.towers.is_empty());
    }

    #[test]
    fn upgrade_tower_walks_a_tombak_through_exactly_three_tiers() {
        let mut state = minimal_state();
        state.emas = 100;
        let position = GridPosition { x: 0, y: 0 };
        state
            .place_tower(position, TowerKind::MenaraTombak)
            .expect("placement on an open cell should succeed");
        assert_eq!(state.emas, 80);

        // tier 1 -> 2 costs base_place_cost * 1 == 20
        assert_eq!(state.upgrade_tower(position), Ok(2));
        assert_eq!(state.emas, 60);
        // tier 2 -> 3 costs base_place_cost * 2 == 40
        assert_eq!(state.upgrade_tower(position), Ok(3));
        assert_eq!(state.emas, 20);

        // 3 is the cap: no fourth tier exists.
        assert_eq!(
            state.upgrade_tower(position),
            Err(TowerActionError::AlreadyMaxTier)
        );
        assert_eq!(state.emas, 20);

        let tower = state
            .tower_at(position)
            .expect("tower should still be there");
        assert_eq!(tower.tier, MAX_TOWER_TIER);
        assert_eq!(tower.emas_spent, 20 + 20 + 40);
    }

    #[test]
    fn upgrade_tower_is_rejected_without_enough_emas_leaving_state_unchanged() {
        let mut state = minimal_state();
        state.emas = 39;
        let position = GridPosition { x: 0, y: 0 };
        state
            .place_tower(position, TowerKind::MenaraPemanah)
            .expect("placement on an open cell should succeed");
        assert_eq!(state.emas, 9);

        let before = state.clone();
        assert_eq!(
            state.upgrade_tower(position),
            Err(TowerActionError::NotEnoughEmas)
        );
        assert_eq!(state, before);
    }

    #[test]
    fn upgrade_tower_is_rejected_on_an_empty_cell() {
        let mut state = minimal_state();
        let before = state.clone();

        assert_eq!(
            state.upgrade_tower(GridPosition { x: 2, y: 2 }),
            Err(TowerActionError::NoTowerAtCell)
        );
        assert_eq!(state, before);
    }

    #[test]
    fn tower_stats_scale_damage_per_tier_but_never_range() {
        assert_eq!(
            tower_stats(TowerKind::MenaraTombak, 1),
            TowerStats {
                damage: 5,
                range: 1
            }
        );
        // 1.5x and 2.0x of 5, floored.
        assert_eq!(
            tower_stats(TowerKind::MenaraTombak, 2),
            TowerStats {
                damage: 7,
                range: 1
            }
        );
        assert_eq!(
            tower_stats(TowerKind::MenaraTombak, 3),
            TowerStats {
                damage: 10,
                range: 1
            }
        );

        // 1.0x/1.5x/2.0x of 4, floored; a ranged tower stays ranged.
        assert_eq!(
            tower_stats(TowerKind::MenaraPemanah, 1),
            TowerStats {
                damage: 4,
                range: 3
            }
        );
        assert_eq!(
            tower_stats(TowerKind::MenaraPemanah, 2),
            TowerStats {
                damage: 6,
                range: 3
            }
        );
        assert_eq!(
            tower_stats(TowerKind::MenaraPemanah, 3),
            TowerStats {
                damage: 8,
                range: 3
            }
        );
    }

    #[test]
    fn sell_tower_refunds_half_the_placement_cost_and_clears_the_cell() {
        let mut state = minimal_state();
        state.emas = 30;
        let position = GridPosition { x: 1, y: 0 };
        state
            .place_tower(position, TowerKind::MenaraPemanah)
            .expect("placement on an open cell should succeed");
        assert_eq!(state.emas, 0);

        assert_eq!(state.sell_tower(position), Ok(15));
        assert_eq!(state.emas, 15);
        assert!(state.towers.is_empty());
    }

    #[test]
    fn sell_tower_refunds_half_of_placement_plus_upgrades() {
        let mut state = minimal_state();
        state.emas = 200;
        let position = GridPosition { x: 1, y: 0 };
        state
            .place_tower(position, TowerKind::MenaraTombak)
            .expect("placement on an open cell should succeed");
        state.upgrade_tower(position).expect("tier 1 -> 2");
        state.upgrade_tower(position).expect("tier 2 -> 3");
        // 200 - (20 + 20 + 40)
        assert_eq!(state.emas, 120);

        // 50% of 80 Emas spent on this tower.
        assert_eq!(state.sell_tower(position), Ok(40));
        assert_eq!(state.emas, 160);
        assert!(state.towers.is_empty());
    }

    #[test]
    fn sell_refund_floors_an_odd_total_spend() {
        let mut state = minimal_state();
        state.emas = 100;
        let position = GridPosition { x: 1, y: 0 };
        state.towers.push(PlacedTower {
            position,
            kind: TowerKind::MenaraTombak,
            tier: 1,
            emas_spent: 25,
            cooldown_secs: 0.0,
        });

        // 50% of 25 is 12.5 -> floored to 12.
        assert_eq!(state.sell_tower(position), Ok(12));
        assert_eq!(state.emas, 112);
    }

    #[test]
    fn sell_tower_is_rejected_on_an_empty_cell() {
        let mut state = minimal_state();
        let before = state.clone();

        assert_eq!(
            state.sell_tower(GridPosition { x: 2, y: 2 }),
            Err(TowerActionError::NoTowerAtCell)
        );
        assert_eq!(state, before);
    }

    #[test]
    fn sold_cell_can_be_built_on_again() {
        let mut state = minimal_state();
        state.emas = 100;
        let position = GridPosition { x: 1, y: 0 };
        state
            .place_tower(position, TowerKind::MenaraTombak)
            .expect("placement on an open cell should succeed");
        state.sell_tower(position).expect("sell should succeed");

        assert_eq!(
            state.place_tower(position, TowerKind::MenaraPemanah),
            Ok(())
        );
        assert_eq!(state.towers.len(), 1);
        assert_eq!(state.towers[0].kind, TowerKind::MenaraPemanah);
    }

    #[test]
    fn enemy_takes_tower_damage_from_towers_in_range_each_tick() {
        let mut state = minimal_state();
        state.emas = 100;
        // Out of Wira's `WIRA_ATTACK_RANGE` so his automatic attack doesn't
        // add unrelated damage — this test is only about tower damage.
        state.wira.position = GridPosition { x: -10, y: -10 };
        state
            .place_tower(GridPosition { x: 1, y: 0 }, TowerKind::MenaraTombak)
            .expect("placement on an open cell should succeed");
        state.enemies.push(EnemyUnit {
            id: 1,
            kind: EnemyKind::PrajuritRival,
            hp: 20,
            position: GridPosition { x: 1, y: 1 },
            path_index: 1,
            progress: 0.0,
            poison: None,
        });

        state.advance_tick(0.0);

        // MenaraTombak tier 1 deals 5 damage; the enemy sits adjacent (in range 1).
        assert_eq!(state.enemies[0].hp, 15);
    }

    #[test]
    fn enemy_out_of_tower_range_is_not_damaged() {
        let mut state = minimal_state();
        state.emas = 100;
        // Out of Wira's `WIRA_ATTACK_RANGE` so his automatic attack doesn't
        // add unrelated damage — this test is only about tower range.
        state.wira.position = GridPosition { x: -10, y: -10 };
        state
            .place_tower(GridPosition { x: 0, y: 0 }, TowerKind::MenaraTombak)
            .expect("placement on an open cell should succeed");
        state.enemies.push(EnemyUnit {
            id: 1,
            kind: EnemyKind::PrajuritRival,
            hp: 20,
            position: GridPosition { x: 2, y: 1 },
            path_index: 2,
            progress: 0.0,
            poison: None,
        });

        state.advance_tick(0.0);

        assert_eq!(state.enemies[0].hp, 20);
    }

    #[test]
    fn tower_damage_applies_only_to_nearest_enemy_in_range() {
        let mut state = minimal_state();
        state.emas = 100;
        // Out of Wira's `WIRA_ATTACK_RANGE` so his automatic attack doesn't
        // add unrelated damage — this test is only about tower damage.
        state.wira.position = GridPosition { x: -10, y: -10 };
        state
            .place_tower(GridPosition { x: 0, y: 0 }, TowerKind::MenaraPemanah)
            .expect("placement on an open cell should succeed");
        state.enemies.push(EnemyUnit {
            id: 1,
            kind: EnemyKind::PrajuritRival,
            hp: 10,
            position: GridPosition { x: 0, y: 1 },
            path_index: 0,
            progress: 0.0,
            poison: None,
        });
        state.enemies.push(EnemyUnit {
            id: 2,
            kind: EnemyKind::PrajuritRival,
            hp: 10,
            position: GridPosition { x: 2, y: 1 },
            path_index: 2,
            progress: 0.0,
            poison: None,
        });

        state.advance_tick(0.0);

        // MenaraPemanah is ranged: `resolve_tower_damage` only ever records
        // the shot for the Bevy layer to fire visually — `GameState` never
        // decides when it lands (see `GameState::apply_ranged_hit`), so
        // nothing is damaged yet just from `advance_tick`.
        assert_eq!(state.enemies[0].hp, 10);
        assert_eq!(state.enemies[1].hp, 10);
        // `tower_attack_targets` (which `sync::spawn_attack_projectiles`
        // reads to launch the projectile) must record only that same single
        // hit, not one entry per enemy in range.
        let pemanah_stats = tower_stats(TowerKind::MenaraPemanah, 1);
        assert_eq!(
            state.tower_attack_targets,
            vec![TowerAttackTarget {
                origin: GridPosition { x: 0, y: 0 },
                target_id: 1,
                damage: i32::try_from(pemanah_stats.damage).unwrap(),
                poison: None,
            }]
        );
        // Melee-only, so a ranged tower's shot never shows up here.
        assert!(state.melee_attack_targets.is_empty());

        // The Bevy layer applies the recorded hit once its projectile
        // actually reaches the target — simulated here directly.
        let target = state.tower_attack_targets[0];
        state.apply_ranged_hit(target.target_id, target.damage, target.poison);

        // MenaraPemanah tier 1 deals 4 damage at range 3; both enemies
        // (Chebyshev distance 1 and 2) are in range, but only the nearer
        // one (distance 1) is damaged — single-target, not AoE.
        assert_eq!(state.enemies[0].hp, 6);
        assert_eq!(state.enemies[1].hp, 10);
    }

    #[test]
    fn ranged_tower_damage_lands_only_via_apply_ranged_hit_not_advance_tick() {
        let mut state = minimal_state();
        state.emas = 100;
        // Out of Wira's `WIRA_ATTACK_RANGE` so his automatic attack doesn't
        // add unrelated damage — this test is only about the hand-off to
        // `apply_ranged_hit`.
        state.wira.position = GridPosition { x: -10, y: -10 };
        state
            .place_tower(GridPosition { x: 0, y: 0 }, TowerKind::MenaraPemanah)
            .expect("placement on an open cell should succeed");
        state.enemies.push(EnemyUnit {
            id: 1,
            kind: EnemyKind::PrajuritRival,
            hp: 10,
            position: GridPosition { x: 2, y: 1 },
            path_index: 2,
            progress: 0.0,
            poison: None,
        });

        state.advance_tick(0.0);

        // The firing tick: exactly one shot launched, no damage applied by
        // `advance_tick` itself.
        assert_eq!(state.enemies[0].hp, 10);
        let pemanah_stats = tower_stats(TowerKind::MenaraPemanah, 1);
        assert_eq!(
            state.tower_attack_targets,
            vec![TowerAttackTarget {
                origin: GridPosition { x: 0, y: 0 },
                target_id: 1,
                damage: i32::try_from(pemanah_stats.damage).unwrap(),
                poison: None,
            }]
        );

        // Repeated ticks still don't damage anything on their own: the
        // tower is on cooldown and `GameState` never applies a ranged hit
        // by itself.
        state.advance_tick(0.0);
        assert_eq!(state.enemies[0].hp, 10);
        assert!(state.tower_attack_targets.is_empty());

        // Only calling `apply_ranged_hit` — the Bevy layer's stand-in for
        // "the projectile just reached the enemy" — actually lands it.
        state.apply_ranged_hit(1, i32::try_from(pemanah_stats.damage).unwrap(), None);
        assert_eq!(state.enemies[0].hp, 6);
    }

    #[test]
    fn apply_ranged_hit_is_a_no_op_once_the_target_is_gone() {
        let mut state = minimal_state();
        state.enemies.push(EnemyUnit {
            id: 1,
            kind: EnemyKind::PrajuritRival,
            hp: 10,
            position: GridPosition { x: 1, y: 1 },
            path_index: 1,
            progress: 0.0,
            poison: None,
        });

        // The target already left `self.enemies` (killed by something
        // else, or through the gate) by the time its shot would have
        // arrived: the hit must simply evaporate, not panic or touch a
        // different enemy.
        state.apply_ranged_hit(999, 5, None);

        assert_eq!(state.enemies[0].hp, 10);
    }

    #[test]
    fn fixed_cooldown_does_not_shrink_for_a_near_target_the_way_the_old_distance_based_one_would() {
        let mut state = minimal_state();
        state.emas = 100;
        // Out of Wira's `WIRA_ATTACK_RANGE` so his automatic attack doesn't
        // add unrelated damage — this test is only about cooldown timing.
        state.wira.position = GridPosition { x: -10, y: -10 };
        state
            .place_tower(GridPosition { x: 0, y: 0 }, TowerKind::MenaraPemanah)
            .expect("placement on an open cell should succeed");
        state.enemies.push(EnemyUnit {
            id: 1,
            kind: EnemyKind::PrajuritRival,
            // Chebyshev distance 1: the closest possible in-range target, so
            // the old distance-derived cooldown would have been as short as
            // it ever gets (1 tick). The fixed cooldown must still take its
            // full 1.0s (3 calls, per `attack_cooldown_secs`'s
            // check-then-decrement pattern) regardless of distance.
            hp: 10,
            position: GridPosition { x: 1, y: 0 },
            path_index: 0,
            progress: 0.0,
            poison: None,
        });

        state.advance_tick(0.0); // shot 1 fired
        assert_eq!(state.tower_attack_targets.len(), 1);
        assert_eq!(state.tower_attack_targets[0].target_id, 1);

        // Still on cooldown for the next two ticks, regardless of how close
        // the target was — cooldown and travel distance are independent.
        state.advance_tick(0.0);
        assert!(state.tower_attack_targets.is_empty());
        state.advance_tick(0.0);
        assert!(state.tower_attack_targets.is_empty());

        // Only now — 3 calls after the first shot — is the fixed cooldown
        // spent and the tower free to fire again.
        state.advance_tick(0.0);
        assert_eq!(state.tower_attack_targets.len(), 1);
        assert_eq!(state.tower_attack_targets[0].target_id, 1);
    }

    #[test]
    fn enemy_dies_and_awards_emas_when_hp_reaches_zero() {
        let mut state = minimal_state();
        state.emas = 100;
        state
            .place_tower(GridPosition { x: 1, y: 0 }, TowerKind::MenaraTombak)
            .expect("placement on an open cell should succeed");
        state.enemies.push(EnemyUnit {
            id: 1,
            kind: EnemyKind::PrajuritRival,
            hp: 5,
            position: GridPosition { x: 1, y: 1 },
            path_index: 1,
            progress: 0.0,
            poison: None,
        });
        let emas_before = state.emas;

        state.advance_tick(0.0);

        assert!(state.enemies.is_empty());
        assert_eq!(
            state.emas,
            emas_before + EnemyKind::PrajuritRival.emas_reward()
        );
    }

    #[test]
    fn menara_sumpitan_hit_deals_instant_damage_and_applies_poison() {
        let mut state = minimal_state();
        state.emas = 100;
        state.rank = Rank::Kopral;
        // Out of Wira's `WIRA_ATTACK_RANGE` so his automatic attack doesn't
        // add unrelated damage — this test is only about tower damage/poison.
        state.wira.position = GridPosition { x: -10, y: -10 };
        state
            .place_tower(GridPosition { x: 1, y: 0 }, TowerKind::MenaraSumpitan)
            .expect("placement on an open cell should succeed");
        state.enemies.push(EnemyUnit {
            id: 1,
            kind: EnemyKind::PerampokBayangan,
            hp: 30,
            position: GridPosition { x: 1, y: 1 },
            path_index: 1,
            progress: 0.0,
            poison: None,
        });

        state.advance_tick(0.0);

        // Ranged: `resolve_tower_damage` only records the shot — nothing is
        // damaged or poisoned until the Bevy layer's projectile actually
        // reaches the enemy and calls `apply_ranged_hit`.
        assert_eq!(state.enemies[0].hp, 30);
        assert_eq!(state.enemies[0].poison, None);
        let instant_damage = tower_stats(TowerKind::MenaraSumpitan, 1).damage;
        let poison_magnitude = TowerKind::MenaraSumpitan.poison_magnitude(1).unwrap();
        let target = state.tower_attack_targets[0];
        assert_eq!(target.damage, i32::try_from(instant_damage).unwrap());
        assert_eq!(
            target.poison,
            Some(PoisonStatus {
                magnitude: i32::try_from(poison_magnitude).unwrap(),
                remaining_ticks: POISON_DURATION_TICKS,
            })
        );

        // The dart "arrives": both its damage and its poison land at once.
        state.apply_ranged_hit(target.target_id, target.damage, target.poison);

        assert_eq!(
            state.enemies[0].hp,
            30 - i32::try_from(instant_damage).unwrap()
        );
        assert_eq!(
            state.enemies[0].poison,
            Some(PoisonStatus {
                magnitude: i32::try_from(poison_magnitude).unwrap(),
                remaining_ticks: POISON_DURATION_TICKS,
            })
        );
    }

    #[test]
    fn poison_ticks_down_and_applies_damage_across_multiple_ticks_then_expires() {
        let mut state = minimal_state();
        // Out of Wira's `WIRA_ATTACK_RANGE` so his automatic attack doesn't
        // add unrelated damage — this test is only about poison ticking.
        state.wira.position = GridPosition { x: -10, y: -10 };
        state.enemies.push(EnemyUnit {
            id: 1,
            kind: EnemyKind::PerampokBayangan,
            hp: 30,
            position: GridPosition { x: 1, y: 1 },
            path_index: 1,
            progress: 0.0,
            poison: Some(PoisonStatus {
                magnitude: 3,
                remaining_ticks: 2,
            }),
        });

        state.advance_tick(0.0);
        assert_eq!(state.enemies[0].hp, 27);
        assert_eq!(
            state.enemies[0].poison,
            Some(PoisonStatus {
                magnitude: 3,
                remaining_ticks: 1
            })
        );

        state.advance_tick(0.0);
        assert_eq!(state.enemies[0].hp, 24);
        assert_eq!(state.enemies[0].poison, None);

        // Poison expired: a further tick deals no more damage.
        state.advance_tick(0.0);
        assert_eq!(state.enemies[0].hp, 24);
    }

    #[test]
    fn repeat_hit_on_an_already_poisoned_enemy_refreshes_rather_than_stacks() {
        let mut state = minimal_state();
        state.emas = 100;
        state.rank = Rank::Kopral;
        // Out of Wira's `WIRA_ATTACK_RANGE` so his automatic attack doesn't
        // add unrelated damage — this test is only about tower damage/poison.
        state.wira.position = GridPosition { x: -10, y: -10 };
        state
            .place_tower(GridPosition { x: 1, y: 0 }, TowerKind::MenaraSumpitan)
            .expect("placement on an open cell should succeed");
        state.enemies.push(EnemyUnit {
            id: 1,
            kind: EnemyKind::KomandanBayangan,
            hp: 200,
            position: GridPosition { x: 1, y: 1 },
            path_index: 1,
            progress: 0.0,
            // A stale application from some earlier, different source: a
            // much higher magnitude, and still running when the Sumpitan's
            // dart lands (it has to outlive the dart's travel time for this
            // to test refreshing rather than a natural expiry).
            poison: Some(PoisonStatus {
                magnitude: 50,
                remaining_ticks: 3,
            }),
        });

        // The dart is queued this tick — still just recorded, not landed —
        // while the stale poison keeps ticking down independently.
        state.advance_tick(0.0);
        assert_eq!(
            state.enemies[0].poison,
            Some(PoisonStatus {
                magnitude: 50,
                remaining_ticks: 2,
            }),
            "the stale application should still be ticking while the dart is in flight"
        );

        // The dart "arrives".
        let target = state.tower_attack_targets[0];
        state.apply_ranged_hit(target.target_id, target.damage, target.poison);

        let poison_magnitude = TowerKind::MenaraSumpitan.poison_magnitude(1).unwrap();
        // Refreshed to the new hit's magnitude/duration, not summed with
        // the stale 999-magnitude application.
        assert_eq!(
            state.enemies[0].poison,
            Some(PoisonStatus {
                magnitude: i32::try_from(poison_magnitude).unwrap(),
                remaining_ticks: POISON_DURATION_TICKS,
            })
        );
    }

    #[test]
    fn enemy_killed_by_poison_damage_alone_is_removed_and_awards_emas() {
        let mut state = minimal_state();
        // Out of Wira's `WIRA_ATTACK_RANGE` so his automatic attack doesn't
        // also contribute damage — this test is only about poison alone.
        state.wira.position = GridPosition { x: -10, y: -10 };
        state.enemies.push(EnemyUnit {
            id: 1,
            kind: EnemyKind::PemanahBayangan,
            hp: 3,
            position: GridPosition { x: 1, y: 1 },
            path_index: 1,
            progress: 0.0,
            poison: Some(PoisonStatus {
                magnitude: 3,
                remaining_ticks: 1,
            }),
        });
        let emas_before = state.emas;

        state.advance_tick(0.0);

        assert!(state.enemies.is_empty());
        assert_eq!(
            state.emas,
            emas_before + EnemyKind::PemanahBayangan.emas_reward()
        );
    }

    #[test]
    fn enemy_reaching_the_gate_reduces_nyawa_rakyat_and_is_removed() {
        let mut state = minimal_state();
        let last_index = state.path.len() - 1;
        state.enemies.push(EnemyUnit {
            id: 1,
            kind: EnemyKind::PrajuritRival,
            hp: 20,
            position: state.path[last_index],
            path_index: last_index,
            progress: 0.0,
            poison: None,
        });
        let nyawa_before = state.nyawa_rakyat;

        state.advance_tick(1.0);

        assert!(state.enemies.is_empty());
        assert_eq!(
            state.nyawa_rakyat,
            nyawa_before - EnemyKind::PrajuritRival.gate_damage()
        );
    }

    #[test]
    #[allow(clippy::float_cmp)] // deterministic single-step arithmetic, not accumulated error
    fn enemy_moves_along_the_path_according_to_its_speed() {
        let mut state = minimal_state();
        state.enemies.push(EnemyUnit {
            id: 1,
            kind: EnemyKind::PrajuritRival,
            hp: 20,
            position: state.path[0],
            path_index: 0,
            progress: 0.0,
            poison: None,
        });

        state.advance_tick(0.5);

        let expected_progress = EnemyKind::PrajuritRival.speed() * 0.5;
        assert_eq!(state.enemies[0].path_index, 0);
        assert_eq!(state.enemies[0].position, state.path[0]);
        assert_eq!(state.enemies[0].progress, expected_progress);
    }

    #[test]
    #[allow(clippy::float_cmp)] // deterministic single-step arithmetic, not accumulated error
    fn pengintai_bayangan_moves_along_the_path_according_to_its_speed() {
        let mut state = minimal_state();
        // Out of Wira's `WIRA_ATTACK_RANGE` so his automatic attack can't
        // kill the frail scout before movement is asserted.
        state.wira.position = GridPosition { x: -10, y: -10 };
        state.enemies.push(EnemyUnit {
            id: 1,
            kind: EnemyKind::PengintaiBayangan,
            hp: EnemyKind::PengintaiBayangan.max_hp(),
            position: state.path[0],
            path_index: 0,
            progress: 0.0,
            poison: None,
        });

        // speed 2.0 * dt 0.25 == 0.5: half a cell, so the scout stays on
        // its starting cell with sub-cell progress only.
        state.advance_tick(0.25);

        let expected_progress = EnemyKind::PengintaiBayangan.speed() * 0.25;
        assert_eq!(state.enemies[0].path_index, 0);
        assert_eq!(state.enemies[0].position, state.path[0]);
        assert_eq!(state.enemies[0].progress, expected_progress);
    }

    #[test]
    fn pengintai_bayangan_killed_awards_its_emas_reward() {
        let mut state = minimal_state();
        // Out of Wira's `WIRA_ATTACK_RANGE` so his automatic attack doesn't
        // also contribute damage — this test is only about the reward.
        state.wira.position = GridPosition { x: -10, y: -10 };
        state.enemies.push(EnemyUnit {
            id: 1,
            kind: EnemyKind::PengintaiBayangan,
            hp: 3,
            position: GridPosition { x: 1, y: 1 },
            path_index: 1,
            progress: 0.0,
            poison: Some(PoisonStatus {
                magnitude: 3,
                remaining_ticks: 1,
            }),
        });
        let emas_before = state.emas;

        state.advance_tick(0.0);

        assert!(state.enemies.is_empty());
        assert_eq!(
            state.emas,
            emas_before + EnemyKind::PengintaiBayangan.emas_reward()
        );
    }

    #[test]
    fn pengintai_bayangan_stats_differ_from_every_other_archetype() {
        let scout = EnemyKind::PengintaiBayangan;
        for other in [
            EnemyKind::PerampokBayangan,
            EnemyKind::PemanahBayangan,
            EnemyKind::PrajuritRival,
            EnemyKind::KomandanBayangan,
        ] {
            // The scout's defining read, as its variant doc claims:
            // strictly the frailest and strictly the fastest archetype.
            assert!(scout.max_hp() < other.max_hp());
            assert!(scout.speed() > other.speed());
        }
    }

    #[test]
    fn enemy_moving_multiple_cells_in_one_tick_advances_path_index_correctly() {
        let mut state = minimal_state();
        state.enemies.push(EnemyUnit {
            id: 1,
            kind: EnemyKind::PrajuritRival,
            hp: 20,
            position: state.path[0],
            path_index: 0,
            progress: 0.0,
            poison: None,
        });

        // speed 1.2 * dt 2.0 == 2.4: crosses two full cells (path has 3
        // cells, so this lands exactly on the last one without reaching
        // the gate).
        state.advance_tick(2.0);

        assert_eq!(state.enemies.len(), 1);
        assert_eq!(state.enemies[0].path_index, 2);
        assert_eq!(state.enemies[0].position, state.path[2]);
    }

    #[test]
    #[allow(clippy::float_cmp)] // deterministic single-step arithmetic, not accumulated error
    fn wave_countdown_ticks_down_each_tick() {
        let mut state = state_with_one_wave();

        state.advance_tick(TICK_DURATION_SECS);

        assert_eq!(state.wave_timer, 1.5);
        assert_eq!(state.wave_phase, WavePhase::Countdown);
    }

    #[test]
    fn wave_auto_starts_and_spawns_its_first_enemy_once_the_countdown_elapses() {
        let mut state = state_with_one_wave();

        // countdown is 2.0s; 4 ticks of 0.5s exactly exhausts it.
        for _ in 0..4 {
            state.advance_tick(TICK_DURATION_SECS);
        }

        assert_eq!(state.enemies.len(), 1);
        assert_eq!(state.enemies[0].kind, EnemyKind::PrajuritRival);
        assert_eq!(
            state.wave_phase,
            WavePhase::Spawning {
                entry: 0,
                spawned: 1
            }
        );
    }

    #[test]
    fn wave_spawns_are_staggered_by_spawn_interval() {
        let mut state = state_with_one_wave();

        // 4 ticks to clear the countdown and spawn the first enemy, then 2
        // more (spawn_interval == 1.0s) to spawn the second of the same
        // entry (count == 2).
        for _ in 0..6 {
            state.advance_tick(TICK_DURATION_SECS);
        }

        assert_eq!(state.enemies.len(), 2);
        assert!(
            state
                .enemies
                .iter()
                .all(|enemy| enemy.kind == EnemyKind::PrajuritRival)
        );
        assert_eq!(
            state.wave_phase,
            WavePhase::Spawning {
                entry: 1,
                spawned: 0
            }
        );
    }

    #[test]
    #[allow(clippy::float_cmp)] // deterministic single-step arithmetic, not accumulated error
    fn wave_advances_to_the_next_wave_once_all_entries_have_spawned() {
        let mut state = minimal_state();
        state.waves = vec![
            Wave {
                countdown: 0.5,
                entries: vec![WaveEntry {
                    kind: EnemyKind::PrajuritRival,
                    count: 1,
                    spawn_interval: 0.5,
                }],
            },
            Wave {
                countdown: 3.0,
                entries: vec![WaveEntry {
                    kind: EnemyKind::PerampokBayangan,
                    count: 1,
                    spawn_interval: 0.5,
                }],
            },
        ];
        state.wave_timer = 0.5;
        state.wave_phase = WavePhase::Countdown;

        state.advance_tick(0.5);

        assert_eq!(state.enemies.len(), 1);
        assert_eq!(state.wave_index, 1);
        assert_eq!(state.wave_phase, WavePhase::Countdown);
        assert_eq!(state.wave_timer, 3.0);
    }

    #[test]
    fn wave_phase_is_finished_once_the_last_wave_completes() {
        let mut state = minimal_state();
        state.waves = vec![Wave {
            countdown: 0.5,
            entries: vec![WaveEntry {
                kind: EnemyKind::PrajuritRival,
                count: 1,
                spawn_interval: 0.5,
            }],
        }];
        state.wave_timer = 0.5;
        state.wave_phase = WavePhase::Countdown;

        state.advance_tick(0.5);

        assert_eq!(state.enemies.len(), 1);
        assert_eq!(state.wave_index, 1);
        assert_eq!(state.wave_phase, WavePhase::Finished);
    }

    /// The Bevy layer keys one `Entity` per enemy off `EnemyUnit::id` and
    /// holds it in an in-flight `Projectile`, so a reused id would silently
    /// re-point a shot at a different enemy — ids must stay unique even
    /// across deaths.
    #[test]
    fn spawned_enemies_get_unique_ids_that_are_never_reused_after_a_death() {
        let mut state = state_with_one_wave();
        state.wave_timer = 0.0;
        state.wave_phase = WavePhase::Spawning {
            entry: 0,
            spawned: 0,
        };

        state.advance_tick(0.0);
        state.advance_tick(1.0);
        let first_ids: Vec<u32> = state.enemies.iter().map(|enemy| enemy.id).collect();
        assert_eq!(first_ids, vec![0, 1]);

        // Kill everything, then spawn again: the next id continues past the
        // dead ones rather than restarting at the now-free 0.
        for enemy in &mut state.enemies {
            enemy.hp = 0;
        }
        state.advance_tick(1.0);
        assert!(state.enemies.iter().all(|enemy| enemy.id >= 2));
        assert_eq!(state.next_enemy_id, 3);
    }

    #[test]
    #[allow(clippy::float_cmp)] // deterministic single-step arithmetic, not accumulated error
    fn start_next_wave_ends_the_countdown_early_and_awards_the_bonus() {
        let mut state = state_with_one_wave();
        let emas_before = state.emas;

        assert_eq!(state.start_next_wave(), Ok(EARLY_WAVE_BONUS_EMAS));

        assert_eq!(state.emas, emas_before + EARLY_WAVE_BONUS_EMAS);
        assert_eq!(state.wave_timer, 0.0);
        assert_eq!(
            state.wave_phase,
            WavePhase::Spawning {
                entry: 0,
                spawned: 0
            }
        );
    }

    #[test]
    fn start_next_wave_is_rejected_while_a_wave_is_already_spawning_leaving_state_unchanged() {
        let mut state = state_with_one_wave();
        state
            .start_next_wave()
            .expect("first call during Countdown should succeed");

        let before = state.clone();
        assert_eq!(
            state.start_next_wave(),
            Err(WaveActionError::WaveAlreadyInProgress)
        );
        assert_eq!(state, before);
    }

    #[test]
    fn start_next_wave_is_rejected_once_all_waves_are_finished_leaving_state_unchanged() {
        let mut state = minimal_state();
        let before = state.clone();

        assert_eq!(state.start_next_wave(), Err(WaveActionError::NoMoreWaves));
        assert_eq!(state, before);
    }

    #[test]
    fn outcome_is_defeat_once_nyawa_rakyat_reaches_zero_even_mid_wave() {
        let mut state = state_with_one_wave();
        state.nyawa_rakyat = 0;
        assert_eq!(state.outcome(), LevelOutcome::Defeat);
    }

    #[test]
    fn outcome_is_victory_once_all_waves_finish_with_no_enemies_left() {
        let state = minimal_state();
        assert_eq!(state.wave_phase, WavePhase::Finished);
        assert!(state.enemies.is_empty());
        assert_eq!(state.outcome(), LevelOutcome::Victory);
    }

    #[test]
    fn outcome_is_in_progress_when_finished_but_enemies_still_on_the_path() {
        let mut state = minimal_state();
        state.enemies.push(EnemyUnit {
            id: 1,
            kind: EnemyKind::PrajuritRival,
            hp: 20,
            position: state.path[0],
            path_index: 0,
            progress: 0.0,
            poison: None,
        });
        assert_eq!(state.outcome(), LevelOutcome::InProgress);
    }

    #[test]
    fn outcome_is_in_progress_mid_wave_with_nyawa_rakyat_remaining() {
        let state = state_with_one_wave();
        assert_eq!(state.outcome(), LevelOutcome::InProgress);
    }

    #[test]
    fn outcome_prefers_defeat_over_a_simultaneous_victory() {
        let mut state = minimal_state();
        state.nyawa_rakyat = 0;
        assert_eq!(state.wave_phase, WavePhase::Finished);
        assert!(state.enemies.is_empty());
        assert_eq!(state.outcome(), LevelOutcome::Defeat);
    }

    #[test]
    fn komandan_bayangan_is_a_tougher_costlier_leak_than_a_regular_enemy() {
        // Mini-boss (#41) stats must be mechanically distinct from every
        // regular Babak I archetype: much higher HP (harder to kill by the
        // time it reaches the gate) and much higher gate damage (costlier
        // to let through), not just a relabeled regular enemy.
        for regular in [
            EnemyKind::PerampokBayangan,
            EnemyKind::PemanahBayangan,
            EnemyKind::PrajuritRival,
        ] {
            assert!(EnemyKind::KomandanBayangan.max_hp() > regular.max_hp());
            assert!(EnemyKind::KomandanBayangan.gate_damage() > regular.gate_damage());
        }
    }

    #[test]
    fn a_leaked_komandan_bayangan_costs_far_more_nyawa_rakyat_than_a_leaked_regular_enemy() {
        // Distinguishes the mini-boss's *resolution* (its effect on state
        // once it reaches the gate) from a regular enemy's, per #41's
        // acceptance criteria.
        let mut boss_state = minimal_state();
        let boss_last_index = boss_state.path.len() - 1;
        boss_state.enemies.push(EnemyUnit {
            id: 1,
            kind: EnemyKind::KomandanBayangan,
            hp: EnemyKind::KomandanBayangan.max_hp(),
            position: boss_state.path[boss_last_index],
            path_index: boss_last_index,
            progress: 0.0,
            poison: None,
        });
        let boss_nyawa_before = boss_state.nyawa_rakyat;
        boss_state.advance_tick(2.0);

        let mut regular_state = minimal_state();
        let regular_last_index = regular_state.path.len() - 1;
        regular_state.enemies.push(EnemyUnit {
            id: 1,
            kind: EnemyKind::PerampokBayangan,
            hp: EnemyKind::PerampokBayangan.max_hp(),
            position: regular_state.path[regular_last_index],
            path_index: regular_last_index,
            progress: 0.0,
            poison: None,
        });
        let regular_nyawa_before = regular_state.nyawa_rakyat;
        regular_state.advance_tick(2.0);

        assert!(boss_state.enemies.is_empty());
        assert!(regular_state.enemies.is_empty());
        let boss_loss = boss_nyawa_before - boss_state.nyawa_rakyat;
        let regular_loss = regular_nyawa_before - regular_state.nyawa_rakyat;
        assert!(boss_loss > regular_loss);
    }

    #[test]
    fn wira_attacks_enemy_already_in_range_on_first_tick() {
        let mut state = minimal_state();
        state.enemies.push(EnemyUnit {
            id: 1,
            kind: EnemyKind::PrajuritRival,
            hp: EnemyKind::PrajuritRival.max_hp(),
            position: state.wira.position,
            path_index: 0,
            progress: 0.0,
            poison: None,
        });

        state.advance_tick(TICK_DURATION_SECS);

        assert_eq!(
            state.enemies[0].hp,
            EnemyKind::PrajuritRival.max_hp() - i32::try_from(WIRA_ATTACK_DAMAGE).unwrap()
        );
        assert_eq!(state.wira.skill_cooldown, WIRA_ATTACK_COOLDOWN_TICKS);
        assert_eq!(state.wira_attack_targets, vec![1]);
    }

    #[test]
    fn wira_ignores_enemies_outside_range() {
        let mut state = minimal_state();
        let far_position = GridPosition {
            x: state.wira.position.x + i32::try_from(WIRA_ATTACK_RANGE).unwrap() + 1,
            y: state.wira.position.y,
        };
        state.enemies.push(EnemyUnit {
            id: 1,
            kind: EnemyKind::PrajuritRival,
            hp: EnemyKind::PrajuritRival.max_hp(),
            position: far_position,
            path_index: 0,
            progress: 0.0,
            poison: None,
        });

        state.advance_tick(TICK_DURATION_SECS);

        assert_eq!(state.enemies[0].hp, EnemyKind::PrajuritRival.max_hp());
        assert_eq!(state.wira.skill_cooldown, 0);
        assert!(state.wira_attack_targets.is_empty());
    }

    #[test]
    fn wira_hits_enemy_at_exact_range_boundary() {
        let mut state = minimal_state();
        let boundary_position = GridPosition {
            x: state.wira.position.x + i32::try_from(WIRA_ATTACK_RANGE).unwrap(),
            y: state.wira.position.y,
        };
        state.enemies.push(EnemyUnit {
            id: 1,
            kind: EnemyKind::PrajuritRival,
            hp: EnemyKind::PrajuritRival.max_hp(),
            position: boundary_position,
            path_index: 0,
            progress: 0.0,
            poison: None,
        });

        state.advance_tick(TICK_DURATION_SECS);

        assert_eq!(
            state.enemies[0].hp,
            EnemyKind::PrajuritRival.max_hp() - i32::try_from(WIRA_ATTACK_DAMAGE).unwrap()
        );
    }

    #[test]
    fn wira_hits_multiple_enemies_in_range_same_tick() {
        let mut state = minimal_state();
        let near = state.wira.position;
        let far_position = GridPosition {
            x: state.wira.position.x + i32::try_from(WIRA_ATTACK_RANGE).unwrap() + 1,
            y: state.wira.position.y,
        };
        for (id, position) in [(1, near), (2, far_position)] {
            state.enemies.push(EnemyUnit {
                id,
                kind: EnemyKind::PrajuritRival,
                hp: EnemyKind::PrajuritRival.max_hp(),
                position,
                path_index: 0,
                progress: 0.0,
                poison: None,
            });
        }

        state.advance_tick(TICK_DURATION_SECS);

        assert_eq!(
            state.enemies[0].hp,
            EnemyKind::PrajuritRival.max_hp() - i32::try_from(WIRA_ATTACK_DAMAGE).unwrap()
        );
        assert_eq!(state.enemies[1].hp, EnemyKind::PrajuritRival.max_hp());
        assert_eq!(state.wira_attack_targets, vec![1]);
    }

    #[test]
    fn wira_does_not_attack_again_until_cooldown_elapses() {
        let mut state = minimal_state();
        // A stationary "path" (every cell is Wira's position) so `move_enemies`
        // can advance `path_index` across the several ticks this test runs
        // without the enemy's actual position changing or it ever reaching
        // the gate — this test is only about attack/cooldown timing, not
        // pathing.
        state.path = vec![state.wira.position; 20];
        // Deliberately high HP (rather than `EnemyKind::PrajuritRival::max_hp()`,
        // which is 20 — less than two `WIRA_ATTACK_DAMAGE` hits) so the enemy
        // survives both attacks this test exercises; dying and being removed
        // by `resolve_deaths` would make the later `state.enemies[0]` index
        // panic instead of testing cooldown gating.
        state.enemies.push(EnemyUnit {
            id: 1,
            kind: EnemyKind::PrajuritRival,
            hp: 100,
            position: state.wira.position,
            path_index: 0,
            progress: 0.0,
            poison: None,
        });
        state.advance_tick(TICK_DURATION_SECS);
        let hp_after_first_hit = state.enemies[0].hp;

        // `resolve_wira_attack` only decrements the cooldown while it's
        // above zero (never attacking on that same tick), so it takes
        // `WIRA_ATTACK_COOLDOWN_TICKS` silent ticks — not
        // `WIRA_ATTACK_COOLDOWN_TICKS - 1` — before cooldown reaches zero
        // and the *following* tick attacks again.
        for _ in 0..WIRA_ATTACK_COOLDOWN_TICKS {
            state.advance_tick(TICK_DURATION_SECS);
            assert_eq!(state.enemies[0].hp, hp_after_first_hit);
            assert!(state.wira_attack_targets.is_empty());
        }

        state.advance_tick(TICK_DURATION_SECS);
        assert_eq!(
            state.enemies[0].hp,
            hp_after_first_hit - i32::try_from(WIRA_ATTACK_DAMAGE).unwrap()
        );
        assert_eq!(state.wira.skill_cooldown, WIRA_ATTACK_COOLDOWN_TICKS);
    }

    #[test]
    fn wira_stays_ready_without_starting_cooldown_while_no_enemy_is_in_range() {
        let mut state = minimal_state();

        for _ in 0..10 {
            state.advance_tick(TICK_DURATION_SECS);
            assert_eq!(state.wira.skill_cooldown, 0);
            assert!(state.wira_attack_targets.is_empty());
        }
    }

    #[test]
    fn move_wira_repositions_to_an_open_cell() {
        let mut state = minimal_state();
        let target = GridPosition { x: 1, y: 0 };

        assert_eq!(state.move_wira(target), Ok(()));
        assert_eq!(state.wira.position, target);
    }

    #[test]
    fn move_wira_rejects_out_of_bounds_cell_leaving_state_unchanged() {
        let mut state = minimal_state();
        let before = state.clone();

        assert_eq!(
            state.move_wira(GridPosition { x: 5, y: 5 }),
            Err(WiraMoveError::OutOfBounds)
        );
        assert_eq!(state, before);
    }

    #[test]
    fn move_wira_rejects_cell_on_the_path_leaving_state_unchanged() {
        let mut state = minimal_state();
        let before = state.clone();

        assert_eq!(
            state.move_wira(GridPosition { x: 1, y: 1 }),
            Err(WiraMoveError::CellOnPath)
        );
        assert_eq!(state, before);
    }

    #[test]
    fn move_wira_rejects_cell_occupied_by_a_tower_leaving_state_unchanged() {
        let mut state = minimal_state();
        state.emas = 100;
        let target = GridPosition { x: 1, y: 0 };
        state
            .place_tower(target, TowerKind::MenaraTombak)
            .expect("placement on an open cell should succeed");

        let before = state.clone();
        assert_eq!(state.move_wira(target), Err(WiraMoveError::CellOccupied));
        assert_eq!(state, before);
    }

    #[test]
    fn move_wira_onto_a_cell_with_an_enemy_succeeds() {
        let mut state = minimal_state();
        let target = GridPosition { x: 1, y: 0 };
        state.enemies.push(EnemyUnit {
            id: 1,
            kind: EnemyKind::PrajuritRival,
            hp: EnemyKind::PrajuritRival.max_hp(),
            position: target,
            path_index: 0,
            progress: 0.0,
            poison: None,
        });

        assert_eq!(state.move_wira(target), Ok(()));
        assert_eq!(state.wira.position, target);
    }
}
