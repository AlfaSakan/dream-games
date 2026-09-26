//! Pure-Rust game-logic seam: no Bevy dependency.
//!
//! `GameState` / `generate_level` / `step` are the single boundary through
//! which Bevy talks to game rules. No rule may live in a Bevy `System` or
//! `Component` — see issue #8 and #9.

pub const ROOM_WIDTH: i32 = 15;
pub const ROOM_HEIGHT: i32 = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tile {
    Floor,
    Wall,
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
        matches!(self.tile_at(pos), Some(Tile::Floor))
    }
}

/// Returns one static, hand-authored room: a rectangle bounded by walls on
/// all four sides, with the player starting at its center. Procedural
/// generation is issue #2's job.
pub fn generate_level() -> GameState {
    let width = ROOM_WIDTH;
    let height = ROOM_HEIGHT;
    #[allow(clippy::cast_sign_loss)] // width/height are positive constants
    let mut tiles = Vec::with_capacity((width * height) as usize);
    for y in 0..height {
        for x in 0..width {
            let is_border = x == 0 || y == 0 || x == width - 1 || y == height - 1;
            tiles.push(if is_border { Tile::Wall } else { Tile::Floor });
        }
    }

    GameState {
        width,
        height,
        tiles,
        player: Position {
            x: width / 2,
            y: height / 2,
        },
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

    #[test]
    fn generated_level_has_expected_dimensions() {
        let state = generate_level();
        assert_eq!(state.width, ROOM_WIDTH);
        assert_eq!(state.height, ROOM_HEIGHT);
        assert_eq!(state.tiles.len(), (ROOM_WIDTH * ROOM_HEIGHT) as usize);
    }

    #[test]
    fn generated_level_is_bounded_by_walls() {
        let state = generate_level();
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
        let state = generate_level();
        assert_eq!(state.tile_at(state.player), Some(Tile::Floor));
    }

    #[test]
    fn step_moves_player_into_open_floor() {
        let state = generate_level();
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
        let state = generate_level();
        // Walk the player to the eastern wall, then try to walk through it.
        let mut state = state;
        while state.is_walkable(Position {
            x: state.player.x + 1,
            y: state.player.y,
        }) {
            state = step(&state, PlayerAction::Move(Direction::Right));
        }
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
