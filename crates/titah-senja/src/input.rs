//! Bevy-side input glue: translates keys and clicks into the pure
//! `GameState` tower calls. No tower rule lives here — every decision
//! (affordability, path/occupancy rejection, refund math) is made by
//! `game.rs` and this layer only reports what it returned.

use bevy::prelude::*;

use crate::components::{Level, SelectedTowerKind};
use crate::game::TowerKind;
use crate::render::world_to_cell;

/// Advances the simulation by one fixed tick. Runs in `FixedUpdate`, not
/// `Update` — tower damage numbers are calibrated as "damage per tick" at
/// `game::TICK_DURATION_SECS`, so this must not run once per render frame.
/// Uses a plain `ResMut` (no `bypass_change_detection`): unlike tower
/// actions, a tick is never a no-op — at minimum the countdown moves — so
/// unconditional change-marking is correct.
#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
pub fn advance_game_tick(time: Res<Time>, mut level: ResMut<Level>) {
    level.state.advance_tick(time.delta_secs());
}

/// Space bar triggers the next wave early, mirroring `handle_grid_click`'s
/// `bypass_change_detection` pattern: `start_next_wave` can `Err` without
/// mutating state, so we only mark `Level` changed on an actual mutation.
#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
pub fn trigger_wave_early(keys: Res<ButtonInput<KeyCode>>, mut level: ResMut<Level>) {
    if !keys.just_pressed(KeyCode::Space) {
        return;
    }
    let mutated = level
        .bypass_change_detection()
        .state
        .start_next_wave()
        .is_ok();
    if mutated {
        level.set_changed();
    }
}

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

    let Some(cell) = world_to_cell(world, level.state.grid_width, level.state.grid_height) else {
        return;
    };

    let selling = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
    let occupied = level.state.tower_at(cell).is_some();

    // Every rejection leaves `GameState` untouched, so a rejected click needs
    // no undo here — the unchanged grid/HUD *is* the feedback. Surfacing the
    // `TowerActionError` to the player belongs with the real tower panel UI.
    //
    // `bypass_change_detection` matters here: calling any of the three core
    // functions through a plain `&mut` trips `ResMut`'s `DerefMut` and marks
    // `Level` changed even when the call returns `Err` and mutates nothing,
    // which would make `sync_towers`/`sync_hud` rebuild on every no-op click.
    // We mark it changed ourselves, only on an actual mutation.
    let state = &mut level.bypass_change_detection().state;
    let mutated = if selling {
        // Shift+click only makes sense on an existing tower; on an empty
        // cell there is nothing to sell, so it's a no-op rather than
        // falling through to placement.
        occupied && state.sell_tower(cell).is_ok()
    } else if occupied {
        state.upgrade_tower(cell).is_ok()
    } else {
        state.place_tower(cell, selected.kind).is_ok()
    };

    if mutated {
        level.set_changed();
    }
}
