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

/// A tower placed on the grid. Only a position exists at this stage; tower
/// kind and upgrade tier are added by the placement/upgrade ticket (#34).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlacedTower {
    pub position: GridPosition,
}

/// An enemy walking the fixed path. Only position and HP exist at this
/// stage; archetype and movement/combat resolution are added by the enemy
/// wave ticket (#36).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EnemyUnit {
    pub position: GridPosition,
    pub hp: i32,
}

/// Wira's state as the map's hero unit (ADR-0004) — a movable position and
/// his active skill's cooldown. Skill effects/use are added by #39.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WiraState {
    pub position: GridPosition,
    pub skill_cooldown: u32,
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
    pub wira: WiraState,
    pub wave_index: u32,
    pub wave_timer: f32,
    pub emas: u32,
    pub nyawa_rakyat: u32,
}

impl GameState {
    pub(crate) fn is_path_cell(&self, position: GridPosition) -> bool {
        self.path.contains(&position)
    }
}

/// Babak I level 1's grid and fixed path: a single-bend path entering the
/// left edge, crossing the grid, then bending down to the bottom edge. Level
/// geometry is placeholder data for this scaffolding ticket (#32) — real
/// Babak I level authoring is out of scope here.
pub fn babak_1_level_1() -> GameState {
    let mut path = Vec::new();
    for x in 0..=7 {
        path.push(GridPosition { x, y: 4 });
    }
    for y in 5..=7 {
        path.push(GridPosition { x: 7, y });
    }

    GameState {
        grid_width: 12,
        grid_height: 8,
        path,
        towers: Vec::new(),
        enemies: Vec::new(),
        wira: WiraState {
            position: GridPosition { x: 0, y: 4 },
            skill_cooldown: 0,
        },
        wave_index: 0,
        wave_timer: 0.0,
        emas: 100,
        nyawa_rakyat: 20,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A minimal fixture: a 3x3 grid with a straight 3-cell path, mirroring
    /// `crypt-crawler::combat_tests`'s hand-built minimal-state style rather
    /// than exercising `babak_1_level_1`'s full layout.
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
            wira: WiraState {
                position: GridPosition { x: 0, y: 1 },
                skill_cooldown: 0,
            },
            wave_index: 0,
            wave_timer: 0.0,
            emas: 10,
            nyawa_rakyat: 5,
        }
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
    fn babak_1_level_1_path_runs_from_left_edge_to_bottom_edge() {
        let state = babak_1_level_1();
        assert_eq!(state.path.first(), Some(&GridPosition { x: 0, y: 4 }));
        assert_eq!(state.path.last(), Some(&GridPosition { x: 7, y: 7 }));
        assert!(state.towers.is_empty());
        assert!(state.enemies.is_empty());
    }

    #[test]
    fn babak_1_level_1_wira_starts_at_the_path_spawn() {
        let state = babak_1_level_1();
        assert_eq!(state.wira.position, state.path[0]);
        assert_eq!(state.wira.skill_cooldown, 0);
    }
}
