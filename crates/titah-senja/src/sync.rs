use bevy::prelude::*;
use bevy::text::TextBounds;
use bevy::window::WindowResized;

use crate::components::{
    BuildingInfoPanel, BuildingSelectionPanel, EnemyHpBarFill, EnemyId, EnemyRenderPos, EnemySprite,
    GateTile, HoveredBuildOption, Level, MeleeImpact, NyawaRakyatBar, NyawaRakyatBarFill, Projectile,
    ResourceHud, TowerRangeIndicator, TowerSprite, WiraSprite,
};
use crate::game::{TowerKind, tower_stats};
use crate::render::{
    MELEE_IMPACT_MAX_SCALE, MELEE_IMPACT_SIZE, bar_fill_size, cell_to_world, enemy_world_position,
    gate_color, hud_layout, hud_text, nyawa_bar_layout, nyawa_ratio, spawn_enemy_sprite,
    spawn_melee_impact, spawn_projectile, spawn_tower_range_indicator, spawn_tower_sprite,
    update_enemy_hp_bar_fill, window_half_extent,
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

/// Redraws enemy art whenever `GameState` changes. Deliberately *not*
/// `sync_towers`'s despawn-everything-and-respawn pattern for the enemy
/// quads: `Projectile` holds the `Entity` of the enemy it chases
/// (`update_projectiles`), so an enemy's entity has to survive for as long
/// as the enemy does. Instead the quads are diffed by `EnemyId` — moved in
/// place while their id is still in `GameState.enemies`, spawned when a new
/// id appears, despawned when one is gone (which recursively despawns its
/// HP-bar children too). Each surviving enemy's HP-bar fill quad is resized
/// and recolored in place rather than despawned/respawned — since it's a
/// child of the enemy quad, it doesn't need its own position bookkeeping and
/// rides along with `interpolate_enemy_transforms`'s smoothing for free.
///
/// This runs once per 0.5s fixed tick (gated on `level.is_changed()`) and
/// only updates each enemy's [`EnemyRenderPos`] snapshot rather than its
/// `Transform` directly — `interpolate_enemy_transforms` is what actually
/// moves the sprite, every render frame, by blending between the last two
/// snapshots this system recorded.
#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
pub fn sync_enemy_render_state(
    mut commands: Commands,
    level: Res<Level>,
    mut existing: Query<(Entity, &EnemyId, &mut EnemyRenderPos), With<EnemySprite>>,
    mut hp_fills: Query<(&EnemyId, &mut Sprite), With<EnemyHpBarFill>>,
) {
    if !level.is_changed() {
        return;
    }
    let state = &level.state;
    let state_size = (state.grid_width, state.grid_height);

    let mut already_drawn: Vec<u32> = Vec::with_capacity(state.enemies.len());
    for (entity, id, mut render_pos) in &mut existing {
        if let Some(enemy) = state.enemies.iter().find(|enemy| enemy.id == id.0) {
            render_pos.prev = render_pos.curr;
            render_pos.curr = enemy_world_position(enemy, &state.path, state_size);
            already_drawn.push(id.0);
        } else {
            commands.entity(entity).despawn();
        }
    }

    for (id, mut sprite) in &mut hp_fills {
        if let Some(enemy) = state.enemies.iter().find(|enemy| enemy.id == id.0) {
            update_enemy_hp_bar_fill(&mut sprite, enemy);
        }
    }

    for enemy in &state.enemies {
        if !already_drawn.contains(&enemy.id) {
            spawn_enemy_sprite(&mut commands, enemy, &state.path, state_size);
        }
    }
}

/// Glides each enemy quad smoothly between its last two tick-time positions
/// (`EnemyRenderPos`, recorded by `sync_enemy_render_state`), rather than
/// snapping once per 0.5s tick. Runs every `Update` frame — no
/// `is_changed()` gate — and blends using `Time::<Fixed>::overstep_fraction()`,
/// the fraction of the way into the next fixed tick the current render
/// frame falls at.
#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
pub fn interpolate_enemy_transforms(
    fixed_time: Res<Time<Fixed>>,
    mut query: Query<(&EnemyRenderPos, &mut Transform), With<EnemySprite>>,
) {
    let t = fixed_time.overstep_fraction();
    for (render_pos, mut transform) in &mut query {
        transform.translation = render_pos.prev.lerp(render_pos.curr, t);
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

/// Spawns one projectile per ranged shot a tower just fired (one per
/// `tower_attack_targets` entry — a splash archetype like
/// `TowerKind::MenaraLantaka` contributes one entry for its primary target
/// plus one more per enemy caught in its splash radius, each a full shot in
/// its own right), plus a non-moving impact burst per enemy a melee tower
/// or Wira just hit. All three read back state `advance_game_tick` already
/// populated this tick — `tower_attack_targets` and `melee_attack_targets`
/// (`game::GameState::resolve_tower_damage`) and `wira_attack_targets`
/// (`game::GameState::resolve_wira_attack`) — rather than re-deriving a
/// range check here, since a tower's hits depend on its archetype and Wira
/// has a cooldown: either re-derived check could show a projectile for a
/// hit that didn't actually happen. Each spawned [`Projectile`] carries its
/// `TowerAttackTarget`'s damage/poison payload, which `update_projectiles`
/// applies once it actually reaches the target — so unlike the melee/Wira
/// bursts, this system does touch `Level` indirectly, through that later
/// hand-off. Doesn't follow the despawn-everything-and-respawn idiom other
/// sync systems here use — each projectile is an independent, short-lived
/// visual `update_projectiles` retires on its own, not a persistent set
/// rebuilt from `Level`.
#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
pub fn spawn_attack_projectiles(
    mut commands: Commands,
    level: Res<Level>,
    enemies: Query<(Entity, &EnemyId, &Transform)>,
) {
    let state = &level.state;
    // The enemy an attack target id names, as the `Entity` its projectile
    // homes toward plus where it is right now (the projectile's fallback
    // once that entity is gone). A miss means the enemy left the world
    // between the tick and this frame — nothing left to fly at, so no
    // projectile, matching the old behavior of not drawing an unhit target.
    let live_enemy = |id: u32| {
        enemies
            .iter()
            .find(|(_, enemy_id, _)| enemy_id.0 == id)
            .map(|(entity, _, transform)| (entity, transform.translation))
    };

    for target in &state.tower_attack_targets {
        let Some(tower) = state.tower_at(target.origin) else {
            continue;
        };
        let Some((entity, position)) = live_enemy(target.target_id) else {
            continue;
        };
        let origin = cell_to_world(target.origin, state.grid_width, state.grid_height);
        spawn_projectile(
            &mut commands,
            origin,
            position,
            Some(entity),
            target.target_id,
            target.damage,
            target.poison,
            tower.kind,
        );
    }

    // Melee hits (Menara Tombak, Wira) landed instantly and have no travel
    // distance, so they get a burst at the victim instead of a shot.
    for &enemy_id in &state.melee_attack_targets {
        let Some((_, position)) = live_enemy(enemy_id) else {
            continue;
        };
        spawn_melee_impact(&mut commands, position);
    }

    for &enemy_id in &state.wira_attack_targets {
        let Some((_, position)) = live_enemy(enemy_id) else {
            continue;
        };
        spawn_melee_impact(&mut commands, position);
    }
}

/// Steers every in-flight projectile toward its target's *live* position at
/// its own `Projectile::speed` (fixed per shot at spawn time by the firing
/// tower's archetype), decoupled from the `FixedUpdate` tick rate that
/// spawned it (`spawn_attack_projectiles`) so projectiles glide smoothly at
/// whatever frame rate the window renders at. Re-reading the target's
/// `Transform` every frame (rather than lerping toward where it stood when
/// the shot was fired) is what makes a shot visibly curve after an enemy
/// that keeps walking; once the target is gone the shot finishes its arc
/// toward where it last saw it.
///
/// On arrival (or on hitting `max_lifetime`, the safety net for a target
/// that fully outruns its shot), snaps the projectile exactly onto the
/// target's position and applies its damage/poison payload via
/// [`GameState::apply_ranged_hit`] in that same frame, *before* despawning
/// — this is the *only* place a ranged tower's damage actually lands, so it
/// happens exactly when the player sees the shot visually connect. Snapping
/// onto the target rather than just stopping short matters here: a frame's
/// `step` can easily exceed the remaining `distance` (routinely does, at
/// this crate's projectile speeds), so checking "close enough to arrive"
/// without also moving the rest of the way there would apply the hit up to
/// one frame's travel *before* the shot visually reaches the enemy.
///
/// `Without<Projectile>` on the target lookup is what lets Bevy prove the
/// two `Transform` accesses (one mutable, one shared) are disjoint.
#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
pub fn update_projectiles(
    mut commands: Commands,
    mut level: ResMut<Level>,
    time: Res<Time>,
    mut projectiles: Query<(Entity, &mut Projectile, &mut Transform)>,
    enemies: Query<&Transform, (With<EnemyId>, Without<Projectile>)>,
) {
    let dt = time.delta_secs();
    for (entity, mut projectile, mut transform) in &mut projectiles {
        let step = projectile.speed * dt;
        projectile.elapsed += dt;
        match projectile.target_enemy.map(|target| enemies.get(target)) {
            Some(Ok(target)) => projectile.last_known_target = target.translation,
            // The enemy died or reached the gate: stop looking it up and
            // coast to where it was last seen.
            Some(Err(_)) => projectile.target_enemy = None,
            None => {}
        }
        // Chase in the XY plane only — the projectile keeps its own draw
        // order rather than sinking to the enemy layer as it closes in.
        let to_target =
            projectile.last_known_target.with_z(transform.translation.z) - transform.translation;
        let distance = to_target.length();
        if distance <= step || projectile.elapsed >= projectile.max_lifetime {
            transform.translation = projectile.last_known_target.with_z(transform.translation.z);
            level
                .state
                .apply_ranged_hit(projectile.target_id, projectile.damage, projectile.poison);
            commands.entity(entity).despawn();
            continue;
        }
        transform.translation += to_target / distance * step;
    }
}

/// Grows and fades every melee/Wira impact burst in place, despawning it
/// once its `max_lifetime` elapses. Unlike `update_projectiles` there's no
/// target to chase and no arrival check: the hit already landed on the tick
/// that spawned this, so the burst is pure decay. Runs off `Time` rather
/// than the `FixedUpdate` tick, so it animates smoothly at whatever frame
/// rate the window renders at.
#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
pub fn update_melee_impacts(
    mut commands: Commands,
    time: Res<Time>,
    mut impacts: Query<(Entity, &mut MeleeImpact, &mut Sprite)>,
) {
    let dt = time.delta_secs();
    for (entity, mut impact, mut sprite) in &mut impacts {
        impact.elapsed += dt;
        if impact.elapsed >= impact.max_lifetime {
            commands.entity(entity).despawn();
            continue;
        }
        // `max_lifetime` is a positive constant, so this can't divide by
        // zero; the clamp only guards a hand-built component.
        let progress = (impact.elapsed / impact.max_lifetime.max(f32::EPSILON)).clamp(0.0, 1.0);
        sprite.custom_size =
            Some(MELEE_IMPACT_SIZE * (1.0 + (MELEE_IMPACT_MAX_SCALE - 1.0) * progress));
        sprite.color = sprite.color.with_alpha(1.0 - progress);
    }
}
