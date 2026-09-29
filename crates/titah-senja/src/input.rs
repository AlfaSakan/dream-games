//! Bevy-side input glue: translates keys and clicks into the pure
//! `GameState` tower calls. No tower rule lives here — every decision
//! (affordability, path/occupancy rejection, refund math) is made by
//! `game.rs` and this layer only reports what it returned.

use bevy::prelude::*;

use crate::components::{BuildingInfoPanel, BuildingSelectionPanel, Level, WiraSelected};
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

/// `W` selects Wira for a move (the next left click on an open cell will
/// relocate him); pressing it again cancels the selection. A minimal
/// stand-in for clicking-and-dragging a unit icon.
#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
pub fn select_wira(keys: Res<ButtonInput<KeyCode>>, mut selected: ResMut<WiraSelected>) {
    if keys.just_pressed(KeyCode::KeyW) {
        selected.0 = !selected.0;
    }
}

/// `OnEnter(AppState::Playing)`: clears any leftover "Wira selected for a
/// move" flag from a previous playthrough (retry, or a different level),
/// so the first click in a fresh level can't be silently swallowed as a
/// move command left over from before the screen transition.
pub fn reset_wira_selection(mut selected: ResMut<WiraSelected>) {
    selected.0 = false;
}

/// `OnEnter(AppState::Playing)`: closes any building info panel left open
/// when the previous playthrough ended, so a fresh level doesn't start with
/// a panel describing a tower that no longer exists (and doesn't swallow the
/// first grid click through `handle_grid_click`'s panel guard).
pub fn reset_building_info_panel(mut panel: ResMut<BuildingInfoPanel>) {
    panel.0 = None;
}

/// `OnEnter(AppState::Playing)`: closes any build-selection panel left open
/// when the previous playthrough ended, mirroring
/// `reset_building_info_panel`'s reasoning — a fresh level shouldn't start
/// with a stale panel eating the first grid click.
pub fn reset_build_selection_panel(mut panel: ResMut<BuildingSelectionPanel>) {
    panel.0 = None;
}

/// `F` triggers Wira's active skill at his current position, mirroring
/// `trigger_wave_early`'s `bypass_change_detection` pattern: `use_wira_skill`
/// can `Err` (while on cooldown) without mutating state, so `Level` is only
/// marked changed on an actual use.
#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
pub fn trigger_wira_skill(keys: Res<ButtonInput<KeyCode>>, mut level: ResMut<Level>) {
    if !keys.just_pressed(KeyCode::KeyF) {
        return;
    }
    let mutated = level
        .bypass_change_detection()
        .state
        .use_wira_skill()
        .is_ok();
    if mutated {
        level.set_changed();
    }
}

/// Left click on an empty, buildable cell opens the build-selection panel
/// (see `screens::handle_build_selection_click`, which owns the actual
/// `place_tower` call once an archetype is picked), left click on an
/// existing tower opens its info panel (see
/// `screens::handle_building_info_click`, which owns the upgrade/sell
/// themselves), and shift + left click sells it directly — unless Wira is
/// currently selected (via `select_wira`) or the click lands on Wira's own
/// cell, in which case it moves or selects him instead (see the Wira
/// branches below, which take precedence over tower actions).
#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
#[allow(clippy::too_many_arguments)] // Bevy systems take one param per resource/query, not a struct
pub fn handle_grid_click(
    buttons: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    windows: Query<&Window>,
    cameras: Query<(&Camera, &GlobalTransform)>,
    mut wira_selected: ResMut<WiraSelected>,
    mut panel: ResMut<BuildingInfoPanel>,
    mut selection_panel: ResMut<BuildingSelectionPanel>,
    mut level: ResMut<Level>,
) {
    if !buttons.just_pressed(MouseButton::Left) {
        return;
    }
    // While either building panel is open it owns every click:
    // `handle_building_info_click`/`handle_build_selection_click` (which run
    // first) have already routed this one to a panel button or to closing
    // the panel, so letting it fall through here would also place/sell a
    // tower under the panel. The two panels share the same bottom band and
    // are kept mutually exclusive by construction (see `BuildingInfoPanel`'s
    // doc comment), so at most one of these is ever `Some` at a time.
    if panel.0.is_some() || selection_panel.0.is_some() {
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

    // Wira interactions take precedence over tower actions on the same
    // click: a click while Wira is selected always means "move him here"
    // (success or rejection consumes the selection either way, so a
    // misclick doesn't get silently stuck in "selected" mode forever); a
    // click on Wira's own cell while not selected means "select him"
    // instead of falling through to tower placement/upgrade on that cell.
    if wira_selected.0 {
        let moved = level
            .bypass_change_detection()
            .state
            .move_wira(cell)
            .is_ok();
        if moved {
            level.set_changed();
        }
        wira_selected.0 = false;
        return;
    }
    if cell == level.state.wira.position {
        wira_selected.0 = true;
        return;
    }

    let selling = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
    let occupied = level.state.tower_at(cell).is_some();

    // A plain click on a tower opens its info panel instead of upgrading it
    // outright — the upgrade is one button press further in, inside the
    // panel. Opening a panel is pure UI state, so `Level` stays unchanged.
    if occupied && !selling {
        panel.0 = Some(cell);
        return;
    }

    // Every rejection leaves `GameState` untouched, so a rejected click needs
    // no undo here — the unchanged grid/HUD *is* the feedback.
    //
    // `bypass_change_detection` matters here: calling `sell_tower` through a
    // plain `&mut` trips `ResMut`'s `DerefMut` and marks `Level` changed even
    // when the call returns `Err` and mutates nothing, which would make
    // `sync_towers`/`sync_hud` rebuild on every no-op click. We mark it
    // changed ourselves, only on an actual mutation.
    if selling {
        // Shift+click only makes sense on an existing tower; on an empty
        // cell there is nothing to sell, so it's a no-op rather than
        // falling through to opening the build panel.
        let mutated = occupied && level.bypass_change_detection().state.sell_tower(cell).is_ok();
        if mutated {
            level.set_changed();
        }
        return;
    }

    // A left click on an empty, buildable cell opens the build-selection
    // panel instead of placing a tower outright —
    // `screens::handle_build_selection_click` performs the actual
    // `place_tower` once the player picks an archetype, then auto-focuses
    // the result by opening `BuildingInfoPanel` on the same click. Opening a
    // panel is pure UI state, so `Level` stays unchanged. A path cell is
    // excluded here (rather than left to `place_tower`'s own rejection) so
    // clicking one doesn't pop up a panel offering an archetype that can
    // never actually be placed there.
    if !level.state.is_path_cell(cell) {
        selection_panel.0 = Some(cell);
    }
}
