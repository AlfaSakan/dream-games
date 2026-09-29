use bevy::prelude::*;
use bevy::text::TextBounds;
use bevy::window::WindowResized;

use crate::components::{
    BuildingInfoPanel, BuildingSelectionPanel, EnemySprite, GateTile, HoveredBuildOption, Level,
    NyawaRakyatBar, NyawaRakyatBarFill, Projectile, ResourceHud, TowerRangeIndicator, TowerSprite,
    WiraSprite,
};
use crate::game::{TowerKind, chebyshev_distance, tower_stats};
use crate::render::{
    bar_fill_size, cell_to_world, gate_color, hud_layout, hud_text, nyawa_bar_layout, nyawa_ratio,
    spawn_enemy_sprite, spawn_projectile, spawn_tower_range_indicator, spawn_tower_sprite,
    tower_color, wira_color, window_half_extent,
};

/// Keeps the Emas/Nyawa Rakyat HUD text in sync with `GameState`.
#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
pub fn sync_hud(level: Res<Level>, mut query: Query<&mut Text2d, With<ResourceHud>>) {
    if !level.is_changed() {
        return;
    }
    let Ok(mut text) = query.single_mut() else {
        return;
    };
    text.0 = hud_text(&level.state);
}

/// Keeps the HUD's position and wrap width matched to the window's current
/// size — `sync_hud` only reacts to `Level`/`SelectedTowerKind` changes, so a
/// live window resize needs its own trigger to keep the HUD from drifting
/// outside the new bounds. Bails out immediately on a frame with no resize.
#[allow(clippy::type_complexity)] // disjoint marker-filtered queries, same idiom as screens::reposition_dialog_on_resize
pub fn reposition_hud_on_resize(
    mut resize_events: EventReader<WindowResized>,
    windows: Query<&Window>,
    mut query: Query<(&mut Transform, &mut TextBounds), With<ResourceHud>>,
    mut bar: Query<&mut Transform, (With<NyawaRakyatBar>, Without<ResourceHud>)>,
    mut bar_fill: Query<
        &mut Transform,
        (
            With<NyawaRakyatBarFill>,
            Without<NyawaRakyatBar>,
            Without<ResourceHud>,
        ),
    >,
) {
    if resize_events.read().next().is_none() {
        return;
    }
    let half = window_half_extent(&windows);
    if let Ok((mut transform, mut bounds)) = query.single_mut() {
        let (position, new_bounds) = hud_layout(half);
        transform.translation = position;
        *bounds = new_bounds;
    }
    let (center, fill_origin, _) = nyawa_bar_layout(half);
    if let Ok(mut transform) = bar.single_mut() {
        transform.translation.x = center.x;
        transform.translation.y = center.y;
    }
    if let Ok(mut transform) = bar_fill.single_mut() {
        transform.translation.x = fill_origin.x;
        transform.translation.y = fill_origin.y;
    }
}

/// Recolors the gate cell as Nyawa Rakyat are lost, so the tile the enemies
/// are marching toward visibly reddens. Unlike `sync_towers`/`sync_enemies`
/// there is exactly one gate cell and its geometry never changes, so this
/// updates the sprite in place rather than despawning and respawning it.
#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
pub fn sync_gate_tile(level: Res<Level>, mut query: Query<&mut Sprite, With<GateTile>>) {
    if !level.is_changed() {
        return;
    }
    let Ok(mut sprite) = query.single_mut() else {
        return;
    };
    sprite.color = gate_color(nyawa_ratio(&level.state));
}

