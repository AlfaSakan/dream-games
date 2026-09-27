use rand::Rng;
use rand::SeedableRng;
use rand::rngs::StdRng;

use crate::game::{
    ENEMY_CAP, Enemy, EnemyArchetype, GRID_HEIGHT, GRID_WIDTH, GameState,
    PLAYER_STARTING_HIT_CHANCE, PLAYER_STARTING_HP, PLAYER_STARTING_MAX_DAMAGE,
    PLAYER_STARTING_MIN_DAMAGE, Position, STARTING_DEPTH, Status, Tile,
};
use crate::rewards::OwnedSkill;

const MIN_ROOMS: usize = 5;

const MAX_ROOMS: usize = 9;

const MIN_ROOM_SIZE: i32 = 4;

const MAX_ROOM_SIZE: i32 = 8;

/// Enemy max HP gained per depth level beyond `STARTING_DEPTH`.
const ENEMY_HP_PER_DEPTH: i32 = 2;

/// Number of enemies to place at a given depth, capped at `ENEMY_CAP`.
/// Reproduces today's single-enemy behavior at `STARTING_DEPTH`.
fn enemy_count_for_depth(depth: u32) -> usize {
    (1 + (depth.saturating_sub(1) / 2) as usize).min(ENEMY_CAP)
}

/// Max HP for an enemy of `archetype` placed at a given depth: the
/// archetype's own baseline plus the same per-depth ramp every enemy used to
/// get. A `Crawler` at `STARTING_DEPTH` still reproduces `ENEMY_STARTING_HP`.
#[allow(clippy::cast_possible_wrap)] // depth is a small counter, far below i32::MAX
fn enemy_max_hp_for_depth(archetype: EnemyArchetype, depth: u32) -> i32 {
    archetype.base_max_hp() + (depth.saturating_sub(1) as i32) * ENEMY_HP_PER_DEPTH
}

/// The archetypes that can appear at `depth`, shallow-to-deep. Never empty:
/// `Skulker` and `Crawler` unlock at `STARTING_DEPTH`.
fn unlocked_archetypes(depth: u32) -> Vec<EnemyArchetype> {
    EnemyArchetype::ALL
        .into_iter()
        .filter(|archetype| depth >= archetype.unlock_depth())
        .collect()
}

