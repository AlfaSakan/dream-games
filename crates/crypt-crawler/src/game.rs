//! Pure-Rust game-logic seam: no Bevy dependency.
//!
//! `GameState` / `generate_level` / `step` are the single boundary through
//! which Bevy talks to game rules. No rule may live in a Bevy `System` or
//! `Component` — see issue #8 and #9.
//!
//! Split across `game.rs` (this file, shared core types), `rewards.rs`
//! (rarity/reward/skill-card domain), `dungeon.rs` (level generation), and
//! `combat.rs` (turn resolution).

use crate::rewards::{OwnedSkill, RewardCardOffer, SkillCard};

pub const GRID_WIDTH: i32 = 48;

pub const GRID_HEIGHT: i32 = 28;

pub const PLAYER_STARTING_HP: i32 = 10;

pub const ENEMY_STARTING_HP: i32 = 5;

pub(crate) const HIT_CHANCE: f64 = 0.7;

pub(crate) const MIN_DAMAGE: i32 = 1;

pub(crate) const MAX_DAMAGE: i32 = 4;

/// Default seed values for `GameState::player_min_damage`/`player_max_damage`/
/// `player_hit_chance`. Currently identical to the enemy-facing constants
/// above — this prefactor gives ticket #2 (Reward offer & Stat-Modifier
/// cards) somewhere to apply per-run modifiers without touching `step`.
pub const PLAYER_STARTING_MIN_DAMAGE: i32 = MIN_DAMAGE;

pub const PLAYER_STARTING_MAX_DAMAGE: i32 = MAX_DAMAGE;

pub const PLAYER_STARTING_HIT_CHANCE: f64 = HIT_CHANCE;

/// The depth a fresh run starts at.
pub const STARTING_DEPTH: u32 = 1;

/// Hard cap on simultaneous enemies per level — also sizes main.rs's fixed
/// enemy entity pool.
pub const ENEMY_CAP: usize = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tile {
    Floor,
    Wall,
    Staircase,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Position {
    pub x: i32,
    pub y: i32,
}

/// Whether the current run is still in progress, or has ended and is
/// awaiting a restart. `step` never mutates `status` back to `Playing` —
/// only `generate_level`/`generate_next_level` produce a `Playing` state.
/// Death ends the run outright (a fresh `generate_level` call is required);
/// reaching the staircase enters `ChoosingReward` first — a `PickReward`
/// action there resolves to `Descended`, which then advances to the next
/// depth via `generate_next_level`, carrying the player's HP and combat
/// stats forward.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Playing,
    Died,
    ChoosingReward,
    Descended,
}

/// Flat share of incoming damage a `Warlord` shrugs off. Expressed as a
/// multiplier so it composes with `scale_damage` exactly like the
/// percentage-based reward mechanics (`THORNS_MAGNITUDE` and friends).
pub(crate) const WARLORD_DAMAGE_REDUCTION: f64 = 0.30;

/// How far a `Stalker` can shoot, and how many turns it must wait afterwards.
/// Flat rather than scaled the way the player's own Ranged Attack is: enemies
/// have no rarity concept to scale against.
pub(crate) const STALKER_RANGED_RANGE: i32 = 4;

pub(crate) const STALKER_RANGED_COOLDOWN: u32 = 3;

/// One of the five kinds of enemy. Movement is deliberately identical for all
/// of them (the shared BFS chase in `combat.rs`) — an archetype only changes
/// stats, glyph, the depth it starts appearing at, and, for `Stalker` and
/// `Warlord`, one extra combat behavior. Declared shallow-to-deep by
/// `unlock_depth`, an order `dungeon.rs`'s spawn weighting relies on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnemyArchetype {
    Skulker,
    Crawler,
    Stalker,
    Brute,
    Warlord,
}

impl EnemyArchetype {
    /// Every archetype, shallow-to-deep — the order `dungeon.rs` weights
    /// spawns by and the order the HUD/tests iterate in.
    pub const ALL: [EnemyArchetype; 5] = [
        EnemyArchetype::Skulker,
        EnemyArchetype::Crawler,
        EnemyArchetype::Stalker,
        EnemyArchetype::Brute,
        EnemyArchetype::Warlord,
    ];

