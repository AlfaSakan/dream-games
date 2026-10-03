use super::{GridPosition, Rank};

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
