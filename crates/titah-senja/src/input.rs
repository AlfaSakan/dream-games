//! Bevy-side input glue: translates keys and clicks into the pure
//! `GameState` tower calls. No tower rule lives here — every decision
//! (affordability, path/occupancy rejection, refund math) is made by
//! `game.rs` and this layer only reports what it returned.

use bevy::prelude::*;

use crate::components::{Level, SelectedTowerKind};
use crate::game::TowerKind;
use crate::render::world_to_cell;

/// Number keys pick which Tower Archetype the next click places. A minimal
/// stand-in for the real tower panel UI, which is a later ticket.
#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
pub fn select_tower_kind(keys: Res<ButtonInput<KeyCode>>, mut selected: ResMut<SelectedTowerKind>) {
    if keys.just_pressed(KeyCode::Digit1) {
        selected.kind = TowerKind::MenaraTombak;
    } else if keys.just_pressed(KeyCode::Digit2) {
        selected.kind = TowerKind::MenaraPemanah;
    }
}

/// Left click on an empty cell places the selected archetype, left click on
/// an existing tower upgrades it, and shift + left click sells it.
#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
pub fn handle_grid_click(
    buttons: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    windows: Query<&Window>,
    cameras: Query<(&Camera, &GlobalTransform)>,
    selected: Res<SelectedTowerKind>,
    mut level: ResMut<Level>,
) {
    if !buttons.just_pressed(MouseButton::Left) {
        return;
    }
    let Ok(window) = windows.single() else {
        return;
    };
    let Some(cursor) = window.cursor_position() else {
        return;
    };
    let Ok((camera, camera_transform)) = cameras.single() else {
        return;
    };
    let Ok(world) = camera.viewport_to_world_2d(camera_transform, cursor) else {
        return;
    };

    let state = &mut level.state;
    let Some(cell) = world_to_cell(world, state.grid_width, state.grid_height) else {
        return;
    };

    let selling = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);

    // Every rejection leaves `GameState` untouched, so a rejected click needs
    // no undo here — the unchanged grid/HUD *is* the feedback. Surfacing the
    // `TowerActionError` to the player belongs with the real tower panel UI.
    if state.tower_at(cell).is_none() {
        let _ = state.place_tower(cell, selected.kind);
    } else if selling {
        let _ = state.sell_tower(cell);
    } else {
        let _ = state.upgrade_tower(cell);
    }
}
