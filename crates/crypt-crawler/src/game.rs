//! Pure-Rust game-logic seam: no Bevy dependency.
//!
//! `GameState` / `generate_level` / `step` are the single boundary through
//! which Bevy talks to game rules. No rule may live in a Bevy `System` or
//! `Component` — see issue #8 and #9.

use rand::Rng;
use rand::SeedableRng;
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
/// only `generate_level` produces a `Playing` state; death and reaching the
/// staircase both end the run (see issue #12).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Playing,
    Died,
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

#[derive(Debug, Clone)]
pub struct GameState {
    pub width: i32,
    pub height: i32,
    pub tiles: Vec<Tile>,
    pub player: Position,
    pub player_hp: i32,
    pub enemy: Position,
    // Reaching zero means the enemy is defeated.
    pub enemy_hp: i32,
    /// Damage dealt to the player by the turn that produced this state, or 0
    /// when nothing landed. Rendering-only signal: the Bevy layer reads it to
    /// trigger hit feedback, and it is reset at the start of every turn.
    pub player_damage_taken: i32,
    /// Damage dealt to the enemy by the turn that produced this state, or 0
    /// when nothing landed. See `player_damage_taken`.
    pub enemy_damage_taken: i32,
    pub staircase: Position,
    pub status: Status,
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
    // coincide by chance — find the first room center distinct from both
    // the entrance and the staircase, falling back to a grid scan for the
    // pathological case where every room center collides with one of them.
    let enemy = rooms
        .iter()
        .map(|room| room.center())
        .find(|&center| center != entrance && center != staircase)
        .unwrap_or_else(|| find_floor_tile_other_than(&tiles, width, height, entrance, staircase));

    GameState {
        width,
        height,
        tiles,
        player: entrance,
        player_hp: PLAYER_STARTING_HP,
        enemy,
        enemy_hp: ENEMY_STARTING_HP,
        player_damage_taken: 0,
        enemy_damage_taken: 0,
        staircase,
        status: Status::Playing,
    }
}