    /// Max HP at `STARTING_DEPTH`, before `dungeon.rs` adds its per-depth
    /// scaling. `Crawler` is the pre-archetype baseline (`ENEMY_STARTING_HP`),
    /// with the others spread either side of it.
    pub fn base_max_hp(self) -> i32 {
        match self {
            EnemyArchetype::Skulker => 3,
            EnemyArchetype::Crawler => ENEMY_STARTING_HP,
            EnemyArchetype::Stalker => 7,
            EnemyArchetype::Brute => 9,
            EnemyArchetype::Warlord => 13,
        }
    }

    /// The `(min, max)` damage roll this archetype deals, replacing the single
    /// shared `MIN_DAMAGE`/`MAX_DAMAGE` pair every enemy used to roll. Scaled
    /// off that baseline (`Crawler`) roughly in step with `base_max_hp`:
    /// ~60% for `Skulker`, ~130% `Stalker`, ~160% `Brute`, ~200% `Warlord`,
    /// rounded to whole HP.
    pub fn damage_range(self) -> (i32, i32) {
        match self {
            EnemyArchetype::Skulker => (1, 2),
            EnemyArchetype::Crawler => (MIN_DAMAGE, MAX_DAMAGE),
            EnemyArchetype::Stalker => (1, 5),
            EnemyArchetype::Brute => (2, 6),
            EnemyArchetype::Warlord => (2, 8),
        }
    }

    /// The shallowest `depth` this archetype can be spawned at.
    pub fn unlock_depth(self) -> u32 {
        match self {
            EnemyArchetype::Skulker | EnemyArchetype::Crawler => 1,
            EnemyArchetype::Stalker => 5,
            EnemyArchetype::Brute => 10,
            EnemyArchetype::Warlord => 15,
        }
    }

    /// A stable per-archetype identifier used to look up an archetype by
    /// character in tests; no longer used for rendering (see
    /// `render::enemy_atlas_index`) now that enemies draw from
    /// `dungeon_tiles.png` instead of ASCII glyphs.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn glyph(self) -> &'static str {
        match self {
            EnemyArchetype::Skulker => "s",
            EnemyArchetype::Crawler => "e",
            EnemyArchetype::Stalker => "k",
            EnemyArchetype::Brute => "B",
            EnemyArchetype::Warlord => "W",
        }
    }

    /// Share of every incoming hit this archetype shrugs off, as a multiplier
    /// for `scale_damage`. 0.0 for everything but `Warlord`.
    pub fn damage_reduction(self) -> f64 {
        match self {
            EnemyArchetype::Warlord => WARLORD_DAMAGE_REDUCTION,
            _ => 0.0,
        }
    }

    /// `(range, cooldown)` for the archetype's ranged attack, or `None` if it
    /// only ever fights in melee. Returning the pair (rather than matching on
    /// `Stalker` in `combat.rs`) keeps every archetype stat in this one impl.
    pub fn ranged_attack(self) -> Option<(i32, u32)> {
        match self {
            EnemyArchetype::Stalker => Some((STALKER_RANGED_RANGE, STALKER_RANGED_COOLDOWN)),
            _ => None,
        }
    }
}

/// A single enemy on the current level. Reaching zero `hp` means it is
/// defeated but not yet removed from `GameState.enemies` (it stops acting
/// and blocking movement — see `step`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Enemy {
    pub position: Position,
    pub hp: i32,
    pub max_hp: i32,
    /// Damage dealt to this enemy by the turn that produced this state, or 0
    /// when nothing landed. See `GameState::player_damage_taken`.
    pub damage_taken: i32,
    pub archetype: EnemyArchetype,
    /// Turns until this enemy's ranged attack is usable again; 0 means ready.
    /// Per-enemy rather than a `GameState`-level `Vec<(key, turns)>` like
    /// `active_skill_cooldowns`, because the "key" here is the enemy itself —
    /// keeping it inline rules out the index drifting out of sync with
    /// `GameState.enemies`. Always 0, and never read, for an archetype whose
    /// `EnemyArchetype::ranged_attack` is `None`.
    pub ranged_cooldown: u32,
}