/// Picks one archetype for a spawn slot at `depth`, weighted by how recently
/// each unlocked one became available: the n-th shallowest unlocked archetype
/// gets weight n, so the newest unlock is always the most likely and the
/// weakest the least, while nothing is ever fully excluded. Deliberately the
/// simplest curve that satisfies "shallow favours Skulker/Crawler, deep
/// favours Brute/Warlord" — a sharper bias would turn each unlock depth into a
/// cliff where the previous tier vanishes.
#[allow(clippy::cast_possible_truncation)] // at most EnemyArchetype::ALL.len() (5) entries
fn pick_archetype(depth: u32, rng: &mut impl Rng) -> EnemyArchetype {
    let unlocked = unlocked_archetypes(depth);
    let total_weight: u32 = (1..=unlocked.len() as u32).sum();
    let mut roll = rng.gen_range(0..total_weight);
    for (i, archetype) in unlocked.iter().enumerate() {
        let weight = i as u32 + 1;
        if roll < weight {
            return *archetype;
        }
        roll -= weight;
    }
    // Unreachable: the weights sum to exactly `total_weight`, which bounds the
    // roll — but falling back to the deepest unlock beats an outright panic.
    *unlocked.last().expect("at least one archetype is unlocked")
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
        .map(|position| {
            let archetype = pick_archetype(depth, &mut rng);
            let max_hp = enemy_max_hp_for_depth(archetype, depth);
            Enemy {
                position,
                hp: max_hp,
                max_hp,
                damage_taken: 0,
                archetype,
                ranged_cooldown: 0,
            }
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
        ranged_attack_target: None,
        dash_trail: None,
        player_healed: 0,
        thorns_triggered: Vec::new(),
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::combat::Direction;
    use crate::rewards::{OwnedSkill, RarityTier, SkillCard};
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
    fn generate_level_starts_at_depth_one() {
        assert_eq!(generate_level(0).depth, STARTING_DEPTH);
    }

    #[test]
    fn generate_level_places_exactly_one_enemy_at_depth_one() {
        let state = generate_level(0);
        assert_eq!(state.enemies.len(), 1);
        assert_eq!(
            state.enemies[0].max_hp,
            state.enemies[0].archetype.base_max_hp()
        );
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
    fn enemy_count_scales_with_depth_and_is_capped() {
        let mut previous = enemy_count_for_depth(1);
        assert_eq!(previous, 1);
        for depth in 2..=20u32 {
            let count = enemy_count_for_depth(depth);
            assert!(
                count >= previous,
                "enemy count should never decrease with depth"
            );
            assert!(count <= ENEMY_CAP, "enemy count must respect ENEMY_CAP");
            previous = count;
        }
        assert_eq!(enemy_count_for_depth(20), ENEMY_CAP);
    }

    #[test]
    fn enemy_hp_scales_with_depth() {
        for depth in [1u32, 2, 3, 5, 10] {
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
                    let expected = enemy_max_hp_for_depth(enemy.archetype, depth);
                    assert_eq!(enemy.max_hp, expected);
                    assert_eq!(enemy.hp, expected);
                    assert!(
                        expected > enemy.archetype.base_max_hp() || depth == STARTING_DEPTH,
                        "depth should add HP on top of the archetype baseline"
                    );
                }
            }
        }
    }

    #[test]
    fn archetypes_unlock_only_at_or_below_their_unlock_depth() {
        for depth in 1..=25u32 {
            let unlocked = unlocked_archetypes(depth);
            assert!(!unlocked.is_empty(), "depth {depth} unlocked nothing");
            for archetype in EnemyArchetype::ALL {
                assert_eq!(
                    unlocked.contains(&archetype),
                    depth >= archetype.unlock_depth(),
                    "depth {depth} disagrees about {archetype:?}"
                );
            }
        }
    }

    #[test]
    fn generated_levels_never_spawn_an_archetype_locked_at_that_depth() {
        for depth in 1..=20u32 {
            for seed in 0..60u64 {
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
                assert!(state.enemies.len() <= ENEMY_CAP);
                for enemy in &state.enemies {
                    assert!(
                        depth >= enemy.archetype.unlock_depth(),
                        "depth {depth} seed {seed} spawned a {:?}, unlocked only at depth {}",
                        enemy.archetype,
                        enemy.archetype.unlock_depth()
                    );
                }
            }
        }
    }

    /// Depth 1 can only ever roll the two shallowest archetypes, and the
    /// weighting must favour the deeper of them.
    #[test]
    fn shallow_depths_favour_crawlers_over_skulkers() {
        let (mut skulkers, mut crawlers) = (0, 0);
        for seed in 0..400u64 {
            for enemy in &generate_level(seed).enemies {
                match enemy.archetype {
                    EnemyArchetype::Skulker => skulkers += 1,
                    EnemyArchetype::Crawler => crawlers += 1,
                    other => panic!("depth 1 spawned a {other:?}"),
                }
            }
        }
        assert!(skulkers > 0, "Skulkers should still appear at depth 1");
        assert!(
            crawlers > skulkers,
            "depth 1 should favour Crawlers ({crawlers}) over Skulkers ({skulkers})"
        );
    }

    /// Once everything is unlocked, the weighting should tip the other way.
    #[test]
    fn deep_depths_favour_warlords_over_skulkers() {
        let (mut skulkers, mut warlords) = (0, 0);
        for seed in 0..400u64 {
            let state = generate_next_level(
                seed,
                20,
                PLAYER_STARTING_HP,
                PLAYER_STARTING_HP,
                PLAYER_STARTING_MIN_DAMAGE,
                PLAYER_STARTING_MAX_DAMAGE,
                PLAYER_STARTING_HIT_CHANCE,
                Vec::new(),
            );
            for enemy in &state.enemies {
                match enemy.archetype {
                    EnemyArchetype::Skulker => skulkers += 1,
                    EnemyArchetype::Warlord => warlords += 1,
                    _ => {}
                }
            }
        }
        assert!(skulkers > 0, "weak archetypes should never vanish outright");
        assert!(
            warlords > skulkers,
            "depth 20 should favour Warlords ({warlords}) over Skulkers ({skulkers})"
        );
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
        assert_eq!(
            next.active_skill_cooldowns,
            vec![(SkillCard::RangedAttack, 0)]
        );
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