/// Scans the grid for any floor tile other than `a` and `b`. Used as a
/// fallback for enemy placement when every room center collides with the
/// entrance or staircase.
fn find_floor_tile_other_than(
    tiles: &[Tile],
    width: i32,
    height: i32,
    a: Position,
    b: Position,
) -> Position {
    for y in 0..height {
        for x in 0..width {
            let pos = Position { x, y };
            if pos == a || pos == b {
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
    panic!("generate_level: no floor tile available for enemy placement");
}

/// Rolls a hit-chance check, then a damage-range roll on hit, applying
/// damage to `target_hp`. Applies no damage on a miss. Returns the damage
/// dealt — 0 on a miss.
fn resolve_attack(target_hp: &mut i32, rng: &mut impl Rng) -> i32 {
    if rng.gen_bool(HIT_CHANCE) {
        let damage = rng.gen_range(MIN_DAMAGE..=MAX_DAMAGE);
        *target_hp -= damage;
        damage
    } else {
        0
    }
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

/// Resolves one full turn: the player attempts to move one tile — moving
/// into the (living) enemy's tile bump-attacks it instead of moving — then,
/// if still alive, the enemy takes its turn: it moves one tile toward the
/// player, or bump-attacks the player if that step would land on them.
/// Movement into a wall or out of bounds leaves the mover in place.
///
/// Once the player's HP reaches zero or below, `status` becomes `Died`; if
/// the player reaches the staircase, `status` becomes `Descended`. A
/// same-turn kill takes precedence over descending — permadeath is
/// terminal even if the player reached the stairs before the enemy's
/// counterattack landed. A `state` that has already ended (`status` is not
/// `Playing`) is returned unchanged — a finished run cannot take more turns.
pub fn step(state: &GameState, action: PlayerAction, rng: &mut impl Rng) -> GameState {
    if state.status != Status::Playing {
        let mut unchanged = state.clone();
        unchanged.player_damage_taken = 0;
        unchanged.enemy_damage_taken = 0;
        return unchanged;
    }

    let mut next = state.clone();
    next.player_damage_taken = 0;
    next.enemy_damage_taken = 0;
    let PlayerAction::Move(direction) = action;
    let (dx, dy) = direction.delta();
    let candidate = Position {
        x: state.player.x + dx,
        y: state.player.y + dy,
    };

    if next.enemy_hp > 0 && candidate == next.enemy {
        next.enemy_damage_taken = resolve_attack(&mut next.enemy_hp, rng);
    } else if state.is_walkable(candidate) {
        next.player = candidate;
    }

    if next.enemy_hp > 0 {
        let enemy_move = step_toward(next.enemy, next.player);
        if enemy_move == next.player {
            next.player_damage_taken = resolve_attack(&mut next.player_hp, rng);
        } else if next.is_walkable(enemy_move) {
            next.enemy = enemy_move;
        }
    }

    if next.player_hp <= 0 {
        next.status = Status::Died;
    } else if next.player == next.staircase {
        next.status = Status::Descended;
    }

    next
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
            enemy: Position { x: 3, y: 0 },
            enemy_hp: ENEMY_STARTING_HP,
            player_damage_taken: 0,
            enemy_damage_taken: 0,
            staircase: Position { x: 4, y: 0 },
            status: Status::Playing,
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
            enemy: Position { x: 1, y: 1 },
            enemy_hp: 0,
            player_damage_taken: 0,
            enemy_damage_taken: 0,
            staircase: Position { x: 1, y: 1 },
            status: Status::Playing,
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
            enemy: Position { x: 0, y: 0 },
            enemy_hp: 0,
            player_damage_taken: 0,
            enemy_damage_taken: 0,
            staircase: Position { x: 0, y: 0 },
            status: Status::Playing,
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
            assert_eq!(state.tile_at(state.enemy), Some(Tile::Floor));
            assert!(state.enemy_hp > 0);
            assert_ne!(
                state.enemy, state.player,
                "seed {seed} placed the enemy on the player"
            );
            assert_ne!(
                state.enemy, state.staircase,
                "seed {seed} placed the enemy on the staircase"
            );
        }
    }

    #[test]
    fn step_moves_enemy_one_tile_toward_the_player() {
        let state = corridor_state();
        let mut rng = StdRng::seed_from_u64(0);
        // Move the player away from the enemy so this turn's enemy phase is
        // a plain chase step, not a bump-attack.
        let next = step(&state, PlayerAction::Move(Direction::Left), &mut rng);
        assert_eq!(next.enemy, Position { x: 2, y: 0 });
    }

    #[test]
    fn moving_into_the_enemy_triggers_combat_instead_of_movement() {
        let mut state = corridor_state();
        state.enemy = Position { x: 2, y: 0 }; // adjacent to the player
        let mut rng = StdRng::seed_from_u64(1);
        let next = step(&state, PlayerAction::Move(Direction::Right), &mut rng);
        // The player never occupies the enemy's tile: either the enemy took
        // damage (hit) or it didn't (miss), but the player stayed put.
        assert_eq!(next.player, state.player);
        assert!(next.enemy_hp <= state.enemy_hp);
    }

    #[test]
    fn dead_enemy_does_not_act_or_block_movement() {
        let mut state = corridor_state();
        state.enemy = Position { x: 2, y: 0 }; // adjacent to the player
        state.enemy_hp = 0;
        let mut rng = StdRng::seed_from_u64(0);
        let next = step(&state, PlayerAction::Move(Direction::Right), &mut rng);
        assert_eq!(next.player, Position { x: 2, y: 0 });
        assert_eq!(next.enemy, state.enemy);
        assert_eq!(next.enemy_hp, 0);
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
            next.enemy, state.enemy,
            "enemy must not move onto the player"
        );
        assert!(next.player_hp <= state.player_hp);
    }

    #[test]
    fn combat_resolution_never_damages_on_a_miss_and_stays_within_damage_bounds() {
        for seed in 0..2000u64 {
            let mut rng = StdRng::seed_from_u64(seed);
            let mut hp = 100;
            let damage = resolve_attack(&mut hp, &mut rng);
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
            if resolve_attack(&mut hp, &mut rng) > 0 {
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
        state.enemy = Position { x: 2, y: 0 };

        let (mut player_hits, mut enemy_hits) = (0, 0);
        for seed in 0..1000u64 {
            let mut rng = StdRng::seed_from_u64(seed);
            let next = step(&state, PlayerAction::Move(Direction::Right), &mut rng);
            assert_eq!(
                next.enemy_damage_taken,
                state.enemy_hp - next.enemy_hp,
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
            if next.enemy_damage_taken > 0 {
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
        state.enemy_damage_taken = 2;
        let mut rng = StdRng::seed_from_u64(0);
        let next = step(&state, PlayerAction::Move(Direction::Right), &mut rng);
        assert_eq!(next.player_damage_taken, 0);
        assert_eq!(next.enemy_damage_taken, 0);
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
            enemy: Position { x: 3, y: 0 },
            enemy_hp: ENEMY_STARTING_HP,
            player_damage_taken: 0,
            enemy_damage_taken: 0,
            staircase: Position { x: 0, y: 0 },
            status: Status::Playing,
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

    #[test]
    fn step_sets_descended_when_player_reaches_the_staircase() {
        // Enemy already defeated, so combat is fully bypassed — isolates the
        // staircase transition from any rng-dependent combat outcome.
        let state = GameState {
            width: 3,
            height: 1,
            tiles: vec![Tile::Floor, Tile::Floor, Tile::Staircase],
            player: Position { x: 1, y: 0 },
            player_hp: PLAYER_STARTING_HP,
            enemy: Position { x: 0, y: 0 },
            enemy_hp: 0,
            player_damage_taken: 0,
            enemy_damage_taken: 0,
            staircase: Position { x: 2, y: 0 },
            status: Status::Playing,
        };
        let mut rng = StdRng::seed_from_u64(0);
        let next = step(&state, PlayerAction::Move(Direction::Right), &mut rng);
        assert_eq!(next.player, Position { x: 2, y: 0 });
        assert_eq!(next.status, Status::Descended);
    }

    #[test]
    fn died_takes_precedence_over_descended_in_the_same_turn() {
        // Player steps onto the staircase; a separate, still-living enemy
        // one tile further along then bump-attacks the player on its chase
        // step. When that attack is a killing hit, status must resolve to
        // Died, not Descended, even though the player reached the stairs
        // this same turn.
        let state = GameState {
            width: 4,
            height: 1,
            tiles: vec![Tile::Floor, Tile::Floor, Tile::Staircase, Tile::Floor],
            player: Position { x: 1, y: 0 },
            player_hp: 1,
            enemy: Position { x: 3, y: 0 },
            enemy_hp: ENEMY_STARTING_HP,
            player_damage_taken: 0,
            enemy_damage_taken: 0,
            staircase: Position { x: 2, y: 0 },
            status: Status::Playing,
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
            "a same-turn kill must take precedence over descending"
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
            enemy: Position { x: 2, y: 0 },
            enemy_hp: ENEMY_STARTING_HP,
            player_damage_taken: 0,
            enemy_damage_taken: 0,
            staircase: Position { x: 0, y: 0 },
            status: Status::Died,
        };
        let mut rng = StdRng::seed_from_u64(0);
        let next = step(&state, PlayerAction::Move(Direction::Left), &mut rng);
        assert_eq!(next.player, state.player);
        assert_eq!(next.enemy, state.enemy);
        assert_eq!(next.status, Status::Died);
    }
}