/// Keeps the HUD's Nyawa Rakyat bar fill matched to what's left, in place
/// for the same reason as `sync_gate_tile`.
#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
pub fn sync_nyawa_bar(
    level: Res<Level>,
    windows: Query<&Window>,
    mut query: Query<&mut Sprite, With<NyawaRakyatBarFill>>,
) {
    if !level.is_changed() {
        return;
    }
    let Ok(mut sprite) = query.single_mut() else {
        return;
    };
    let (_, _, size) = nyawa_bar_layout(window_half_extent(&windows));
    let ratio = nyawa_ratio(&level.state);
    sprite.color = gate_color(ratio);
    sprite.custom_size = Some(bar_fill_size(size, ratio));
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

/// Shows the range a tower reaches: the fixed range of the tower currently
/// focused in `BuildingInfoPanel`, or — while no tower is focused — a
/// preview of whichever archetype is hovered in `BuildingSelectionPanel`
/// (defaulting to `MenaraTombak` before the player hovers either button), so
/// range is visible both after and before a tower is built. The two panels
/// are mutually exclusive (see `BuildingInfoPanel`'s doc comment), so at
/// most one branch below ever fires. Follows `sync_towers`'s
/// despawn-everything-and-respawn idiom: at most a handful of overlay quads
/// exist at once. Unlike the panels themselves, this needs no resize
/// handling — cell positions are grid-relative, not window-relative (see
/// `render::cell_to_world`).
#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
pub fn sync_tower_range_indicator(
    mut commands: Commands,
    info_panel: Res<BuildingInfoPanel>,
    selection_panel: Res<BuildingSelectionPanel>,
    hovered: Res<HoveredBuildOption>,
    level: Res<Level>,
    existing: Query<Entity, With<TowerRangeIndicator>>,
) {
    if !info_panel.is_changed()
        && !selection_panel.is_changed()
        && !hovered.is_changed()
        && !level.is_changed()
    {
        return;
    }
    for entity in &existing {
        commands.entity(entity).despawn();
    }
    let state = &level.state;
    if let Some(cell) = info_panel.0 {
        if let Some(tower) = state.tower_at(cell) {
            let range = tower_stats(tower.kind, tower.tier).range;
            spawn_tower_range_indicator(&mut commands, cell, range, state.grid_width, state.grid_height);
        }
        return;
    }
    if let Some(cell) = selection_panel.0 {
        let kind = hovered.0.unwrap_or(TowerKind::MenaraTombak);
        let range = tower_stats(kind, 1).range;
        spawn_tower_range_indicator(&mut commands, cell, range, state.grid_width, state.grid_height);
    }
}

/// Spawns one visual projectile per (tower, enemy) pair currently in range,
/// right after `advance_game_tick` applies that same range check as instant
/// damage (`game::resolve_tower_damage`), plus one projectile per enemy Wira
/// just hit. Towers have no cooldown or single-target lock, so "in range
/// this tick" and "just hit this tick" are exactly the same set — this
/// re-reads the post-tick state to decide what to show rather than
/// duplicating or guessing at combat rules. Wira, unlike towers, does have a
/// cooldown (`game::GameState::resolve_wira_attack`), so a re-derived range
/// check could show a projectile on a tick his cooldown actually blocked the
/// hit — his branch instead reads `wira_attack_targets`, which
/// `resolve_wira_attack` already populated with exactly who was hit this
/// tick. Purely cosmetic: it never touches `Level`, so it can't affect
/// damage timing or balance. Doesn't follow the despawn-everything-and-respawn
/// idiom other sync systems here use — each projectile is an independent,
/// short-lived visual `update_projectiles` retires on its own, not a
/// persistent set rebuilt from `Level`.
#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
pub fn spawn_attack_projectiles(mut commands: Commands, level: Res<Level>) {
    let state = &level.state;
    for tower in &state.towers {
        let combat_stats = tower_stats(tower.kind, tower.tier);
        let range = i32::try_from(combat_stats.range).unwrap_or(i32::MAX);
        let origin = cell_to_world(tower.position, state.grid_width, state.grid_height);
        let color = tower_color(tower.kind);
        for enemy in &state.enemies {
            if chebyshev_distance(tower.position, enemy.position) <= range {
                let target = cell_to_world(enemy.position, state.grid_width, state.grid_height);
                spawn_projectile(&mut commands, origin, target, color);
            }
        }
    }

    let wira_origin = cell_to_world(state.wira.position, state.grid_width, state.grid_height);
    for &target_cell in &state.wira_attack_targets {
        let target = cell_to_world(target_cell, state.grid_width, state.grid_height);
        spawn_projectile(&mut commands, wira_origin, target, wira_color());
    }
}

/// Advances every in-flight projectile toward its target and despawns it on
/// arrival — pure visual animation, decoupled from the `FixedUpdate` tick
/// rate that spawned it (`spawn_attack_projectiles`), so projectiles glide
/// smoothly at whatever frame rate the window renders at.
#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
pub fn update_projectiles(
    mut commands: Commands,
    time: Res<Time>,
    mut query: Query<(Entity, &mut Projectile, &mut Transform)>,
) {
    for (entity, mut projectile, mut transform) in &mut query {
        projectile.elapsed += time.delta_secs();
        let t = (projectile.elapsed / projectile.duration).clamp(0.0, 1.0);
        transform.translation = projectile.origin.lerp(projectile.target, t);
        if t >= 1.0 {
            commands.entity(entity).despawn();
        }
    }
}
