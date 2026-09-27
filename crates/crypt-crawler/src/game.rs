//! Pure-Rust game-logic seam: no Bevy dependency.
//!
//! `GameState` / `generate_level` / `step` are the single boundary through
//! which Bevy talks to game rules. No rule may live in a Bevy `System` or
//! `Component` — see issue #8 and #9.

use rand::Rng;
use rand::SeedableRng;
use rand::distributions::{Distribution, WeightedIndex};
use rand::rngs::StdRng;

pub const GRID_WIDTH: i32 = 48;
pub const GRID_HEIGHT: i32 = 28;

const MIN_ROOMS: usize = 5;
const MAX_ROOMS: usize = 9;
const MIN_ROOM_SIZE: i32 = 4;
const MAX_ROOM_SIZE: i32 = 8;

pub const PLAYER_STARTING_HP: i32 = 10;
pub const ENEMY_STARTING_HP: i32 = 5;
const HIT_CHANCE: f64 = 0.7;
const MIN_DAMAGE: i32 = 1;
const MAX_DAMAGE: i32 = 4;

/// Default seed values for `GameState::player_min_damage`/`player_max_damage`/
/// `player_hit_chance`. Currently identical to the enemy-facing constants
/// above — this prefactor gives ticket #2 (Reward offer & Stat-Modifier
/// cards) somewhere to apply per-run modifiers without touching `step`.
pub const PLAYER_STARTING_MIN_DAMAGE: i32 = MIN_DAMAGE;
pub const PLAYER_STARTING_MAX_DAMAGE: i32 = MAX_DAMAGE;
pub const PLAYER_STARTING_HIT_CHANCE: f64 = HIT_CHANCE;

/// Rarity weights at `STARTING_DEPTH` and at/beyond `REWARD_RARITY_MAX_DEPTH`,
/// indexed by `RarityTier::index` (Common, Rare, Super Rare, Legendary). Each
/// slot's weights linearly interpolate between these across depth — see
/// `rarity_weights_for_depth`.
const REWARD_RARITY_START_WEIGHTS: [f64; 4] = [0.60, 0.30, 0.08, 0.02];
const REWARD_RARITY_END_WEIGHTS: [f64; 4] = [0.20, 0.35, 0.30, 0.15];
/// Depth at which the linear interpolation finishes and weights hold flat.
const REWARD_RARITY_MAX_DEPTH: u32 = 15;

/// Per-rarity effect magnitude tables, indexed by `RarityTier::index`.
const MAX_HP_MAGNITUDE: [i32; 4] = [2, 4, 7, 12];
const DAMAGE_MAGNITUDE: [i32; 4] = [1, 2, 3, 5];
const HIT_CHANCE_MAGNITUDE: [f64; 4] = [0.05, 0.10, 0.15, 0.25];
/// Percentage of damage taken reflected onto the attacking enemy, per rarity
/// — see `SkillCard::Thorns`.
const THORNS_MAGNITUDE: [f64; 4] = [0.15, 0.25, 0.40, 0.60];
/// Percentage of damage dealt returned to the player as healing, per rarity
/// — see `SkillCard::Lifesteal`.
const LIFESTEAL_MAGNITUDE: [f64; 4] = [0.10, 0.20, 0.30, 0.45];
/// Turns before Ranged Attack/Dash can be reused after use, per rarity —
/// decreasing with rarity (higher rarity = shorter cooldown).
const RANGED_ATTACK_COOLDOWN: [u32; 4] = [5, 4, 3, 2];
const DASH_COOLDOWN: [u32; 4] = [5, 4, 3, 2];
/// Tiles scanned in the chosen direction for the first living enemy, per
/// rarity — see `SkillCard::RangedAttack`.
const RANGED_ATTACK_RANGE: [i32; 4] = [3, 4, 5, 6];
/// Tiles moved in the chosen direction, stopping at the first wall, per
/// rarity — see `SkillCard::Dash`.
const DASH_DISTANCE: [i32; 4] = [2, 2, 3, 3];

/// The depth a fresh run starts at.
pub const STARTING_DEPTH: u32 = 1;
/// Hard cap on simultaneous enemies per level — also sizes main.rs's fixed
/// enemy entity pool.
pub const ENEMY_CAP: usize = 5;
/// Enemy max HP gained per depth level beyond `STARTING_DEPTH`.
const ENEMY_HP_PER_DEPTH: i32 = 2;

/// Number of enemies to place at a given depth, capped at `ENEMY_CAP`.
/// Reproduces today's single-enemy behavior at `STARTING_DEPTH`.
fn enemy_count_for_depth(depth: u32) -> usize {
    (1 + (depth.saturating_sub(1) / 2) as usize).min(ENEMY_CAP)
}

/// Max HP for enemies placed at a given depth. Reproduces
/// `ENEMY_STARTING_HP` at `STARTING_DEPTH`.
#[allow(clippy::cast_possible_wrap)] // depth is a small counter, far below i32::MAX
fn enemy_max_hp_for_depth(depth: u32) -> i32 {
    ENEMY_STARTING_HP + (depth.saturating_sub(1) as i32) * ENEMY_HP_PER_DEPTH
}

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayerAction {
    Move(Direction),
    /// Picks the offered `GameState::reward_offer` slot at this index (0/1/2,
    /// matching the 1/2/3 keys). Only meaningful while `status` is
    /// `Status::ChoosingReward` — a no-op otherwise, and a no-op for an
    /// out-of-range index.
    PickReward(usize),
    /// Uses an owned active skill (`SkillCard::RangedAttack`/`Dash`) in
    /// `Direction`, consuming a turn exactly like `Move` does. A no-op if
    /// `skill` isn't owned, or if its cooldown hasn't reached zero yet — no
    /// turn is consumed, no cooldown ticks, and enemies don't act. "Arming"
    /// which skill a subsequent direction key triggers is Bevy-side input
    /// state, not represented here — see `main.rs`'s `ArmedSkill` resource.
    UseSkill(SkillCard, Direction),
}

/// One of four rarities a `RewardCardOffer` slot independently rolls at offer
/// time — see `rarity_weights_for_depth`. Scales that slot's effect
/// magnitude; never a fixed property of a card template.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RarityTier {
    Common,
    Rare,
    SuperRare,
    Legendary,
}

impl RarityTier {
    const ALL: [RarityTier; 4] = [
        RarityTier::Common,
        RarityTier::Rare,
        RarityTier::SuperRare,
        RarityTier::Legendary,
    ];

    fn index(self) -> usize {
        match self {
            RarityTier::Common => 0,
            RarityTier::Rare => 1,
            RarityTier::SuperRare => 2,
            RarityTier::Legendary => 3,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            RarityTier::Common => "Common",
            RarityTier::Rare => "Rare",
            RarityTier::SuperRare => "Super Rare",
            RarityTier::Legendary => "Legendary",
        }
    }
}

/// The 3 Stat-Modifier Card templates offered on reaching the staircase.
/// Always eligible and stack additively across repeated picks — unlike
/// `SkillCard`, which is a one-time, non-stacking pick per run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatModifierCard {
    MaxHp,
    Damage,
    HitChance,
}

impl StatModifierCard {
    const ALL: [StatModifierCard; 3] = [
        StatModifierCard::MaxHp,
        StatModifierCard::Damage,
        StatModifierCard::HitChance,
    ];
}

/// The passive Skill Card templates. Unlike Stat-Modifier cards, each is a
/// one-time, non-stacking pick — once owned (see `GameState::owned_skills`)
/// it's excluded from all future offers for the rest of the run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkillCard {
    /// Reflects a rarity-scaled percentage of damage the player takes back
    /// onto the attacking enemy — see `THORNS_MAGNITUDE`.
    Thorns,
    /// Heals the player a rarity-scaled percentage of damage they deal,
    /// capped at max HP — see `LIFESTEAL_MAGNITUDE`.
    Lifesteal,
    /// Active. Scans the chosen direction up to a rarity-scaled range for
    /// the first living enemy and resolves an attack against it using the
    /// player's own damage/hit-chance stats — see `RANGED_ATTACK_RANGE`.
    /// No effect if no enemy is found in range.
    RangedAttack,
    /// Active. Moves the player up to a rarity-scaled distance in the
    /// chosen direction, stopping at the first wall; passes through the
    /// first living enemy on the path without dealing or taking damage —
    /// see `DASH_DISTANCE`.
    Dash,
}

impl SkillCard {
    const ALL: [SkillCard; 4] = [
        SkillCard::Thorns,
        SkillCard::Lifesteal,
        SkillCard::RangedAttack,
        SkillCard::Dash,
    ];

    /// Whether this is an active (player-triggered, keyed, cooldown-gated)
    /// skill rather than a passive (always-on) one. Active skills get a
    /// `GameState::active_skill_cooldowns` entry once owned.
    fn is_active(self) -> bool {
        matches!(self, SkillCard::RangedAttack | SkillCard::Dash)
    }
}

/// A reward-offer template: either a stacking Stat-Modifier card or a
/// one-time, non-stacking Skill Card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RewardCardTemplate {
    StatModifier(StatModifierCard),
    Skill(SkillCard),
}

/// A Skill Card the player owns this run, with the magnitude it rolled when
/// picked (its rarity at pick time — magnitude tables are re-read from this
/// rather than storing the resolved percentage directly).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OwnedSkill {
    pub skill: SkillCard,
    pub rarity: RarityTier,
}

/// A single offered reward-card slot: a template paired with its
/// independently-rolled rarity for this offer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RewardCardOffer {
    pub card: RewardCardTemplate,
    pub rarity: RarityTier,
}

