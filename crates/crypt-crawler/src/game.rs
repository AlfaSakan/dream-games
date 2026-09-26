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
    // Not yet read by the Bevy shell — reaching it isn't wired to anything
    // this ticket covers, but it's already the tile that renders as `>` and
    // is exercised by the connectivity tests below.
    #[allow(dead_code)]
    pub staircase: Position,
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

    GameState {
        width,
        height,
        tiles,
        player: entrance,
        staircase,
    }
}

/// Resolves one turn: for this ticket, that's just the player attempting to
/// move one tile. Movement into a wall or out of bounds leaves the player in
/// place.
pub fn step(state: &GameState, action: PlayerAction) -> GameState {
    let mut next = state.clone();
    let PlayerAction::Move(direction) = action;
    let (dx, dy) = direction.delta();
    let candidate = Position {
        x: state.player.x + dx,
        y: state.player.y + dy,
    };
    if state.is_walkable(candidate) {
        next.player = candidate;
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

    #[test]
    fn step_moves_player_into_open_floor() {
        let state = generate_level(0);
        let start = state.player;
        let next = step(&state, PlayerAction::Move(Direction::Right));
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
            staircase: Position { x: 1, y: 1 },
        };
        let before = state.player;
        let after = step(&state, PlayerAction::Move(Direction::Right));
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
            staircase: Position { x: 0, y: 0 },
        };
        for direction in [
            Direction::Up,
            Direction::Down,
            Direction::Left,
            Direction::Right,
        ] {
            let after = step(&state, PlayerAction::Move(direction));
            assert_eq!(after.player, state.player);
        }
    }
}