#[derive(Debug, Clone)]
pub struct GameState {
    pub width: i32,
    pub height: i32,
    pub tiles: Vec<Tile>,
    pub player: Position,
    pub player_hp: i32,
    /// The player's max HP, raised (and topped up into `player_hp` by the
    /// same amount) by picking a `+Max HP` reward. Seeded from
    /// `PLAYER_STARTING_HP` and carried forward across depths exactly like
    /// `player_hp` itself.
    pub player_max_hp: i32,
    /// The player's own damage range and hit chance, distinct from the
    /// enemy-facing `MIN_DAMAGE`/`MAX_DAMAGE`/`HIT_CHANCE` constants. Seeded
    /// from `PLAYER_STARTING_*` in `generate_level` and carried forward
    /// across depths via `generate_next_level`. Raised by `+Damage`/`+Hit
    /// Chance` reward picks, stacking additively across repeated picks.
    pub player_min_damage: i32,
    pub player_max_damage: i32,
    pub player_hit_chance: f64,
    pub enemies: Vec<Enemy>,
    /// Damage dealt to the player by the turn that produced this state, or 0
    /// when nothing landed. Rendering-only signal: the Bevy layer reads it to
    /// trigger hit feedback, and it is reset at the start of every turn.
    pub player_damage_taken: i32,
    pub staircase: Position,
    pub status: Status,
    /// The 3 reward cards offered on reaching the staircase this depth. Set
    /// by `step` when `status` becomes `ChoosingReward`; consumed (set back
    /// to `None`) by the `PickReward` action that resolves it to `Descended`.
    /// Always `None` outside `ChoosingReward` — in particular, a fresh
    /// `generate_level`/`generate_next_level` never carries an old offer
    /// forward.
    pub reward_offer: Option<[RewardCardOffer; 3]>,
    /// 1-indexed dungeon depth. Increments each time the player descends via
    /// the staircase (`generate_next_level`), resets to `STARTING_DEPTH` on
    /// death/new run (`generate_level`).
    pub depth: u32,
    /// Skill Cards owned this run, with each one's rolled rarity. Carried
    /// forward across depths via `generate_next_level` exactly like
    /// `player_hp`; wiped on death/new run (`generate_level`). Once a skill
    /// is owned, `generate_reward_offer` never offers it again this run.
    pub owned_skills: Vec<OwnedSkill>,
    /// Remaining cooldown (in turns) for each owned active skill, keyed by
    /// skill. 0 means ready to use. An entry exists iff the matching
    /// `SkillCard` is both owned and `SkillCard::is_active`; `generate_dungeon`
    /// derives this from `owned_skills` on every fresh/next level, so
    /// cooldowns always reset to ready on death and on depth descent, unlike
    /// `owned_skills` itself which is only wiped on death.
    pub active_skill_cooldowns: Vec<(SkillCard, u32)>,
    /// Rendering-only signal: the tile a Ranged Attack's beam traveled to
    /// this turn (the enemy it hit, or the furthest tile reached on a miss),
    /// or `None` if Ranged Attack wasn't used this turn. Reset every turn by
    /// `reset_flash_fields`, exactly like `player_damage_taken`.
    pub ranged_attack_target: Option<Position>,
    /// Rendering-only signal: `(pre-dash, post-dash)` player position for a
    /// Dash used this turn, or `None` if Dash wasn't used this turn. Reset
    /// every turn by `reset_flash_fields`.
    pub dash_trail: Option<(Position, Position)>,
    /// Rendering-only signal: HP healed by Lifesteal this turn, or 0 if
    /// Lifesteal didn't trigger. Reset every turn by `reset_flash_fields`.
    pub player_healed: i32,
    /// Rendering-only signal: `(enemy index, amount reflected)` for every
    /// enemy Thorns reflected damage onto this turn. Reset every turn by
    /// `reset_flash_fields`.
    pub thorns_triggered: Vec<(usize, i32)>,
}

impl GameState {
    pub(crate) fn tile_at(&self, pos: Position) -> Option<Tile> {
        if pos.x < 0 || pos.y < 0 || pos.x >= self.width || pos.y >= self.height {
            return None;
        }
        #[allow(clippy::cast_sign_loss)] // x/y are bounds-checked non-negative just above
        let idx = (pos.y * self.width + pos.x) as usize;
        self.tiles.get(idx).copied()
    }

    pub(crate) fn is_walkable(&self, pos: Position) -> bool {
        matches!(self.tile_at(pos), Some(Tile::Floor | Tile::Staircase))
    }
}

/// Resets the per-turn hit-feedback fields (`player_damage_taken` and every
/// `Enemy::damage_taken`) to 0 — rendering-only signals that must never leak
/// past the turn that produced them, regardless of which action resolved it.
pub(crate) fn reset_flash_fields(state: &mut GameState) {
    state.player_damage_taken = 0;
    for enemy in &mut state.enemies {
        enemy.damage_taken = 0;
    }
    state.ranged_attack_target = None;
    state.dash_trail = None;
    state.player_healed = 0;
    state.thorns_triggered = Vec::new();
}