impl RewardCardOffer {
    /// Human-readable magnitude this offer would apply if picked, e.g.
    /// `"+12 Max HP"`, `"+25% Hit Chance"`, or `"Thorns (25%)"`.
    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)] // percentage values are small, exact multiples of 5
    pub fn magnitude_label(self) -> String {
        let idx = self.rarity.index();
        match self.card {
            RewardCardTemplate::StatModifier(StatModifierCard::MaxHp) => {
                format!("+{} Max HP", MAX_HP_MAGNITUDE[idx])
            }
            RewardCardTemplate::StatModifier(StatModifierCard::Damage) => {
                format!("+{} Damage", DAMAGE_MAGNITUDE[idx])
            }
            RewardCardTemplate::StatModifier(StatModifierCard::HitChance) => {
                format!("+{}% Hit Chance", (HIT_CHANCE_MAGNITUDE[idx] * 100.0).round() as i32)
            }
            RewardCardTemplate::Skill(SkillCard::Thorns) => {
                format!("Thorns ({}%)", (THORNS_MAGNITUDE[idx] * 100.0).round() as i32)
            }
            RewardCardTemplate::Skill(SkillCard::Lifesteal) => {
                format!("Lifesteal ({}%)", (LIFESTEAL_MAGNITUDE[idx] * 100.0).round() as i32)
            }
            RewardCardTemplate::Skill(SkillCard::RangedAttack) => {
                format!(
                    "Ranged Attack (range {}, cd {})",
                    RANGED_ATTACK_RANGE[idx], RANGED_ATTACK_COOLDOWN[idx]
                )
            }
            RewardCardTemplate::Skill(SkillCard::Dash) => {
                format!("Dash (dist {}, cd {})", DASH_DISTANCE[idx], DASH_COOLDOWN[idx])
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Up,
    Down,
    Left,
    Right,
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

impl Direction {
    fn delta(self) -> (i32, i32) {
        match self {
            Direction::Up => (0, 1),
            Direction::Down => (0, -1),
            Direction::Left => (-1, 0),
            Direction::Right => (1, 0),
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
}

impl GameState {
    fn tile_at(&self, pos: Position) -> Option<Tile> {
        if pos.x < 0 || pos.y < 0 || pos.x >= self.width || pos.y >= self.height {
            return None;
        }
        #[allow(clippy::cast_sign_loss)] // x/y are bounds-checked non-negative just above
        let idx = (pos.y * self.width + pos.x) as usize;
        self.tiles.get(idx).copied()
    }

    fn is_walkable(&self, pos: Position) -> bool {
        matches!(self.tile_at(pos), Some(Tile::Floor | Tile::Staircase))
    }
}

/// A rectangular room, in grid coordinates. Only used while generating a
/// level — the produced `GameState` just has floor/wall/staircase tiles.
#[derive(Debug, Clone, Copy)]
struct Room {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
}

impl Room {
    fn center(self) -> Position {
        Position {
            x: self.x + self.width / 2,
            y: self.y + self.height / 2,
        }
    }
}

#[allow(clippy::cast_sign_loss)] // x/y are non-negative grid coordinates by construction
fn set_floor(tiles: &mut [Tile], grid_width: i32, x: i32, y: i32) {
    let idx = (y * grid_width + x) as usize;
    tiles[idx] = Tile::Floor;
}

fn carve_room(tiles: &mut [Tile], grid_width: i32, room: Room) {
    for y in room.y..room.y + room.height {
        for x in room.x..room.x + room.width {
            set_floor(tiles, grid_width, x, y);
        }
    }
}

fn carve_horizontal(tiles: &mut [Tile], grid_width: i32, x1: i32, x2: i32, y: i32) {
    for x in x1.min(x2)..=x1.max(x2) {
        set_floor(tiles, grid_width, x, y);
    }
}

fn carve_vertical(tiles: &mut [Tile], grid_width: i32, y1: i32, y2: i32, x: i32) {
    for y in y1.min(y2)..=y1.max(y2) {
        set_floor(tiles, grid_width, x, y);
    }
}

/// Carves an L-shaped corridor between two room centers, so every room is
/// reachable from the room placed immediately before it.
fn carve_corridor(
    tiles: &mut [Tile],
    grid_width: i32,
    from: Position,
    to: Position,
    horizontal_first: bool,
) {
    if horizontal_first {
        carve_horizontal(tiles, grid_width, from.x, to.x, from.y);
        carve_vertical(tiles, grid_width, from.y, to.y, to.x);
    } else {
        carve_vertical(tiles, grid_width, from.y, to.y, from.x);
        carve_horizontal(tiles, grid_width, from.x, to.x, to.y);
    }
}

/// Generates a rooms-and-corridors dungeon layout, deterministic for a given
/// `seed`: random room placement, connected in placement order by L-shaped
/// corridors. Chaining every room to the next this way guarantees a single
/// connected component containing the entrance (first room's center) and the
/// staircase (last room's center) — see `generated_level_connects_entrance_to_staircase_across_seeds`.
pub fn generate_level(seed: u64) -> GameState {
    generate_dungeon(
        seed,
        STARTING_DEPTH,
        PLAYER_STARTING_HP,
        PLAYER_STARTING_HP,
        PLAYER_STARTING_MIN_DAMAGE,
        PLAYER_STARTING_MAX_DAMAGE,
        PLAYER_STARTING_HIT_CHANCE,
        Vec::new(),
    )
}

/// Builds the next dungeon level after the player descends: a fresh layout
/// for `seed`, `depth` scaling enemy count/HP, and the player's HP, max HP,
/// and combat stats carried forward unchanged rather than reset — descending
/// must not heal, harm, or reset the player relative to how they left the
/// previous level.
#[allow(clippy::too_many_arguments)] // each carries a distinct piece of player state forward, mirroring player_hp
pub fn generate_next_level(
    seed: u64,
    depth: u32,
    player_hp: i32,
    player_max_hp: i32,
    player_min_damage: i32,
    player_max_damage: i32,
    player_hit_chance: f64,
    owned_skills: Vec<OwnedSkill>,
) -> GameState {
    generate_dungeon(
        seed,
        depth,
        player_hp,
        player_max_hp,
        player_min_damage,
        player_max_damage,
        player_hit_chance,
        owned_skills,
    )
}

#[allow(clippy::too_many_arguments)] // each carries a distinct piece of player state forward, mirroring player_hp
fn generate_dungeon(
    seed: u64,
    depth: u32,
    player_hp: i32,
    player_max_hp: i32,
    player_min_damage: i32,
    player_max_damage: i32,
    player_hit_chance: f64,
    owned_skills: Vec<OwnedSkill>,
) -> GameState {
    let width = GRID_WIDTH;
    let height = GRID_HEIGHT;
    let mut rng = StdRng::seed_from_u64(seed);
    #[allow(clippy::cast_sign_loss)] // width/height are positive constants
    let mut tiles = vec![Tile::Wall; (width * height) as usize];

    let room_count = rng.gen_range(MIN_ROOMS..=MAX_ROOMS);
    let mut rooms: Vec<Room> = Vec::with_capacity(room_count);
    for _ in 0..room_count {
        let room_width = rng.gen_range(MIN_ROOM_SIZE..=MAX_ROOM_SIZE);
        let room_height = rng.gen_range(MIN_ROOM_SIZE..=MAX_ROOM_SIZE);
        // Keep a 1-tile wall border around the whole grid.
        let x = rng.gen_range(1..width - room_width - 1);
        let y = rng.gen_range(1..height - room_height - 1);
        let room = Room {
            x,
            y,
            width: room_width,
            height: room_height,
        };
        carve_room(&mut tiles, width, room);
        rooms.push(room);
    }

    for pair in rooms.windows(2) {
        let horizontal_first = rng.gen_bool(0.5);
        carve_corridor(
            &mut tiles,
            width,
            pair[0].center(),
            pair[1].center(),
            horizontal_first,
        );
    }

    let entrance = rooms[0].center();
    let staircase = rooms[rooms.len() - 1].center();
    #[allow(clippy::cast_sign_loss)] // staircase coordinates are non-negative grid coordinates
    let staircase_idx = (staircase.y * width + staircase.x) as usize;
    tiles[staircase_idx] = Tile::Staircase;

    // Room placement doesn't check for overlap, so two rooms' centers can
    // coincide by chance — collect room centers distinct from the entrance,
    // the staircase, and each other, falling back to a grid scan for the
    // pathological case where too few room centers are usable.
    let enemy_count = enemy_count_for_depth(depth);
    let enemy_max_hp = enemy_max_hp_for_depth(depth);
    let mut enemy_positions: Vec<Position> = Vec::with_capacity(enemy_count);
    for room in &rooms {
        if enemy_positions.len() >= enemy_count {
            break;
        }
        let center = room.center();
        if center != entrance && center != staircase && !enemy_positions.contains(&center) {
            enemy_positions.push(center);
        }
    }
    while enemy_positions.len() < enemy_count {
        let excluded: Vec<Position> = std::iter::once(entrance)
            .chain(std::iter::once(staircase))
            .chain(enemy_positions.iter().copied())
            .collect();
        enemy_positions.push(find_floor_tile_other_than(&tiles, width, height, &excluded));
    }
    let enemies = enemy_positions
        .into_iter()
        .map(|position| Enemy {
            position,
            hp: enemy_max_hp,
            max_hp: enemy_max_hp,
            damage_taken: 0,
        })
        .collect();

    let active_skill_cooldowns = owned_skills
        .iter()
        .filter(|owned| owned.skill.is_active())
        .map(|owned| (owned.skill, 0u32))
        .collect();

    GameState {
        width,
        height,
        tiles,
        player: entrance,
        player_hp,
        player_max_hp,
        player_min_damage,
        player_max_damage,
        player_hit_chance,
        enemies,
        player_damage_taken: 0,
        staircase,
        status: Status::Playing,
        reward_offer: None,
        depth,
        owned_skills,
        active_skill_cooldowns,
    }
}

/// Scans the grid for any floor tile not in `excluded`. Used as a fallback
/// for enemy placement when too few room centers are usable.
fn find_floor_tile_other_than(
    tiles: &[Tile],
    width: i32,
    height: i32,
    excluded: &[Position],
) -> Position {
    for y in 0..height {
        for x in 0..width {
            let pos = Position { x, y };
            if excluded.contains(&pos) {
                continue;
            }
            #[allow(clippy::cast_sign_loss)]
            // x/y are non-negative grid coordinates by construction
            let idx = (y * width + x) as usize;
            if tiles[idx] == Tile::Floor {
                return pos;
            }
        }
    }
    panic!("generate_dungeon: no floor tile available for enemy placement");
}

/// Rarity weights (Common/Rare/Super Rare/Legendary, summing to 1.0) for
/// offers generated at `depth`. Linearly interpolates from
/// `REWARD_RARITY_START_WEIGHTS` at depth 1 to `REWARD_RARITY_END_WEIGHTS` at
/// `REWARD_RARITY_MAX_DEPTH`, then holds flat beyond it.
#[allow(clippy::cast_precision_loss)] // depth is a small counter, far below f64's mantissa
fn rarity_weights_for_depth(depth: u32) -> [f64; 4] {
    let steps = f64::from(REWARD_RARITY_MAX_DEPTH - 1);
    let progress = f64::from(depth.saturating_sub(1).min(REWARD_RARITY_MAX_DEPTH - 1)) / steps;
    let mut weights = [0.0; 4];
    for i in 0..4 {
        weights[i] = REWARD_RARITY_START_WEIGHTS[i]
            + (REWARD_RARITY_END_WEIGHTS[i] - REWARD_RARITY_START_WEIGHTS[i]) * progress;
    }
    weights
}

/// Rolls one `RarityTier` from `weights` (all non-negative, summing to a
/// positive total).
fn roll_rarity(weights: [f64; 4], rng: &mut impl Rng) -> RarityTier {
    let distribution = WeightedIndex::new(weights)
        .expect("rarity weights must be non-negative and sum to a positive total");
    RarityTier::ALL[distribution.sample(rng)]
}

/// Draws a fresh 3-card reward offer for reaching the staircase at `depth`:
/// 3 distinct templates drawn from the 3 (always-eligible) Stat-Modifier
/// templates plus any Skill Card not already in `owned_skills`, each
/// independently rolling a `RarityTier` from `depth`-scaled weights.
pub fn generate_reward_offer(
    depth: u32,
    owned_skills: &[OwnedSkill],
    rng: &mut impl Rng,
) -> [RewardCardOffer; 3] {
    let weights = rarity_weights_for_depth(depth);
    let mut pool: Vec<RewardCardTemplate> = StatModifierCard::ALL
        .into_iter()
        .map(RewardCardTemplate::StatModifier)
        .chain(
            SkillCard::ALL
                .into_iter()
                .filter(|skill| !owned_skills.iter().any(|owned| owned.skill == *skill))
                .map(RewardCardTemplate::Skill),
        )
        .collect();
    for i in (1..pool.len()).rev() {
        let j = rng.gen_range(0..=i);
        pool.swap(i, j);
    }
    [
        RewardCardOffer {
            card: pool[0],
            rarity: roll_rarity(weights, rng),
        },
        RewardCardOffer {
            card: pool[1],
            rarity: roll_rarity(weights, rng),
        },
        RewardCardOffer {
            card: pool[2],
            rarity: roll_rarity(weights, rng),
        },
    ]
}

/// Resets the per-turn hit-feedback fields (`player_damage_taken` and every
/// `Enemy::damage_taken`) to 0 — rendering-only signals that must never leak
/// past the turn that produced them, regardless of which action resolved it.
fn reset_flash_fields(state: &mut GameState) {
    state.player_damage_taken = 0;
    for enemy in &mut state.enemies {
        enemy.damage_taken = 0;
    }
}

/// Applies the effect of picking reward slot `slot` (0/1/2) and resolves the
/// offer: clears `reward_offer` and transitions to `Status::Descended`. A
/// no-op (state returned unchanged aside from per-turn flash-field resets)
/// if there is no offer to pick from or `slot` is out of range.
fn apply_reward_pick(state: &GameState, slot: usize) -> GameState {
    let mut next = state.clone();
    reset_flash_fields(&mut next);

    let Some(offer) = next.reward_offer else {
        return next;
    };
    let Some(picked) = offer.get(slot).copied() else {
        return next;
    };

    let idx = picked.rarity.index();
    match picked.card {
        RewardCardTemplate::StatModifier(StatModifierCard::MaxHp) => {
            let amount = MAX_HP_MAGNITUDE[idx];
            next.player_max_hp += amount;
            next.player_hp += amount;
        }
        RewardCardTemplate::StatModifier(StatModifierCard::Damage) => {
            let amount = DAMAGE_MAGNITUDE[idx];
            next.player_min_damage += amount;
            next.player_max_damage += amount;
        }
        RewardCardTemplate::StatModifier(StatModifierCard::HitChance) => {
            // Clamped to 1.0 — `resolve_attack` feeds this straight into
            // `Rng::gen_bool`, which panics for any probability above 1.0,
            // and stacking picks would otherwise exceed it past a few picks.
            next.player_hit_chance = (next.player_hit_chance + HIT_CHANCE_MAGNITUDE[idx]).min(1.0);
        }
        RewardCardTemplate::Skill(skill) => {
            next.owned_skills.push(OwnedSkill { skill, rarity: picked.rarity });
            if skill.is_active() {
                next.active_skill_cooldowns.push((skill, 0));
            }
        }
    }

    next.reward_offer = None;
    next.status = Status::Descended;
    next
}

/// Rolls a hit-chance check, then a damage-range roll on hit, applying
/// damage to `target_hp`. Applies no damage on a miss. Returns the damage
/// dealt — 0 on a miss.
fn resolve_attack(
    target_hp: &mut i32,
    min_damage: i32,
    max_damage: i32,
    hit_chance: f64,
    rng: &mut impl Rng,
) -> i32 {
    if rng.gen_bool(hit_chance) {
        let damage = rng.gen_range(min_damage..=max_damage);
        *target_hp -= damage;
        damage
    } else {
        0
    }
}

/// Resolves the player's attack against `enemy` using the player's own
/// damage/hit-chance stats, then applies Lifesteal (if owned) to `player_hp`,
/// capped at `state.player_max_hp`. Shared by the melee bump-attack in
/// `resolve_turn` and `apply_ranged_attack`, so both attack paths stay in
/// sync with any future change to on-hit effects.
fn apply_player_attack_on_enemy(
    state: &GameState,
    enemy: &mut Enemy,
    player_hp: &mut i32,
    rng: &mut impl Rng,
) {
    enemy.damage_taken = resolve_attack(
        &mut enemy.hp,
        state.player_min_damage,
        state.player_max_damage,
        state.player_hit_chance,
        rng,
    );
    if let Some(rarity) = owned_skill_rarity(&state.owned_skills, SkillCard::Lifesteal) {
        let healed = scale_damage(enemy.damage_taken, LIFESTEAL_MAGNITUDE[rarity.index()]);
        *player_hp = (*player_hp + healed).min(state.player_max_hp);
    }
}

/// Rarity of `skill` in `owned_skills`, or `None` if not owned.
fn owned_skill_rarity(owned_skills: &[OwnedSkill], skill: SkillCard) -> Option<RarityTier> {
    owned_skills
        .iter()
        .find(|owned| owned.skill == skill)
        .map(|owned| owned.rarity)
}

/// Rounds `damage * percentage` to the nearest whole HP amount.
#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)] // damage is a small counter, far below f64's mantissa
fn scale_damage(damage: i32, percentage: f64) -> i32 {
    (f64::from(damage) * percentage).round() as i32
}

/// Moves one tile from `from` toward `to`, along whichever axis has the
/// greater remaining distance (ties broken toward the x axis). Never moves
/// diagonally, matching the player's own orthogonal movement.
fn step_toward(from: Position, to: Position) -> Position {
    let dx = to.x - from.x;
    let dy = to.y - from.y;
    if dx.abs() >= dy.abs() && dx != 0 {
        Position {
            x: from.x + dx.signum(),
            y: from.y,
        }
    } else if dy != 0 {
        Position {
            x: from.x,
            y: from.y + dy.signum(),
        }
    } else {
        from
    }
}

/// Dispatches one player action against the current `status`: a `Move`
/// while `Playing` resolves a full turn (see `resolve_turn`); a `PickReward`
/// while `ChoosingReward` resolves the offer (see `apply_reward_pick`); a
/// `UseSkill` while `Playing` resolves a skill-use turn (see
/// `resolve_skill_turn`). Any other combination — including every action
/// once the run has ended (`Died`) — is a no-op, returned unchanged aside
/// from resetting the per-turn flash fields (`player_damage_taken`,
/// `Enemy::damage_taken`).
pub fn step(state: &GameState, action: PlayerAction, rng: &mut impl Rng) -> GameState {
    match (state.status, action) {
        (Status::ChoosingReward, PlayerAction::PickReward(slot)) => apply_reward_pick(state, slot),
        (Status::Playing, PlayerAction::Move(direction)) => resolve_turn(state, direction, rng),
        (Status::Playing, PlayerAction::UseSkill(skill, direction)) => {
            resolve_skill_turn(state, skill, direction, rng)
        }
        _ => {
            let mut unchanged = state.clone();
            reset_flash_fields(&mut unchanged);
            unchanged
        }
    }
}

/// Decrements every owned active skill's remaining cooldown by 1, floored at
/// 0. Called exactly once per resolved turn — from both `resolve_turn` and
/// `resolve_skill_turn` — so cooldowns tick down regardless of which action
/// the player took.
fn tick_active_skill_cooldowns(state: &mut GameState) {
    for (_, remaining) in &mut state.active_skill_cooldowns {
        *remaining = remaining.saturating_sub(1);
    }
}

/// Resolves one full turn: the player attempts to move one tile — moving
/// into the (living) enemy's tile bump-attacks it instead of moving — then,
/// if still alive, the enemy takes its turn: it moves one tile toward the
/// player, or bump-attacks the player if that step would land on them.
/// Movement into a wall or out of bounds leaves the mover in place.
///
/// Once the player's HP reaches zero or below, `status` becomes `Died`; if
/// the player reaches the staircase, `status` becomes `ChoosingReward` and a
/// fresh `reward_offer` is rolled for the current `depth`. A same-turn kill
/// takes precedence over reaching the staircase — permadeath is terminal
/// even if the player reached the stairs before the enemy's counterattack
/// landed.
fn resolve_turn(state: &GameState, direction: Direction, rng: &mut impl Rng) -> GameState {
    let mut next = state.clone();
    reset_flash_fields(&mut next);
    tick_active_skill_cooldowns(&mut next);

    let (dx, dy) = direction.delta();
    let candidate = Position {
        x: state.player.x + dx,
        y: state.player.y + dy,
    };

    // Positions are kept distinct by placement/movement rules, so at most
    // one living enemy can occupy `candidate`.
    if let Some(enemy) = next
        .enemies
        .iter_mut()
        .find(|enemy| enemy.hp > 0 && enemy.position == candidate)
    {
        apply_player_attack_on_enemy(state, enemy, &mut next.player_hp, rng);
    } else if state.is_walkable(candidate) {
        next.player = candidate;
    }

    resolve_enemy_phase_and_end_of_turn(state, &mut next, rng);
    next
}

/// Resolves an active-skill-use turn: applies the skill's direct effect
/// (Ranged Attack's line-scan attack, or Dash's move-with-passthrough),
/// resets that skill's cooldown to its rarity-scaled value, ticks every
/// owned active skill's cooldown by 1, then runs the same enemy phase and
/// end-of-turn checks as a `Move` turn (see `resolve_enemy_phase_and_end_of_turn`).
///
/// A no-op — state cloned with flash fields reset, but no cooldown tick and
/// no enemy phase — if `skill` isn't owned, or if it's still on cooldown:
/// using a skill before it's ready has no effect at all rather than
/// double-triggering or wasting the player's turn.
fn resolve_skill_turn(
    state: &GameState,
    skill: SkillCard,
    direction: Direction,
    rng: &mut impl Rng,
) -> GameState {
    let mut next = state.clone();
    reset_flash_fields(&mut next);

    let Some(rarity) = owned_skill_rarity(&state.owned_skills, skill) else {
        return next;
    };
    let ready = state
        .active_skill_cooldowns
        .iter()
        .find(|(owned_skill, _)| *owned_skill == skill)
        .is_some_and(|(_, remaining)| *remaining == 0);
    if !ready {
        return next;
    }

    tick_active_skill_cooldowns(&mut next);

    match skill {
        SkillCard::RangedAttack => apply_ranged_attack(state, &mut next, direction, rarity, rng),
        SkillCard::Dash => apply_dash(&mut next, direction, rarity),
        SkillCard::Thorns | SkillCard::Lifesteal => {
            unreachable!("passive skills are never armed/used via UseSkill")
        }
    }

    if let Some(entry) = next
        .active_skill_cooldowns
        .iter_mut()
        .find(|(owned_skill, _)| *owned_skill == skill)
    {
        entry.1 = match skill {
            SkillCard::RangedAttack => RANGED_ATTACK_COOLDOWN[rarity.index()],
            SkillCard::Dash => DASH_COOLDOWN[rarity.index()],
            SkillCard::Thorns | SkillCard::Lifesteal => unreachable!(),
        };
    }

    resolve_enemy_phase_and_end_of_turn(state, &mut next, rng);
    next
}

/// Scans from the player's position in `direction`, up to a rarity-scaled
/// range, for the first living enemy — stopping early at a wall or the grid
/// edge — and resolves an attack against it using the player's own
/// damage/hit-chance stats, exactly like the melee bump-attack in
/// `resolve_turn`. No effect if no enemy is found within range.
fn apply_ranged_attack(
    state: &GameState,
    next: &mut GameState,
    direction: Direction,
    rarity: RarityTier,
    rng: &mut impl Rng,
) {
    let (dx, dy) = direction.delta();
    let range = RANGED_ATTACK_RANGE[rarity.index()];
    let mut pos = state.player;
    for _ in 0..range {
        pos = Position {
            x: pos.x + dx,
            y: pos.y + dy,
        };
        if !state.is_walkable(pos) {
            break;
        }
        if let Some(enemy) = next
            .enemies
            .iter_mut()
            .find(|enemy| enemy.hp > 0 && enemy.position == pos)
        {
            apply_player_attack_on_enemy(state, enemy, &mut next.player_hp, rng);
            return;
        }
    }
}

/// Moves the player up to a rarity-scaled distance in `direction`, stopping
/// at the first wall (or grid edge). Passes through a living enemy's tile
/// without dealing or taking damage — that tile doesn't count against the
/// distance budget — but only when the tile beyond it is clear (walkable and
/// not itself occupied by another living enemy); otherwise the dash stops
/// just short of the enemy. Without this lookahead, an enemy sitting right
/// in front of a wall would strand the player on the enemy's own tile,
/// handing it a free, undodgeable bump-attack in the very same turn's enemy
/// phase — contradicting "without dealing or taking damage."
fn apply_dash(next: &mut GameState, direction: Direction, rarity: RarityTier) {
    let (dx, dy) = direction.delta();
    let mut distance_remaining = DASH_DISTANCE[rarity.index()];
    let mut pos = next.player;
    while distance_remaining > 0 {
        let candidate = Position {
            x: pos.x + dx,
            y: pos.y + dy,
        };
        if !next.is_walkable(candidate) {
            break;
        }
        let is_enemy_tile = |tile: Position| next.enemies.iter().any(|enemy| enemy.hp > 0 && enemy.position == tile);
        if is_enemy_tile(candidate) {
            let beyond = Position {
                x: candidate.x + dx,
                y: candidate.y + dy,
            };
            if !next.is_walkable(beyond) || is_enemy_tile(beyond) {
                break; // no room to land past the enemy: stop short of it
            }
            pos = candidate; // pass through without consuming the distance budget
            continue;
        }
        pos = candidate;
        distance_remaining -= 1;
    }
    next.player = pos;
}

/// Runs the enemy phase and end-of-turn checks shared by every turn
/// regardless of which `PlayerAction` resolved it: each living enemy either
/// bump-attacks the player or takes one step toward them, in vector order
/// (an enemy won't step onto a tile another living enemy already occupies
/// this turn, checked against the in-progress `next.enemies`, not the
/// pre-turn snapshot); then checks death (`Status::Died`) and staircase
/// arrival (`Status::ChoosingReward` + a fresh `reward_offer`), with death
/// taking precedence over a same-turn staircase arrival.
fn resolve_enemy_phase_and_end_of_turn(state: &GameState, next: &mut GameState, rng: &mut impl Rng) {
    for i in 0..next.enemies.len() {
        if next.enemies[i].hp <= 0 {
            continue;
        }
        let from = next.enemies[i].position;
        let enemy_move = step_toward(from, next.player);
        if enemy_move == next.player {
            let damage =
                resolve_attack(&mut next.player_hp, MIN_DAMAGE, MAX_DAMAGE, HIT_CHANCE, rng);
            next.player_damage_taken += damage;
            if let Some(rarity) = owned_skill_rarity(&state.owned_skills, SkillCard::Thorns) {
                let reflected = scale_damage(damage, THORNS_MAGNITUDE[rarity.index()]);
                next.enemies[i].hp -= reflected;
                // Accumulates rather than overwrites: this enemy may already
                // carry damage_taken from the player's own bump-attack
                // earlier this same turn.
                next.enemies[i].damage_taken += reflected;
            }
        } else if next.is_walkable(enemy_move)
            && !next
                .enemies
                .iter()
                .any(|enemy| enemy.hp > 0 && enemy.position == enemy_move)
        {
            next.enemies[i].position = enemy_move;
        }
    }

    if next.player_hp <= 0 {
        next.status = Status::Died;
    } else if next.player == next.staircase {
        next.status = Status::ChoosingReward;
        next.reward_offer = Some(generate_reward_offer(next.depth, &next.owned_skills, rng));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    /// Breadth-first search over walkable tiles, used to prove the acceptance
    /// criterion that entrance and staircase are always connected.
    fn is_reachable(state: &GameState, from: Position, to: Position) -> bool {
        #[allow(clippy::cast_sign_loss)]
        let index_of = |pos: Position| (pos.y * state.width + pos.x) as usize;

        let mut visited = vec![false; state.tiles.len()];
        visited[index_of(from)] = true;
        let mut queue = VecDeque::from([from]);

        while let Some(pos) = queue.pop_front() {
            if pos == to {
                return true;
            }
            for direction in [
                Direction::Up,
                Direction::Down,
                Direction::Left,
                Direction::Right,
            ] {
                let (dx, dy) = direction.delta();
                let next = Position {
                    x: pos.x + dx,
                    y: pos.y + dy,
                };
                if !state.is_walkable(next) {
                    continue;
                }
                let idx = index_of(next);
                if !visited[idx] {
                    visited[idx] = true;
                    queue.push_back(next);
                }
            }
        }
        false
    }

    #[test]
    fn generated_level_has_expected_dimensions() {
        let state = generate_level(0);
        assert_eq!(state.width, GRID_WIDTH);
        assert_eq!(state.height, GRID_HEIGHT);
        assert_eq!(state.tiles.len(), (GRID_WIDTH * GRID_HEIGHT) as usize);
    }

    #[test]
    fn generated_level_is_bounded_by_walls() {
        let state = generate_level(0);
        for x in 0..state.width {
            assert_eq!(state.tile_at(Position { x, y: 0 }), Some(Tile::Wall));
            assert_eq!(
                state.tile_at(Position {
                    x,
                    y: state.height - 1
                }),
                Some(Tile::Wall)
            );
        }
        for y in 0..state.height {
            assert_eq!(state.tile_at(Position { x: 0, y }), Some(Tile::Wall));
            assert_eq!(
                state.tile_at(Position {
                    x: state.width - 1,
                    y
                }),
                Some(Tile::Wall)
            );
        }
    }

    #[test]
    fn generated_level_player_starts_on_floor() {
        let state = generate_level(0);
        assert_eq!(state.tile_at(state.player), Some(Tile::Floor));
    }

    #[test]
    fn generated_level_staircase_is_a_staircase_tile() {
        let state = generate_level(0);
        assert_eq!(state.tile_at(state.staircase), Some(Tile::Staircase));
    }

    #[test]
    fn generate_level_is_deterministic_for_a_given_seed() {
        let first = generate_level(42);
        let second = generate_level(42);
        assert_eq!(first.player, second.player);
        assert_eq!(first.staircase, second.staircase);
        assert!(first.tiles == second.tiles);
    }

    #[test]
    fn generate_level_is_not_a_fixed_static_room() {
        // Different seeds are expected to place the entrance differently —
        // unlike the old single hand-authored room, layout depends on seed.
        let a = generate_level(1);
        let b = generate_level(2);
        assert!(a.player != b.player || a.staircase != b.staircase || a.tiles != b.tiles);
    }

    #[test]
    fn generated_level_connects_entrance_to_staircase_across_seeds() {
        for seed in 0..200u64 {
            let state = generate_level(seed);
            assert!(
                is_reachable(&state, state.player, state.staircase),
                "seed {seed} produced an unreachable staircase"
            );
        }
    }

    /// A tiny hand-built 5x1 corridor, independent of procedural generation,
    /// with the enemy placed two tiles right of the player and no wall
    /// between them — used to exercise movement/combat in isolation.
    fn corridor_state() -> GameState {
        GameState {
            width: 5,
            height: 1,
            tiles: vec![Tile::Floor; 5],
            player: Position { x: 1, y: 0 },
            player_hp: PLAYER_STARTING_HP,
            player_max_hp: PLAYER_STARTING_HP,
            player_min_damage: PLAYER_STARTING_MIN_DAMAGE,
            player_max_damage: PLAYER_STARTING_MAX_DAMAGE,
            player_hit_chance: PLAYER_STARTING_HIT_CHANCE,
            enemies: vec![Enemy {
                position: Position { x: 3, y: 0 },
                hp: ENEMY_STARTING_HP,
                max_hp: ENEMY_STARTING_HP,
                damage_taken: 0,
            }],
            player_damage_taken: 0,
            staircase: Position { x: 4, y: 0 },
            status: Status::Playing,
            reward_offer: None,
            depth: 1,
            owned_skills: Vec::new(),
            active_skill_cooldowns: Vec::new(),
        }
    }

    #[test]
    fn step_moves_player_into_open_floor() {
        let state = generate_level(0);
        let start = state.player;
        let mut rng = StdRng::seed_from_u64(0);
        let next = step(&state, PlayerAction::Move(Direction::Right), &mut rng);
        assert_eq!(
            next.player,
            Position {
                x: start.x + 1,
                y: start.y
            }
        );
    }

    #[test]
    fn step_blocks_movement_into_a_wall() {
        // A tiny hand-built room, independent of procedural generation, to
        // exercise the wall-collision rule in isolation.
        let state = GameState {
            width: 3,
            height: 3,
            tiles: vec![
                Tile::Wall,
                Tile::Wall,
                Tile::Wall,
                Tile::Wall,
                Tile::Floor,
                Tile::Wall,
                Tile::Wall,
                Tile::Wall,
                Tile::Wall,
            ],
            player: Position { x: 1, y: 1 },
            player_hp: PLAYER_STARTING_HP,
            player_max_hp: PLAYER_STARTING_HP,
            player_min_damage: PLAYER_STARTING_MIN_DAMAGE,
            player_max_damage: PLAYER_STARTING_MAX_DAMAGE,
            player_hit_chance: PLAYER_STARTING_HIT_CHANCE,
            enemies: vec![Enemy {
                position: Position { x: 1, y: 1 },
                hp: 0,
                max_hp: ENEMY_STARTING_HP,
                damage_taken: 0,
            }],
            player_damage_taken: 0,
            staircase: Position { x: 1, y: 1 },
            status: Status::Playing,
            reward_offer: None,
            depth: 1,
            owned_skills: Vec::new(),
            active_skill_cooldowns: Vec::new(),
        };
        let before = state.player;
        let mut rng = StdRng::seed_from_u64(0);
        let after = step(&state, PlayerAction::Move(Direction::Right), &mut rng);
        assert_eq!(after.player, before);
    }

    #[test]
    fn step_blocks_movement_out_of_bounds() {
        // A degenerate 1x1 floor state with no valid moves in any direction.
        let state = GameState {
            width: 1,
            height: 1,
            tiles: vec![Tile::Floor],
            player: Position { x: 0, y: 0 },
            player_hp: PLAYER_STARTING_HP,
            player_max_hp: PLAYER_STARTING_HP,
            player_min_damage: PLAYER_STARTING_MIN_DAMAGE,
            player_max_damage: PLAYER_STARTING_MAX_DAMAGE,
            player_hit_chance: PLAYER_STARTING_HIT_CHANCE,
            enemies: vec![Enemy {
                position: Position { x: 0, y: 0 },
                hp: 0,
                max_hp: ENEMY_STARTING_HP,
                damage_taken: 0,
            }],
            player_damage_taken: 0,
            staircase: Position { x: 0, y: 0 },
            status: Status::Playing,
            reward_offer: None,
            depth: 1,
            owned_skills: Vec::new(),
            active_skill_cooldowns: Vec::new(),
        };
        for direction in [
            Direction::Up,
            Direction::Down,
            Direction::Left,
            Direction::Right,
        ] {
            let mut rng = StdRng::seed_from_u64(0);
            let after = step(&state, PlayerAction::Move(direction), &mut rng);
            assert_eq!(after.player, state.player);
        }
    }

    #[test]
    fn generated_level_places_a_living_enemy_on_floor_distinct_from_player_and_staircase() {
        // Includes seeds 1_986_938 and 1_988_033, which produce rooms whose
        // centers coincide with the entrance and staircase respectively —
        // regression coverage for the room-center-collision fallback.
        let seeds = (0..2000u64).chain([1_986_938, 1_988_033]);
        for seed in seeds {
            let state = generate_level(seed);
            assert!(!state.enemies.is_empty());
            for enemy in &state.enemies {
                assert_eq!(state.tile_at(enemy.position), Some(Tile::Floor));
                assert!(enemy.hp > 0);
                assert_ne!(
                    enemy.position, state.player,
                    "seed {seed} placed an enemy on the player"
                );
                assert_ne!(
                    enemy.position, state.staircase,
                    "seed {seed} placed an enemy on the staircase"
                );
            }
        }
    }

    #[test]
    fn step_moves_enemy_one_tile_toward_the_player() {
        let state = corridor_state();
        let mut rng = StdRng::seed_from_u64(0);
        // Move the player away from the enemy so this turn's enemy phase is
        // a plain chase step, not a bump-attack.
        let next = step(&state, PlayerAction::Move(Direction::Left), &mut rng);
        assert_eq!(next.enemies[0].position, Position { x: 2, y: 0 });
    }

    #[test]
    fn moving_into_the_enemy_triggers_combat_instead_of_movement() {
        let mut state = corridor_state();
        state.enemies[0].position = Position { x: 2, y: 0 }; // adjacent to the player
        let mut rng = StdRng::seed_from_u64(1);
        let next = step(&state, PlayerAction::Move(Direction::Right), &mut rng);
        // The player never occupies the enemy's tile: either the enemy took
        // damage (hit) or it didn't (miss), but the player stayed put.
        assert_eq!(next.player, state.player);
        assert!(next.enemies[0].hp <= state.enemies[0].hp);
    }

    #[test]
    fn dead_enemy_does_not_act_or_block_movement() {
        let mut state = corridor_state();
        state.enemies[0].position = Position { x: 2, y: 0 }; // adjacent to the player
        state.enemies[0].hp = 0;
        let mut rng = StdRng::seed_from_u64(0);
        let next = step(&state, PlayerAction::Move(Direction::Right), &mut rng);
        assert_eq!(next.player, Position { x: 2, y: 0 });
        assert_eq!(next.enemies[0].position, state.enemies[0].position);
        assert_eq!(next.enemies[0].hp, 0);
    }

    #[test]
    fn enemy_bump_attacking_the_player_never_moves_the_enemy_onto_the_player() {
        // Default corridor: player at x=1, enemy at x=3. Moving right steps
        // the player to x=2 (not onto the enemy), leaving the enemy exactly
        // one tile away — its chase step would land on the player, so it
        // must resolve as a bump-attack rather than a move.
        let state = corridor_state();
        let mut rng = StdRng::seed_from_u64(2);
        let next = step(&state, PlayerAction::Move(Direction::Right), &mut rng);
        assert_eq!(next.player, Position { x: 2, y: 0 });
        assert_eq!(
            next.enemies[0].position, state.enemies[0].position,
            "enemy must not move onto the player"
        );
        assert!(next.player_hp <= state.player_hp);
    }

    #[test]
    fn combat_resolution_never_damages_on_a_miss_and_stays_within_damage_bounds() {
        for seed in 0..2000u64 {
            let mut rng = StdRng::seed_from_u64(seed);
            let mut hp = 100;
            let damage = resolve_attack(&mut hp, MIN_DAMAGE, MAX_DAMAGE, HIT_CHANCE, &mut rng);
            assert_eq!(
                damage,
                100 - hp,
                "seed {seed} reported damage inconsistent with the HP it removed"
            );
            assert!(
                damage == 0 || (MIN_DAMAGE..=MAX_DAMAGE).contains(&damage),
                "seed {seed} produced out-of-range damage {damage}"
            );
        }
    }

    #[test]
    fn combat_resolution_hits_and_misses_across_seeds() {
        let (mut hits, mut misses) = (0, 0);
        for seed in 0..2000u64 {
            let mut rng = StdRng::seed_from_u64(seed);
            let mut hp = 100;
            if resolve_attack(&mut hp, MIN_DAMAGE, MAX_DAMAGE, HIT_CHANCE, &mut rng) > 0 {
                hits += 1;
            } else {
                misses += 1;
            }
        }
        assert!(hits > 0, "expected at least one hit across 2000 seeds");
        assert!(misses > 0, "expected at least one miss across 2000 seeds");
    }

    #[test]
    fn step_reports_damage_dealt_to_the_correct_side() {
        // Player at x=1 with the enemy adjacent at x=2: moving right
        // bump-attacks the enemy, and the enemy's own chase step then lands
        // on the player, so a single turn can damage either side, both, or
        // neither depending on the rolls. Across seeds, every reported
        // damage figure must equal the HP that side actually lost.
        let mut state = corridor_state();
        state.enemies[0].position = Position { x: 2, y: 0 };

        let (mut player_hits, mut enemy_hits) = (0, 0);
        for seed in 0..1000u64 {
            let mut rng = StdRng::seed_from_u64(seed);
            let next = step(&state, PlayerAction::Move(Direction::Right), &mut rng);
            assert_eq!(
                next.enemies[0].damage_taken,
                state.enemies[0].hp - next.enemies[0].hp,
                "seed {seed} misreported enemy damage"
            );
            assert_eq!(
                next.player_damage_taken,
                state.player_hp - next.player_hp,
                "seed {seed} misreported player damage"
            );
            if next.player_damage_taken > 0 {
                player_hits += 1;
            }
            if next.enemies[0].damage_taken > 0 {
                enemy_hits += 1;
            }
        }
        assert!(player_hits > 0, "expected the player to be hit at least once");
        assert!(enemy_hits > 0, "expected the enemy to be hit at least once");
    }

    #[test]
    fn step_reports_no_damage_once_the_run_has_ended() {
        let mut state = corridor_state();
        state.status = Status::Died;
        state.player_damage_taken = 3;
        state.enemies[0].damage_taken = 2;
        let mut rng = StdRng::seed_from_u64(0);
        let next = step(&state, PlayerAction::Move(Direction::Right), &mut rng);
        assert_eq!(next.player_damage_taken, 0);
        assert_eq!(next.enemies[0].damage_taken, 0);
    }

    #[test]
    fn step_toward_moves_along_the_axis_with_greater_distance() {
        let from = Position { x: 0, y: 0 };
        assert_eq!(
            step_toward(from, Position { x: 5, y: 1 }),
            Position { x: 1, y: 0 }
        );
        assert_eq!(
            step_toward(from, Position { x: 1, y: 5 }),
            Position { x: 0, y: 1 }
        );
    }

    #[test]
    fn step_toward_stands_still_when_already_at_the_target() {
        let pos = Position { x: 2, y: 2 };
        assert_eq!(step_toward(pos, pos), pos);
    }

    #[test]
    fn step_sets_died_when_player_hp_reaches_zero() {
        // A 4-tile corridor: player one HP from death, enemy two tiles away.
        // Moving right leaves the enemy exactly one tile from the player's
        // new position, so its chase step lands on the player — a
        // bump-attack. Search for a seed that rolls a hit, isolating "enemy
        // attack kills player" from any other path.
        let state = GameState {
            width: 4,
            height: 1,
            tiles: vec![Tile::Floor; 4],
            player: Position { x: 1, y: 0 },
            player_hp: 1,
            player_max_hp: 1,
            player_min_damage: PLAYER_STARTING_MIN_DAMAGE,
            player_max_damage: PLAYER_STARTING_MAX_DAMAGE,
            player_hit_chance: PLAYER_STARTING_HIT_CHANCE,
            enemies: vec![Enemy {
                position: Position { x: 3, y: 0 },
                hp: ENEMY_STARTING_HP,
                max_hp: ENEMY_STARTING_HP,
                damage_taken: 0,
            }],
            player_damage_taken: 0,
            staircase: Position { x: 0, y: 0 },
            status: Status::Playing,
            reward_offer: None,
            depth: 1,
            owned_skills: Vec::new(),
            active_skill_cooldowns: Vec::new(),
        };
        let seed = (0..1000u64)
            .find(|&seed| {
                let mut rng = StdRng::seed_from_u64(seed);
                let next = step(&state, PlayerAction::Move(Direction::Right), &mut rng);
                next.status == Status::Died
            })
            .expect("expected at least one seed in range to produce a killing hit");

        let mut rng = StdRng::seed_from_u64(seed);
        let next = step(&state, PlayerAction::Move(Direction::Right), &mut rng);
        assert_eq!(next.status, Status::Died);
        assert!(next.player_hp <= 0);
    }

    /// A tiny hand-built 3x1 corridor with the player one tile from the
    /// staircase and its only enemy already defeated, so combat is fully
    /// bypassed — isolates the staircase transition from any rng-dependent
    /// combat outcome. Used by the reward-offer tests below too.
    fn staircase_adjacent_state() -> GameState {
        GameState {
            width: 3,
            height: 1,
            tiles: vec![Tile::Floor, Tile::Floor, Tile::Staircase],
            player: Position { x: 1, y: 0 },
            player_hp: PLAYER_STARTING_HP,
            player_max_hp: PLAYER_STARTING_HP,
            player_min_damage: PLAYER_STARTING_MIN_DAMAGE,
            player_max_damage: PLAYER_STARTING_MAX_DAMAGE,
            player_hit_chance: PLAYER_STARTING_HIT_CHANCE,
            enemies: vec![Enemy {
                position: Position { x: 0, y: 0 },
                hp: 0,
                max_hp: ENEMY_STARTING_HP,
                damage_taken: 0,
            }],
            player_damage_taken: 0,
            staircase: Position { x: 2, y: 0 },
            status: Status::Playing,
            reward_offer: None,
            depth: 1,
            owned_skills: Vec::new(),
            active_skill_cooldowns: Vec::new(),
        }
    }

    #[test]
    fn step_sets_choosing_reward_when_player_reaches_the_staircase() {
        let state = staircase_adjacent_state();
        let mut rng = StdRng::seed_from_u64(0);
        let next = step(&state, PlayerAction::Move(Direction::Right), &mut rng);
        assert_eq!(next.player, Position { x: 2, y: 0 });
        assert_eq!(next.status, Status::ChoosingReward);
        assert!(
            next.reward_offer.is_some(),
            "reaching the staircase must roll a reward offer"
        );
    }

    #[test]
    fn died_takes_precedence_over_descended_in_the_same_turn() {
        // Player steps onto the staircase; a separate, still-living enemy
        // one tile further along then bump-attacks the player on its chase
        // step. When that attack is a killing hit, status must resolve to
        // Died, not ChoosingReward, even though the player reached the
        // stairs this same turn.
        let state = GameState {
            width: 4,
            height: 1,
            tiles: vec![Tile::Floor, Tile::Floor, Tile::Staircase, Tile::Floor],
            player: Position { x: 1, y: 0 },
            player_hp: 1,
            player_max_hp: 1,
            player_min_damage: PLAYER_STARTING_MIN_DAMAGE,
            player_max_damage: PLAYER_STARTING_MAX_DAMAGE,
            player_hit_chance: PLAYER_STARTING_HIT_CHANCE,
            enemies: vec![Enemy {
                position: Position { x: 3, y: 0 },
                hp: ENEMY_STARTING_HP,
                max_hp: ENEMY_STARTING_HP,
                damage_taken: 0,
            }],
            player_damage_taken: 0,
            staircase: Position { x: 2, y: 0 },
            status: Status::Playing,
            reward_offer: None,
            depth: 1,
            owned_skills: Vec::new(),
            active_skill_cooldowns: Vec::new(),
        };
        let seed = (0..1000u64)
            .find(|&seed| {
                let mut rng = StdRng::seed_from_u64(seed);
                let next = step(&state, PlayerAction::Move(Direction::Right), &mut rng);
                next.player == Position { x: 2, y: 0 } && next.status == Status::Died
            })
            .expect("expected at least one seed to produce a killing hit after descending");

        let mut rng = StdRng::seed_from_u64(seed);
        let next = step(&state, PlayerAction::Move(Direction::Right), &mut rng);
        assert_eq!(
            next.player,
            Position { x: 2, y: 0 },
            "player should have reached the staircase tile"
        );
        assert_eq!(
            next.status,
            Status::Died,
            "a same-turn kill must take precedence over reaching the staircase"
        );
    }

    #[test]
    fn step_is_a_no_op_once_the_run_has_ended() {
        let state = GameState {
            width: 3,
            height: 1,
            tiles: vec![Tile::Floor; 3],
            player: Position { x: 1, y: 0 },
            player_hp: 0,
            player_max_hp: 0,
            player_min_damage: PLAYER_STARTING_MIN_DAMAGE,
            player_max_damage: PLAYER_STARTING_MAX_DAMAGE,
            player_hit_chance: PLAYER_STARTING_HIT_CHANCE,
            enemies: vec![Enemy {
                position: Position { x: 2, y: 0 },
                hp: ENEMY_STARTING_HP,
                max_hp: ENEMY_STARTING_HP,
                damage_taken: 0,
            }],
            player_damage_taken: 0,
            staircase: Position { x: 0, y: 0 },
            status: Status::Died,
            reward_offer: None,
            depth: 1,
            owned_skills: Vec::new(),
            active_skill_cooldowns: Vec::new(),
        };
        let mut rng = StdRng::seed_from_u64(0);
        let next = step(&state, PlayerAction::Move(Direction::Left), &mut rng);
        assert_eq!(next.player, state.player);
        assert_eq!(next.enemies[0].position, state.enemies[0].position);
        assert_eq!(next.status, Status::Died);
    }

    #[test]
    fn generate_level_starts_at_depth_one() {
        assert_eq!(generate_level(0).depth, STARTING_DEPTH);
    }

    #[test]
    fn generate_level_places_exactly_one_enemy_at_depth_one() {
        let state = generate_level(0);
        assert_eq!(state.enemies.len(), 1);
        assert_eq!(state.enemies[0].max_hp, ENEMY_STARTING_HP);
    }

    #[test]
    fn generate_next_level_increments_depth() {
        let base = generate_level(0);
        let next = generate_next_level(
            1,
            base.depth + 1,
            base.player_hp,
            base.player_max_hp,
            base.player_min_damage,
            base.player_max_damage,
            base.player_hit_chance,
            base.owned_skills.clone(),
        );
        assert_eq!(next.depth, base.depth + 1);
    }

    #[test]
    fn generate_next_level_carries_forward_player_hp() {
        let next = generate_next_level(
            1,
            2,
            7,
            PLAYER_STARTING_HP,
            PLAYER_STARTING_MIN_DAMAGE,
            PLAYER_STARTING_MAX_DAMAGE,
            PLAYER_STARTING_HIT_CHANCE,
            Vec::new(),
        );
        assert_eq!(next.player_hp, 7);
    }

    #[test]
    fn generate_level_seeds_player_combat_stats_from_defaults() {
        let state = generate_level(0);
        assert_eq!(state.player_max_hp, PLAYER_STARTING_HP);
        assert_eq!(state.player_min_damage, PLAYER_STARTING_MIN_DAMAGE);
        assert_eq!(state.player_max_damage, PLAYER_STARTING_MAX_DAMAGE);
        #[allow(clippy::float_cmp)] // value is carried through unchanged, not computed
        {
            assert_eq!(state.player_hit_chance, PLAYER_STARTING_HIT_CHANCE);
        }
    }

    #[test]
    fn generate_next_level_carries_forward_player_combat_stats() {
        let next = generate_next_level(1, 2, PLAYER_STARTING_HP, 20, 3, 9, 0.5, Vec::new());
        assert_eq!(next.player_max_hp, 20);
        assert_eq!(next.player_min_damage, 3);
        assert_eq!(next.player_max_damage, 9);
        #[allow(clippy::float_cmp)] // value is carried through unchanged, not computed
        {
            assert_eq!(next.player_hit_chance, 0.5);
        }
    }

    #[test]
    fn player_bump_attack_uses_player_combat_stats_not_enemy_constants() {
        // A guaranteed hit (hit_chance 1.0) with a fixed damage range distinct
        // from MIN_DAMAGE/MAX_DAMAGE: if the player's own fields are being
        // read, every hit lands for exactly 7 damage, which is out of the
        // enemy-facing MIN_DAMAGE..=MAX_DAMAGE range.
        let mut state = corridor_state();
        state.enemies[0].position = Position { x: 2, y: 0 }; // adjacent to the player
        state.enemies[0].hp = 100;
        state.enemies[0].max_hp = 100;
        state.player_min_damage = 7;
        state.player_max_damage = 7;
        state.player_hit_chance = 1.0;

        let mut rng = StdRng::seed_from_u64(0);
        let next = step(&state, PlayerAction::Move(Direction::Right), &mut rng);
        assert_eq!(next.enemies[0].damage_taken, 7);
        assert!(!(MIN_DAMAGE..=MAX_DAMAGE).contains(&7));
    }

    #[test]
    fn enemy_attack_still_uses_shared_constants_regardless_of_player_combat_stats() {
        // The player's own fields are set to an impossible hit chance so any
        // damage taken by the player must have come from the enemy's
        // constant-driven roll, not the player's fields leaking into it.
        let mut state = corridor_state();
        state.player_min_damage = 999;
        state.player_max_damage = 999;
        state.player_hit_chance = 0.0;

        let mut rng = StdRng::seed_from_u64(2);
        let next = step(&state, PlayerAction::Move(Direction::Right), &mut rng);
        let damage_taken = state.player_hp - next.player_hp;
        assert!(
            damage_taken == 0 || (MIN_DAMAGE..=MAX_DAMAGE).contains(&damage_taken),
            "enemy attack damage {damage_taken} must stay within the shared MIN_DAMAGE..=MAX_DAMAGE range"
        );
    }

    #[test]
    fn enemy_count_scales_with_depth_and_is_capped() {
        let mut previous = enemy_count_for_depth(1);
        assert_eq!(previous, 1);
        for depth in 2..=20u32 {
            let count = enemy_count_for_depth(depth);
            assert!(count >= previous, "enemy count should never decrease with depth");
            assert!(count <= ENEMY_CAP, "enemy count must respect ENEMY_CAP");
            previous = count;
        }
        assert_eq!(enemy_count_for_depth(20), ENEMY_CAP);
    }

    #[test]
    fn enemy_hp_scales_with_depth() {
        for depth in [1u32, 2, 3, 5, 10] {
            let expected = enemy_max_hp_for_depth(depth);
            for seed in 0..20u64 {
                let state = generate_next_level(
                    seed,
                    depth,
                    PLAYER_STARTING_HP,
                    PLAYER_STARTING_HP,
                    PLAYER_STARTING_MIN_DAMAGE,
                    PLAYER_STARTING_MAX_DAMAGE,
                    PLAYER_STARTING_HIT_CHANCE,
                    Vec::new(),
                );
                for enemy in &state.enemies {
                    assert_eq!(enemy.max_hp, expected);
                    assert_eq!(enemy.hp, expected);
                }
            }
        }
    }

    #[test]
    fn step_sums_damage_from_multiple_attacking_enemies_in_one_turn() {
        // Player boxed in by two enemies already adjacent on both sides —
        // both bump-attack on their turn, so player_damage_taken must equal
        // the actual combined HP loss, not just one attacker's contribution.
        let state = GameState {
            width: 3,
            height: 1,
            tiles: vec![Tile::Floor; 3],
            player: Position { x: 1, y: 0 },
            player_hp: PLAYER_STARTING_HP,
            player_max_hp: PLAYER_STARTING_HP,
            player_min_damage: PLAYER_STARTING_MIN_DAMAGE,
            player_max_damage: PLAYER_STARTING_MAX_DAMAGE,
            player_hit_chance: PLAYER_STARTING_HIT_CHANCE,
            enemies: vec![
                Enemy {
                    position: Position { x: 0, y: 0 },
                    hp: ENEMY_STARTING_HP,
                    max_hp: ENEMY_STARTING_HP,
                    damage_taken: 0,
                },
                Enemy {
                    position: Position { x: 2, y: 0 },
                    hp: ENEMY_STARTING_HP,
                    max_hp: ENEMY_STARTING_HP,
                    damage_taken: 0,
                },
            ],
            player_damage_taken: 0,
            staircase: Position { x: 1, y: 0 },
            status: Status::Playing,
            reward_offer: None,
            depth: 1,
            owned_skills: Vec::new(),
            active_skill_cooldowns: Vec::new(),
        };
        let mut both_hit_in_one_turn = false;
        for seed in 0..2000u64 {
            let mut rng = StdRng::seed_from_u64(seed);
            let next = step(&state, PlayerAction::Move(Direction::Up), &mut rng);
            assert_eq!(
                next.player_damage_taken,
                state.player_hp - next.player_hp,
                "seed {seed} misreported combined player damage"
            );
            if next.player_damage_taken > MAX_DAMAGE {
                both_hit_in_one_turn = true;
            }
        }
        assert!(
            both_hit_in_one_turn,
            "expected at least one seed where both enemies landed a hit in the same turn"
        );
    }

    #[test]
    fn step_enemies_do_not_stack_on_the_same_tile() {
        // Two enemies adjacent to each other, both chasing the far-away
        // player: the trailing enemy (index 0) would naively step onto the
        // leading enemy's (index 1) tile before it has had a chance to move
        // away this turn.
        let state = GameState {
            width: 5,
            height: 1,
            tiles: vec![Tile::Floor; 5],
            player: Position { x: 4, y: 0 },
            player_hp: PLAYER_STARTING_HP,
            player_max_hp: PLAYER_STARTING_HP,
            player_min_damage: PLAYER_STARTING_MIN_DAMAGE,
            player_max_damage: PLAYER_STARTING_MAX_DAMAGE,
            player_hit_chance: PLAYER_STARTING_HIT_CHANCE,
            enemies: vec![
                Enemy {
                    position: Position { x: 0, y: 0 },
                    hp: ENEMY_STARTING_HP,
                    max_hp: ENEMY_STARTING_HP,
                    damage_taken: 0,
                },
                Enemy {
                    position: Position { x: 1, y: 0 },
                    hp: ENEMY_STARTING_HP,
                    max_hp: ENEMY_STARTING_HP,
                    damage_taken: 0,
                },
            ],
            player_damage_taken: 0,
            staircase: Position { x: 4, y: 0 },
            status: Status::Playing,
            reward_offer: None,
            depth: 1,
            owned_skills: Vec::new(),
            active_skill_cooldowns: Vec::new(),
        };
        // Player can't move (blocked by the wall boundary above), isolating
        // the enemy chase phase from any player-movement side effect.
        let mut rng = StdRng::seed_from_u64(0);
        let next = step(&state, PlayerAction::Move(Direction::Up), &mut rng);
        assert_ne!(
            next.enemies[0].position, next.enemies[1].position,
            "enemies must not occupy the same tile after chasing"
        );
    }

    #[test]
    fn reward_offer_always_has_three_distinct_templates() {
        for depth in [1u32, 8, 15, 30] {
            for seed in 0..500u64 {
                let mut rng = StdRng::seed_from_u64(seed);
                let offer = generate_reward_offer(depth, &[], &mut rng);
                let cards = offer.map(|slot| slot.card);
                assert_ne!(cards[0], cards[1], "depth {depth} seed {seed} duplicated a template");
                assert_ne!(cards[0], cards[2], "depth {depth} seed {seed} duplicated a template");
                assert_ne!(cards[1], cards[2], "depth {depth} seed {seed} duplicated a template");
            }
        }
    }

    #[test]
    fn reward_offer_never_includes_an_already_owned_skill() {
        let owned = [OwnedSkill {
            skill: SkillCard::Thorns,
            rarity: RarityTier::Common,
        }];
        for seed in 0..500u64 {
            let mut rng = StdRng::seed_from_u64(seed);
            let offer = generate_reward_offer(1, &owned, &mut rng);
            for slot in offer {
                assert_ne!(
                    slot.card,
                    RewardCardTemplate::Skill(SkillCard::Thorns),
                    "seed {seed} re-offered an already-owned skill"
                );
            }
        }
    }

    #[test]
    fn picking_a_skill_card_records_it_as_owned_and_excludes_it_from_later_offers() {
        let mut state = staircase_adjacent_state();
        state.status = Status::ChoosingReward;
        state.reward_offer = Some([
            RewardCardOffer {
                card: RewardCardTemplate::Skill(SkillCard::Thorns),
                rarity: RarityTier::Rare,
            },
            RewardCardOffer {
                card: RewardCardTemplate::StatModifier(StatModifierCard::MaxHp),
                rarity: RarityTier::Common,
            },
            RewardCardOffer {
                card: RewardCardTemplate::StatModifier(StatModifierCard::Damage),
                rarity: RarityTier::Common,
            },
        ]);
        let mut rng = StdRng::seed_from_u64(0);
        let next = step(&state, PlayerAction::PickReward(0), &mut rng);
        assert_eq!(
            next.owned_skills,
            vec![OwnedSkill {
                skill: SkillCard::Thorns,
                rarity: RarityTier::Rare
            }]
        );

        for seed in 0..500u64 {
            let mut rng = StdRng::seed_from_u64(seed);
            let offer = generate_reward_offer(next.depth, &next.owned_skills, &mut rng);
            for slot in offer {
                assert_ne!(slot.card, RewardCardTemplate::Skill(SkillCard::Thorns));
            }
        }
    }

    #[test]
    fn thorns_reflects_the_rarity_scaled_percentage_of_damage_taken() {
        // Default corridor: player at x=1, enemy at x=3 (distance 2). Moving
        // right leaves the enemy exactly one tile from the player's new
        // position, so its chase step resolves as a bump-attack rather than
        // a move — isolating enemy-to-player damage with no player-dealt
        // damage this turn (see `enemy_bump_attacking_the_player_never_moves_the_enemy_onto_the_player`).
        let mut state = corridor_state();
        state.enemies[0].hp = 100;
        state.enemies[0].max_hp = 100;
        state.owned_skills = vec![OwnedSkill {
            skill: SkillCard::Thorns,
            rarity: RarityTier::Rare, // 25%
        }];

        let seed = (0..1000u64)
            .find(|&seed| {
                let mut rng = StdRng::seed_from_u64(seed);
                let next = step(&state, PlayerAction::Move(Direction::Right), &mut rng);
                next.player_damage_taken > 0
            })
            .expect("expected at least one seed to land an enemy hit");

        let mut rng = StdRng::seed_from_u64(seed);
        let next = step(&state, PlayerAction::Move(Direction::Right), &mut rng);
        let damage_taken = next.player_damage_taken;
        assert!(damage_taken > 0);
        let expected_reflected = scale_damage(damage_taken, THORNS_MAGNITUDE[RarityTier::Rare.index()]);
        assert_eq!(next.enemies[0].hp, 100 - expected_reflected);
        assert_eq!(
            next.enemies[0].damage_taken, expected_reflected,
            "reflected damage must be reported as damage_taken too, so the enemy's hit-feedback (flash/floating number) fires"
        );
    }

    #[test]
    fn lifesteal_heals_the_rarity_scaled_percentage_of_damage_dealt_capped_at_max_hp() {
        // The enemy's HP exactly equals the player's guaranteed hit damage,
        // so it dies on this bump-attack and never retaliates — isolating
        // player-to-enemy damage (and the lifesteal heal it triggers) from
        // any enemy counter-attack the same turn.
        let mut state = corridor_state();
        state.enemies[0].position = Position { x: 2, y: 0 }; // adjacent to the player
        state.enemies[0].hp = 10;
        state.enemies[0].max_hp = 100;
        state.player_hp = 5;
        state.player_max_hp = PLAYER_STARTING_HP;
        state.player_min_damage = 10;
        state.player_max_damage = 10;
        state.player_hit_chance = 1.0;
        state.owned_skills = vec![OwnedSkill {
            skill: SkillCard::Lifesteal,
            rarity: RarityTier::Rare, // 20%
        }];

        let mut rng = StdRng::seed_from_u64(0);
        let next = step(&state, PlayerAction::Move(Direction::Right), &mut rng);
        assert_eq!(next.enemies[0].damage_taken, 10);
        assert_eq!(next.enemies[0].hp, 0);
        let expected_heal = scale_damage(10, LIFESTEAL_MAGNITUDE[RarityTier::Rare.index()]);
        assert_eq!(next.player_hp, (5 + expected_heal).min(PLAYER_STARTING_HP));

        // Now with the player already near full HP, healing must not exceed max_hp.
        let mut near_full = state;
        near_full.player_hp = PLAYER_STARTING_HP - 1;
        let mut rng = StdRng::seed_from_u64(0);
        let capped = step(&near_full, PlayerAction::Move(Direction::Right), &mut rng);
        assert_eq!(capped.player_hp, PLAYER_STARTING_HP);
    }

    #[test]
    fn owned_skills_are_absent_after_a_death_triggered_generate_level() {
        let mut state = generate_level(0);
        state.owned_skills = vec![OwnedSkill {
            skill: SkillCard::Thorns,
            rarity: RarityTier::Legendary,
        }];
        assert!(!state.owned_skills.is_empty());

        let fresh = generate_level(0);
        assert!(fresh.owned_skills.is_empty());
    }

    #[test]
    fn active_skill_state_is_absent_after_a_death_triggered_generate_level() {
        let mut state = generate_level(0);
        state.owned_skills = vec![OwnedSkill {
            skill: SkillCard::RangedAttack,
            rarity: RarityTier::Legendary,
        }];
        state.active_skill_cooldowns = vec![(SkillCard::RangedAttack, 3)];
        assert!(!state.active_skill_cooldowns.is_empty());

        let fresh = generate_level(0);
        assert!(fresh.owned_skills.is_empty());
        assert!(fresh.active_skill_cooldowns.is_empty());
    }

    #[test]
    fn ranged_attack_and_dash_are_excluded_from_offers_once_owned() {
        for skill in [SkillCard::RangedAttack, SkillCard::Dash] {
            let owned = [OwnedSkill { skill, rarity: RarityTier::Common }];
            for seed in 0..500u64 {
                let mut rng = StdRng::seed_from_u64(seed);
                let offer = generate_reward_offer(1, &owned, &mut rng);
                for slot in offer {
                    assert_ne!(
                        slot.card,
                        RewardCardTemplate::Skill(skill),
                        "seed {seed} re-offered an already-owned {skill:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn picking_an_active_skill_card_adds_a_ready_cooldown_entry() {
        let mut state = staircase_adjacent_state();
        state.status = Status::ChoosingReward;
        state.reward_offer = Some([
            RewardCardOffer {
                card: RewardCardTemplate::Skill(SkillCard::RangedAttack),
                rarity: RarityTier::Rare,
            },
            RewardCardOffer {
                card: RewardCardTemplate::StatModifier(StatModifierCard::MaxHp),
                rarity: RarityTier::Common,
            },
            RewardCardOffer {
                card: RewardCardTemplate::StatModifier(StatModifierCard::Damage),
                rarity: RarityTier::Common,
            },
        ]);
        let mut rng = StdRng::seed_from_u64(0);
        let next = step(&state, PlayerAction::PickReward(0), &mut rng);
        assert_eq!(
            next.owned_skills,
            vec![OwnedSkill {
                skill: SkillCard::RangedAttack,
                rarity: RarityTier::Rare
            }]
        );
        assert_eq!(next.active_skill_cooldowns, vec![(SkillCard::RangedAttack, 0)]);
    }

    #[test]
    fn active_skill_cooldowns_reset_to_ready_on_descend() {
        let owned = vec![OwnedSkill {
            skill: SkillCard::RangedAttack,
            rarity: RarityTier::Common,
        }];
        let next = generate_next_level(
            1,
            2,
            PLAYER_STARTING_HP,
            PLAYER_STARTING_HP,
            PLAYER_STARTING_MIN_DAMAGE,
            PLAYER_STARTING_MAX_DAMAGE,
            PLAYER_STARTING_HIT_CHANCE,
            owned,
        );
        assert_eq!(next.active_skill_cooldowns, vec![(SkillCard::RangedAttack, 0)]);
    }

    /// `corridor_state()` with the enemy owning a `RangedAttack`/`Dash` slot
    /// set up as ready (cooldown 0) at the given rarity, and a guaranteed-hit
    /// player so Ranged Attack tests don't need seed-searching.
    fn corridor_state_with_ready_active_skill(skill: SkillCard, rarity: RarityTier) -> GameState {
        let mut state = corridor_state();
        state.owned_skills = vec![OwnedSkill { skill, rarity }];
        state.active_skill_cooldowns = vec![(skill, 0)];
        state.player_hit_chance = 1.0;
        state.player_min_damage = 7;
        state.player_max_damage = 7;
        state
    }

    #[test]
    fn using_ranged_attack_hits_the_first_living_enemy_within_range() {
        // corridor_state(): player at x=1, enemy at x=3 — 2 tiles away, well
        // within even the Common rarity's range of 3.
        let mut state = corridor_state_with_ready_active_skill(SkillCard::RangedAttack, RarityTier::Common);
        state.enemies[0].hp = 100;
        state.enemies[0].max_hp = 100;

        let mut rng = StdRng::seed_from_u64(0);
        let next = step(
            &state,
            PlayerAction::UseSkill(SkillCard::RangedAttack, Direction::Right),
            &mut rng,
        );
        assert_eq!(next.enemies[0].damage_taken, 7);
        assert_eq!(next.enemies[0].hp, 93);
    }

    #[test]
    fn ranged_attack_does_nothing_if_no_enemy_within_range() {
        let mut state = corridor_state_with_ready_active_skill(SkillCard::RangedAttack, RarityTier::Common);
        state.width = 8;
        state.height = 1;
        state.tiles = vec![Tile::Floor; 8];
        state.player = Position { x: 1, y: 0 };
        state.enemies[0].position = Position { x: 5, y: 0 }; // 4 tiles away, past Common's range of 3
        state.enemies[0].hp = 100;
        state.enemies[0].max_hp = 100;
        state.staircase = Position { x: 0, y: 0 }; // avoid the enemy's new spot coinciding with the staircase

        let mut rng = StdRng::seed_from_u64(0);
        let next = step(
            &state,
            PlayerAction::UseSkill(SkillCard::RangedAttack, Direction::Right),
            &mut rng,
        );
        assert_eq!(next.enemies[0].hp, 100);
        assert_eq!(next.enemies[0].damage_taken, 0);
        assert_eq!(next.player, state.player);
    }

    #[test]
    fn ranged_attack_hits_the_closest_enemy_when_multiple_are_in_line() {
        let mut state = corridor_state_with_ready_active_skill(SkillCard::RangedAttack, RarityTier::Legendary);
        state.width = 8;
        state.height = 1;
        state.tiles = vec![Tile::Floor; 8];
        state.player = Position { x: 1, y: 0 };
        state.staircase = Position { x: 7, y: 0 };
        state.enemies = vec![
            Enemy { position: Position { x: 3, y: 0 }, hp: 100, max_hp: 100, damage_taken: 0 },
            Enemy { position: Position { x: 5, y: 0 }, hp: 100, max_hp: 100, damage_taken: 0 },
        ];

        let mut rng = StdRng::seed_from_u64(0);
        let next = step(
            &state,
            PlayerAction::UseSkill(SkillCard::RangedAttack, Direction::Right),
            &mut rng,
        );
        assert_eq!(next.enemies[0].damage_taken, 7);
        assert_eq!(next.enemies[0].hp, 93);
        assert_eq!(next.enemies[1].damage_taken, 0);
        assert_eq!(next.enemies[1].hp, 100);
    }

    #[test]
    fn ranged_attack_is_blocked_by_a_wall_before_reaching_a_farther_enemy() {
        let mut state = corridor_state_with_ready_active_skill(SkillCard::RangedAttack, RarityTier::Legendary);
        state.width = 6;
        state.height = 1;
        state.tiles = vec![
            Tile::Floor,
            Tile::Floor,
            Tile::Wall,
            Tile::Floor,
            Tile::Floor,
            Tile::Floor,
        ];
        state.player = Position { x: 1, y: 0 };
        state.staircase = Position { x: 5, y: 0 };
        state.enemies = vec![Enemy {
            position: Position { x: 4, y: 0 },
            hp: 100,
            max_hp: 100,
            damage_taken: 0,
        }];

        let mut rng = StdRng::seed_from_u64(0);
        let next = step(
            &state,
            PlayerAction::UseSkill(SkillCard::RangedAttack, Direction::Right),
            &mut rng,
        );
        assert_eq!(next.enemies[0].hp, 100);
        assert_eq!(next.enemies[0].damage_taken, 0);
    }

    #[test]
    fn using_ranged_attack_before_cooldown_reaches_zero_is_fully_inert() {
        let mut state = corridor_state_with_ready_active_skill(SkillCard::RangedAttack, RarityTier::Common);
        state.active_skill_cooldowns = vec![(SkillCard::RangedAttack, 3)];
        state.enemies[0].hp = 100;
        state.enemies[0].max_hp = 100;

        let mut rng = StdRng::seed_from_u64(0);
        let next = step(
            &state,
            PlayerAction::UseSkill(SkillCard::RangedAttack, Direction::Right),
            &mut rng,
        );
        assert_eq!(next.enemies[0].hp, 100, "no-op skill use must not deal damage");
        assert_eq!(
            next.active_skill_cooldowns,
            vec![(SkillCard::RangedAttack, 3)],
            "cooldown must not tick further on a blocked use"
        );
        assert_eq!(next.player, state.player, "no turn consumed means the player doesn't move either");
        assert_eq!(
            next.enemies[0].position, state.enemies[0].position,
            "enemies must not act on a fully-inert blocked skill use"
        );
    }

    #[test]
    fn using_ranged_attack_resets_cooldown_to_the_rarity_scaled_value() {
        for rarity in RarityTier::ALL {
            let state = corridor_state_with_ready_active_skill(SkillCard::RangedAttack, rarity);
            let mut rng = StdRng::seed_from_u64(0);
            let next = step(
                &state,
                PlayerAction::UseSkill(SkillCard::RangedAttack, Direction::Right),
                &mut rng,
            );
            assert_eq!(
                next.active_skill_cooldowns,
                vec![(SkillCard::RangedAttack, RANGED_ATTACK_COOLDOWN[rarity.index()])]
            );
        }
    }

    #[test]
    fn active_skill_cooldowns_tick_down_once_per_move_turn() {
        let mut state = corridor_state();
        state.owned_skills = vec![OwnedSkill {
            skill: SkillCard::RangedAttack,
            rarity: RarityTier::Common,
        }];
        state.active_skill_cooldowns = vec![(SkillCard::RangedAttack, 2)];
        // Player boxed against the left wall so `Move(Left)` never actually
        // moves — isolating the cooldown tick from any combat side effect.
        state.player = Position { x: 0, y: 0 };
        state.enemies[0].position = Position { x: 3, y: 0 };

        let mut rng = StdRng::seed_from_u64(0);
        let after_one = step(&state, PlayerAction::Move(Direction::Left), &mut rng);
        assert_eq!(after_one.active_skill_cooldowns, vec![(SkillCard::RangedAttack, 1)]);

        let mut rng = StdRng::seed_from_u64(0);
        let after_two = step(&after_one, PlayerAction::Move(Direction::Left), &mut rng);
        assert_eq!(after_two.active_skill_cooldowns, vec![(SkillCard::RangedAttack, 0)]);

        // Saturates at 0 rather than underflowing.
        let mut rng = StdRng::seed_from_u64(0);
        let after_three = step(&after_two, PlayerAction::Move(Direction::Left), &mut rng);
        assert_eq!(after_three.active_skill_cooldowns, vec![(SkillCard::RangedAttack, 0)]);
    }

    #[test]
    fn each_owned_active_skill_has_an_independent_cooldown() {
        let mut state = corridor_state();
        state.owned_skills = vec![
            OwnedSkill { skill: SkillCard::RangedAttack, rarity: RarityTier::Common },
            OwnedSkill { skill: SkillCard::Dash, rarity: RarityTier::Common },
        ];
        state.active_skill_cooldowns = vec![(SkillCard::RangedAttack, 0), (SkillCard::Dash, 3)];
        state.player_hit_chance = 1.0;
        state.player_min_damage = 7;
        state.player_max_damage = 7;
        state.enemies[0].hp = 100;
        state.enemies[0].max_hp = 100;

        let mut rng = StdRng::seed_from_u64(0);
        let next = step(
            &state,
            PlayerAction::UseSkill(SkillCard::RangedAttack, Direction::Right),
            &mut rng,
        );
        assert_eq!(
            next.active_skill_cooldowns,
            vec![
                (SkillCard::RangedAttack, RANGED_ATTACK_COOLDOWN[RarityTier::Common.index()]),
                (SkillCard::Dash, 2),
            ]
        );
    }

    #[test]
    fn dash_moves_the_rarity_scaled_distance_in_the_chosen_direction() {
        for rarity in RarityTier::ALL {
            let mut state = corridor_state_with_ready_active_skill(SkillCard::Dash, rarity);
            state.width = 10;
            state.height = 1;
            state.tiles = vec![Tile::Floor; 10];
            state.player = Position { x: 1, y: 0 };
            state.staircase = Position { x: 9, y: 0 };
            state.enemies = vec![];

            let mut rng = StdRng::seed_from_u64(0);
            let next = step(
                &state,
                PlayerAction::UseSkill(SkillCard::Dash, Direction::Right),
                &mut rng,
            );
            assert_eq!(next.player.x, 1 + DASH_DISTANCE[rarity.index()]);
        }
    }

    #[test]
    fn dash_stops_at_the_first_wall() {
        let mut state = corridor_state_with_ready_active_skill(SkillCard::Dash, RarityTier::Legendary); // distance 3
        state.width = 6;
        state.height = 1;
        state.tiles = vec![
            Tile::Floor,
            Tile::Floor,
            Tile::Floor,
            Tile::Wall,
            Tile::Floor,
            Tile::Floor,
        ];
        state.player = Position { x: 1, y: 0 };
        state.staircase = Position { x: 5, y: 0 };
        state.enemies = vec![];

        let mut rng = StdRng::seed_from_u64(0);
        let next = step(
            &state,
            PlayerAction::UseSkill(SkillCard::Dash, Direction::Right),
            &mut rng,
        );
        assert_eq!(next.player, Position { x: 2, y: 0 }, "must stop at the last floor tile before the wall");
    }

    #[test]
    fn dash_passes_through_a_living_enemy_without_dealing_or_taking_damage() {
        let mut state = corridor_state_with_ready_active_skill(SkillCard::Dash, RarityTier::Legendary); // distance 3
        state.width = 8;
        state.height = 1;
        state.tiles = vec![Tile::Floor; 8];
        state.player = Position { x: 1, y: 0 };
        state.staircase = Position { x: 7, y: 0 };
        state.enemies = vec![Enemy {
            position: Position { x: 3, y: 0 }, // one tile into the dash path
            hp: 100,
            max_hp: 100,
            damage_taken: 0,
        }];

        let mut rng = StdRng::seed_from_u64(0);
        let next = step(
            &state,
            PlayerAction::UseSkill(SkillCard::Dash, Direction::Right),
            &mut rng,
        );
        assert_eq!(next.enemies[0].hp, 100, "the enemy must take no damage from the dash");
        assert_eq!(next.enemies[0].damage_taken, 0);
        // The enemy's tile doesn't count against the distance budget, so the
        // player travels the full rarity-scaled distance of genuine floor
        // tiles *plus* the one free pass over the enemy's tile.
        assert_eq!(
            next.player.x,
            1 + DASH_DISTANCE[RarityTier::Legendary.index()] + 1,
            "dash must not stop at the enemy's tile, and passing through it must be free"
        );
        assert_eq!(next.player_hp, state.player_hp, "the player must take no damage from passing through");
    }

    #[test]
    fn dash_lands_exactly_on_the_far_side_of_an_enemy_at_the_end_of_its_distance() {
        // Regression test: the enemy sits exactly `DASH_DISTANCE` tiles away
        // with open floor beyond it — before the lookahead fix, the dash
        // loop's distance budget ran out exactly on the enemy's tile,
        // letting that enemy bump-attack the player in the very same turn's
        // enemy phase, contradicting Dash's "no damage" guarantee.
        let mut state = corridor_state_with_ready_active_skill(SkillCard::Dash, RarityTier::Common); // distance 2
        state.width = 8;
        state.height = 1;
        state.tiles = vec![Tile::Floor; 8];
        state.player = Position { x: 1, y: 0 };
        state.staircase = Position { x: 7, y: 0 };
        state.enemies = vec![Enemy {
            position: Position { x: 3, y: 0 }, // exactly DASH_DISTANCE[Common] = 2 tiles away
            hp: 100,
            max_hp: 100,
            damage_taken: 0,
        }];

        let mut rng = StdRng::seed_from_u64(0);
        let next = step(
            &state,
            PlayerAction::UseSkill(SkillCard::Dash, Direction::Right),
            &mut rng,
        );
        assert_ne!(
            next.player, next.enemies[0].position,
            "the player must never rest on a living enemy's tile after a dash"
        );
        assert_eq!(next.player_hp, state.player_hp, "no same-turn bump-attack from a dash-adjacent overlap");
    }

    #[test]
    fn dash_stops_short_of_an_enemy_with_no_room_to_land_beyond_it() {
        // The enemy sits one tile into the dash path with a wall immediately
        // behind it, leaving no tile to land on past it — the dash must stop
        // just short of the enemy rather than resting on its tile.
        let mut state = corridor_state_with_ready_active_skill(SkillCard::Dash, RarityTier::Legendary); // distance 3
        state.width = 5;
        state.height = 1;
        state.tiles = vec![Tile::Floor, Tile::Floor, Tile::Floor, Tile::Wall, Tile::Wall];
        state.player = Position { x: 1, y: 0 };
        state.staircase = Position { x: 0, y: 0 };
        state.enemies = vec![Enemy {
            position: Position { x: 2, y: 0 },
            hp: 100,
            max_hp: 100,
            damage_taken: 0,
        }];

        let mut rng = StdRng::seed_from_u64(0);
        let next = step(
            &state,
            PlayerAction::UseSkill(SkillCard::Dash, Direction::Right),
            &mut rng,
        );
        assert_eq!(next.player, Position { x: 1, y: 0 }, "must stop short, never resting on the enemy's tile");
        assert_eq!(next.enemies[0].hp, 100);
        assert_eq!(next.player_hp, state.player_hp);
    }

    #[test]
    fn using_dash_before_cooldown_reaches_zero_is_fully_inert() {
        let mut state = corridor_state_with_ready_active_skill(SkillCard::Dash, RarityTier::Common);
        state.active_skill_cooldowns = vec![(SkillCard::Dash, 4)];

        let mut rng = StdRng::seed_from_u64(0);
        let next = step(
            &state,
            PlayerAction::UseSkill(SkillCard::Dash, Direction::Right),
            &mut rng,
        );
        assert_eq!(next.player, state.player, "no-op skill use must not move the player");
        assert_eq!(
            next.active_skill_cooldowns,
            vec![(SkillCard::Dash, 4)],
            "cooldown must not tick further on a blocked use"
        );
        assert_eq!(
            next.enemies[0].position, state.enemies[0].position,
            "enemies must not act on a fully-inert blocked skill use"
        );
    }

    /// Counts how many of `N` seeded rolls at `depth` land each rarity tier,
    /// indexed like `RarityTier::index` (Common, Rare, Super Rare,
    /// Legendary).
    fn rarity_roll_counts(depth: u32, samples: u64) -> [u64; 4] {
        let weights = rarity_weights_for_depth(depth);
        let mut counts = [0u64; 4];
        for seed in 0..samples {
            let mut rng = StdRng::seed_from_u64(seed);
            let rarity = roll_rarity(weights, &mut rng);
            counts[rarity.index()] += 1;
        }
        counts
    }

    #[test]
    fn rarity_weights_match_the_documented_endpoints_at_depth_one_and_fifteen() {
        const SAMPLES: u64 = 20_000;
        const TOLERANCE: f64 = 0.02; // 2 percentage points

        let assert_matches = |depth: u32, expected: [f64; 4]| {
            let counts = rarity_roll_counts(depth, SAMPLES);
            #[allow(clippy::cast_precision_loss)] // SAMPLES is a small constant
            for (i, &expected_weight) in expected.iter().enumerate() {
                let observed = counts[i] as f64 / SAMPLES as f64;
                assert!(
                    (observed - expected_weight).abs() < TOLERANCE,
                    "depth {depth} tier {i}: expected ~{expected_weight}, observed {observed}"
                );
            }
        };

        assert_matches(1, REWARD_RARITY_START_WEIGHTS);
        assert_matches(15, REWARD_RARITY_END_WEIGHTS);
        // Holds flat beyond depth 15.
        assert_matches(30, REWARD_RARITY_END_WEIGHTS);
    }

    #[test]
    fn rarity_weights_at_an_intermediate_depth_fall_strictly_between_the_endpoints() {
        const SAMPLES: u64 = 20_000;
        let depth_1 = rarity_roll_counts(1, SAMPLES);
        let depth_8 = rarity_roll_counts(8, SAMPLES);
        let depth_15 = rarity_roll_counts(15, SAMPLES);

        for i in 0..4 {
            let (lo, hi) = if depth_1[i] < depth_15[i] {
                (depth_1[i], depth_15[i])
            } else {
                (depth_15[i], depth_1[i])
            };
            assert!(
                depth_8[i] > lo && depth_8[i] < hi,
                "tier {i}: depth 8 count {} expected strictly between depth 1 ({lo}) and depth 15 ({hi})",
                depth_8[i]
            );
        }
    }

    #[test]
    fn hit_chance_picks_are_clamped_to_one_hundred_percent() {
        // Stacking Legendary +Hit Chance picks (0.25 each) past 4 picks would
        // otherwise push player_hit_chance above 1.0, which `resolve_attack`
        // feeds straight into `Rng::gen_bool` — panicking for any value
        // outside 0.0..=1.0.
        let mut state = staircase_adjacent_state();
        state.player_hit_chance = 0.9;
        state.status = Status::ChoosingReward;
        state.reward_offer = Some([
            RewardCardOffer {
                card: RewardCardTemplate::StatModifier(StatModifierCard::HitChance),
                rarity: RarityTier::Legendary,
            },
            RewardCardOffer { card: RewardCardTemplate::StatModifier(StatModifierCard::MaxHp), rarity: RarityTier::Common },
            RewardCardOffer { card: RewardCardTemplate::StatModifier(StatModifierCard::Damage), rarity: RarityTier::Common },
        ]);

        let mut rng = StdRng::seed_from_u64(0);
        let next = step(&state, PlayerAction::PickReward(0), &mut rng);
        #[allow(clippy::float_cmp)] // exact clamp target, not an accumulated computation
        {
            assert_eq!(next.player_hit_chance, 1.0);
        }

        // Must not panic: a hit chance of exactly 1.0 is a valid `gen_bool`
        // probability.
        let mut next_turn_state = staircase_adjacent_state();
        next_turn_state.player_hit_chance = next.player_hit_chance;
        next_turn_state.enemies[0].hp = ENEMY_STARTING_HP;
        let _ = step(&next_turn_state, PlayerAction::Move(Direction::Left), &mut rng);
    }

    #[test]
    fn reward_pick_magnitude_matches_the_documented_table_per_rarity() {
        let cases = [
            (RarityTier::Common, 2, 1, 0.05),
            (RarityTier::Rare, 4, 2, 0.10),
            (RarityTier::SuperRare, 7, 3, 0.15),
            (RarityTier::Legendary, 12, 5, 0.25),
        ];

        for (rarity, expected_hp, expected_damage, expected_hit_chance) in cases {
            let mut state = staircase_adjacent_state();
            state.status = Status::ChoosingReward;
            state.reward_offer = Some([
                RewardCardOffer { card: RewardCardTemplate::StatModifier(StatModifierCard::MaxHp), rarity },
                RewardCardOffer { card: RewardCardTemplate::StatModifier(StatModifierCard::Damage), rarity },
                RewardCardOffer { card: RewardCardTemplate::StatModifier(StatModifierCard::HitChance), rarity },
            ]);

            let mut rng = StdRng::seed_from_u64(0);
            let after_hp = step(&state, PlayerAction::PickReward(0), &mut rng);
            assert_eq!(after_hp.player_max_hp, state.player_max_hp + expected_hp);
            assert_eq!(after_hp.player_hp, state.player_hp + expected_hp);

            let after_damage = step(&state, PlayerAction::PickReward(1), &mut rng);
            assert_eq!(
                after_damage.player_min_damage,
                state.player_min_damage + expected_damage
            );
            assert_eq!(
                after_damage.player_max_damage,
                state.player_max_damage + expected_damage
            );

            let after_hit_chance = step(&state, PlayerAction::PickReward(2), &mut rng);
            #[allow(clippy::float_cmp)] // both sides are sums of exact table constants
            {
                assert_eq!(
                    after_hit_chance.player_hit_chance,
                    state.player_hit_chance + expected_hit_chance
                );
            }
        }
    }

    #[test]
    fn picking_a_reward_clears_the_offer_and_transitions_to_descended() {
        let mut state = staircase_adjacent_state();
        state.status = Status::ChoosingReward;
        state.reward_offer = Some([
            RewardCardOffer { card: RewardCardTemplate::StatModifier(StatModifierCard::MaxHp), rarity: RarityTier::Common },
            RewardCardOffer { card: RewardCardTemplate::StatModifier(StatModifierCard::Damage), rarity: RarityTier::Common },
            RewardCardOffer { card: RewardCardTemplate::StatModifier(StatModifierCard::HitChance), rarity: RarityTier::Common },
        ]);
        let mut rng = StdRng::seed_from_u64(0);
        let next = step(&state, PlayerAction::PickReward(0), &mut rng);
        assert_eq!(next.status, Status::Descended);
        assert!(next.reward_offer.is_none());
    }

    #[test]
    fn stat_modifier_picks_stack_additively_across_multiple_picks() {
        let mut state = staircase_adjacent_state();
        state.status = Status::ChoosingReward;
        state.reward_offer = Some([
            RewardCardOffer {
                card: RewardCardTemplate::StatModifier(StatModifierCard::Damage),
                rarity: RarityTier::Common,
            },
            RewardCardOffer { card: RewardCardTemplate::StatModifier(StatModifierCard::MaxHp), rarity: RarityTier::Common },
            RewardCardOffer {
                card: RewardCardTemplate::StatModifier(StatModifierCard::HitChance),
                rarity: RarityTier::Common,
            },
        ]);
        let mut rng = StdRng::seed_from_u64(0);

        let after_first_pick = step(&state, PlayerAction::PickReward(0), &mut rng);
        assert_eq!(
            after_first_pick.player_min_damage,
            state.player_min_damage + 1
        );

        // Simulate reaching a second staircase with the same offer.
        let mut second_offer_state = after_first_pick;
        second_offer_state.status = Status::ChoosingReward;
        second_offer_state.reward_offer = Some([
            RewardCardOffer {
                card: RewardCardTemplate::StatModifier(StatModifierCard::Damage),
                rarity: RarityTier::Common,
            },
            RewardCardOffer { card: RewardCardTemplate::StatModifier(StatModifierCard::MaxHp), rarity: RarityTier::Common },
            RewardCardOffer {
                card: RewardCardTemplate::StatModifier(StatModifierCard::HitChance),
                rarity: RarityTier::Common,
            },
        ]);
        let after_second_pick = step(&second_offer_state, PlayerAction::PickReward(0), &mut rng);
        assert_eq!(
            after_second_pick.player_min_damage,
            state.player_min_damage + 2,
            "picking the same Stat-Modifier card twice must stack additively"
        );
    }

    #[test]
    fn picking_an_out_of_range_reward_slot_is_a_no_op() {
        let mut state = staircase_adjacent_state();
        state.status = Status::ChoosingReward;
        let offer = [
            RewardCardOffer { card: RewardCardTemplate::StatModifier(StatModifierCard::MaxHp), rarity: RarityTier::Common },
            RewardCardOffer { card: RewardCardTemplate::StatModifier(StatModifierCard::Damage), rarity: RarityTier::Common },
            RewardCardOffer {
                card: RewardCardTemplate::StatModifier(StatModifierCard::HitChance),
                rarity: RarityTier::Common,
            },
        ];
        state.reward_offer = Some(offer);
        let mut rng = StdRng::seed_from_u64(0);
        let next = step(&state, PlayerAction::PickReward(3), &mut rng);
        assert_eq!(next.status, Status::ChoosingReward);
        assert_eq!(next.reward_offer, Some(offer));
        assert_eq!(next.player_hp, state.player_hp);
    }

    #[test]
    fn move_actions_are_a_no_op_while_choosing_a_reward() {
        let mut state = staircase_adjacent_state();
        state.status = Status::ChoosingReward;
        state.reward_offer = Some([
            RewardCardOffer { card: RewardCardTemplate::StatModifier(StatModifierCard::MaxHp), rarity: RarityTier::Common },
            RewardCardOffer { card: RewardCardTemplate::StatModifier(StatModifierCard::Damage), rarity: RarityTier::Common },
            RewardCardOffer {
                card: RewardCardTemplate::StatModifier(StatModifierCard::HitChance),
                rarity: RarityTier::Common,
            },
        ]);
        let mut rng = StdRng::seed_from_u64(0);
        let next = step(&state, PlayerAction::Move(Direction::Left), &mut rng);
        assert_eq!(next.player, state.player);
        assert_eq!(next.status, Status::ChoosingReward);
        assert_eq!(next.reward_offer, state.reward_offer);
    }

    #[test]
    fn reward_state_is_absent_after_a_death_triggered_generate_level() {
        // Simulate a run that picked rewards, then died — a fresh
        // `generate_level` (as `Status::Died` requires for a restart) must
        // not carry any of it forward.
        let state = generate_level(0);
        assert_eq!(state.player_max_hp, PLAYER_STARTING_HP);
        assert_eq!(state.player_min_damage, PLAYER_STARTING_MIN_DAMAGE);
        assert_eq!(state.player_max_damage, PLAYER_STARTING_MAX_DAMAGE);
        #[allow(clippy::float_cmp)] // value is carried through unchanged, not computed
        {
            assert_eq!(state.player_hit_chance, PLAYER_STARTING_HIT_CHANCE);
        }
        assert!(state.reward_offer.is_none());
    }
}
