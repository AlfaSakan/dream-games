use bevy::prelude::*;
use bevy::text::TextBounds;
use bevy::window::WindowResized;

use crate::components::{
    EnemySprite, Level, ResourceHud, SelectedTowerKind, TowerSprite, WiraSprite,
};
use crate::render::{
    cell_to_world, hud_layout, hud_text, spawn_enemy_sprite, spawn_tower_sprite, window_half_extent,
};

/// Keeps the Emas/Nyawa Rakyat HUD text in sync with `GameState`, and with
/// which Tower Archetype is currently selected for placement.
#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
pub fn sync_hud(
    level: Res<Level>,
    selected: Res<SelectedTowerKind>,
    mut query: Query<&mut Text2d, With<ResourceHud>>,
) {
    if !level.is_changed() && !selected.is_changed() {
        return;
    }
    let Ok(mut text) = query.single_mut() else {
        return;
    };
    text.0 = hud_text(&level.state, selected.kind);
}

/// Keeps the HUD's position and wrap width matched to the window's current
/// size — `sync_hud` only reacts to `Level`/`SelectedTowerKind` changes, so a
/// live window resize needs its own trigger to keep the HUD from drifting
/// outside the new bounds. Bails out immediately on a frame with no resize.
pub fn reposition_hud_on_resize(
    mut resize_events: EventReader<WindowResized>,
    windows: Query<&Window>,
    mut query: Query<(&mut Transform, &mut TextBounds), With<ResourceHud>>,
) {
    if resize_events.read().next().is_none() {
        return;
    }
    let Ok((mut transform, mut bounds)) = query.single_mut() else {
        return;
    };
    let (position, new_bounds) = hud_layout(window_half_extent(&windows));
    transform.translation = position;
    *bounds = new_bounds;
}

/// Redraws the tower sprites whenever `GameState.towers` changes. Placement,
/// upgrade, and sell all change the sprite set or a sprite's tier size, so
/// the whole (small, at most one-per-cell) set is rebuilt rather than
/// diffed — towers only change on a player click, never per frame.
#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
pub fn sync_towers(
    mut commands: Commands,
    level: Res<Level>,
    existing: Query<Entity, With<TowerSprite>>,
) {
    if !level.is_changed() {
        return;
    }
    for entity in &existing {
        commands.entity(entity).despawn();
    }
    let state = &level.state;
    for tower in &state.towers {
        spawn_tower_sprite(&mut commands, tower, (state.grid_width, state.grid_height));
    }
}

/// Redraws enemy sprites whenever `GameState` changes. Reuses
/// `sync_towers`'s despawn-everything-and-respawn pattern: `advance_tick`
/// is driven at the fixed `TICK_DURATION_SECS` (0.5s) rate rather than
/// every render frame, so this runs at most twice a second (plus on player
/// actions) — the same order of magnitude `sync_towers` already accepts,
/// not a per-frame cost.
#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
pub fn sync_enemies(
    mut commands: Commands,
    level: Res<Level>,
    existing: Query<Entity, With<EnemySprite>>,
) {
    if !level.is_changed() {
        return;
    }
    for entity in &existing {
        commands.entity(entity).despawn();
    }
    let state = &level.state;
    for enemy in &state.enemies {
        spawn_enemy_sprite(
            &mut commands,
            enemy,
            &state.path,
            (state.grid_width, state.grid_height),
        );
    }
}

/// Repositions the (single, always-present) Wira sprite whenever
/// `GameState.wira.position` changes. Unlike `sync_towers`/`sync_enemies`,
/// this doesn't despawn/respawn: there is always exactly one Wira sprite,
/// so moving its `Transform` in place is simpler and avoids flicker.
#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
pub fn sync_wira(level: Res<Level>, mut query: Query<&mut Transform, With<WiraSprite>>) {
    if !level.is_changed() {
        return;
    }
    let Ok(mut transform) = query.single_mut() else {
        return;
    };
    let state = &level.state;
    let translation = cell_to_world(state.wira.position, state.grid_width, state.grid_height);
    transform.translation.x = translation.x;
    transform.translation.y = translation.y;
}
