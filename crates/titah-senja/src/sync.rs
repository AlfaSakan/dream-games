use bevy::prelude::*;

use crate::components::{Level, ResourceHud, SelectedTowerKind, TowerSprite};
use crate::render::{hud_text, spawn_tower_sprite};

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
    text.0 = hud_text(level.state.emas, level.state.nyawa_rakyat, selected.kind);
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
