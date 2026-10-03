use bevy::color::Mix;
use bevy::prelude::*;
use bevy::sprite::Anchor;

use super::hud::nyawa_ratio;
use super::layout::{CELL_GAP, TILE_SIZE, bar_fill_origin, bar_fill_size, cell_to_world};
use super::style::{
    BAR_BACKGROUND_COLOR, BUILDABLE_COLOR, ENEMY_HP_BAR_GAP, ENEMY_HP_BAR_SIZE, ENEMY_HP_BAR_Z,
    ENEMY_SIZE, ENEMY_Z, HP_BAR_EMPTY_COLOR, HP_BAR_FULL_COLOR, MELEE_IMPACT_COLOR,
    MELEE_IMPACT_MAX_LIFETIME_SECS, MELEE_IMPACT_SIZE, MELEE_IMPACT_Z, PATH_COLOR,
    PROJECTILE_MAX_LIFETIME_SECS, PROJECTILE_SIZE, PROJECTILE_Z, TOWER_RANGE_INDICATOR_COLOR,
    TOWER_RANGE_INDICATOR_Z, TOWER_Z, WIRA_COLOR, WIRA_Z, enemy_color, gate_color,
    projectile_speed, tower_color,
};
use crate::components::{
    EnemyHpBar, EnemyHpBarFill, EnemyId, EnemyRenderPos, EnemySprite, GateTile, GridTile, Level,
    MeleeImpact, PlayingUi, Projectile, ProjectileSprite, TowerRangeIndicator, TowerSprite,
    WiraSprite,
};
use crate::game::{EnemyUnit, GridPosition, MAX_TOWER_TIER, PlacedTower, PoisonStatus, TowerKind};

/// Placeholder tower art: a colored quad per archetype that grows with the
/// tower's tier, in the same solid-`Sprite` idiom as the grid cells.
pub(crate) fn spawn_tower_sprite(
    commands: &mut Commands,
    tower: &PlacedTower,
    state_size: (i32, i32),
) {
    let (grid_width, grid_height) = state_size;
    let tier_scale = 0.4 + 0.2 * f32::from(tower.tier.min(MAX_TOWER_TIER));
    let mut translation = cell_to_world(tower.position, grid_width, grid_height);
    translation.z = TOWER_Z;
    commands.spawn((
        Sprite {
            color: tower_color(tower.kind),
            custom_size: Some(Vec2::splat((TILE_SIZE - CELL_GAP) * tier_scale)),
            ..default()
        },
        Transform::from_translation(translation),
        TowerSprite,
        PlayingUi,
    ));
}

/// Highlights every cell within `range` (Chebyshev distance) of `center`
/// with a translucent overlay, so a focused or previewed tower's reach reads
/// directly off the grid instead of the player having to count cells
/// themselves. `range`/distance semantics match
/// `game::resolve_tower_damage`'s exactly (both walk the same Chebyshev
/// definition), so the highlighted cells are always the ones that actually
/// take damage.
pub(crate) fn spawn_tower_range_indicator(
    commands: &mut Commands,
    center: GridPosition,
    range: u32,
    grid_width: i32,
    grid_height: i32,
) {
    let range = i32::try_from(range).unwrap_or(i32::MAX);
    for dy in -range..=range {
        for dx in -range..=range {
            if dx.abs().max(dy.abs()) > range {
                continue;
            }
            let position = GridPosition {
                x: center.x + dx,
                y: center.y + dy,
            };
            if position.x < 0
                || position.y < 0
                || position.x >= grid_width
                || position.y >= grid_height
            {
                continue;
            }
            let mut translation = cell_to_world(position, grid_width, grid_height);
            translation.z = TOWER_RANGE_INDICATOR_Z;
            commands.spawn((
                Sprite {
                    color: TOWER_RANGE_INDICATOR_COLOR,
                    custom_size: Some(Vec2::splat(TILE_SIZE - CELL_GAP)),
                    ..default()
                },
                Transform::from_translation(translation),
                TowerRangeIndicator,
                PlayingUi,
            ));
        }
    }
}

/// Spawns one short-lived projectile at `origin`, homing toward
/// `target_enemy` (falling back to `last_known_target` once that entity is
/// gone), carrying `damage`/`poison` so `sync::update_projectiles` can
/// apply them to `target_id` the moment it actually arrives — see
/// [`crate::components::Projectile`]. `kind` (the archetype that fired it)
/// picks both its color (see [`tower_color`]) and its speed (see
/// [`projectile_speed`]), fixed for this shot's whole flight.
#[allow(clippy::too_many_arguments)]
pub(crate) fn spawn_projectile(
    commands: &mut Commands,
    origin: Vec3,
    last_known_target: Vec3,
    target_enemy: Option<Entity>,
    target_id: u32,
    damage: i32,
    poison: Option<PoisonStatus>,
    kind: TowerKind,
) {
    let mut spawn_translation = origin;
    spawn_translation.z = PROJECTILE_Z;
    commands.spawn((
        Sprite {
            color: tower_color(kind),
            custom_size: Some(PROJECTILE_SIZE),
            ..default()
        },
        Transform::from_translation(spawn_translation),
        Projectile {
            target_enemy,
            target_id,
            damage,
            poison,
            last_known_target,
            elapsed: 0.0,
            max_lifetime: PROJECTILE_MAX_LIFETIME_SECS,
            speed: projectile_speed(kind),
        },
        ProjectileSprite,
        PlayingUi,
    ));
}

/// Spawns the non-moving impact burst for an instant melee-range hit
/// (Menara Tombak, or Wira's automatic attack) at `target`, the hit enemy's
/// current world position. Unlike [`spawn_projectile`] there's no target to
/// chase: `sync::update_melee_impacts` just grows and fades it in place,
/// then despawns it.
pub(crate) fn spawn_melee_impact(commands: &mut Commands, target: Vec3) {
    let mut spawn_translation = target;
    spawn_translation.z = MELEE_IMPACT_Z;
    commands.spawn((
        Sprite {
            color: MELEE_IMPACT_COLOR,
            custom_size: Some(MELEE_IMPACT_SIZE),
            ..default()
        },
        Transform::from_translation(spawn_translation),
        MeleeImpact {
            elapsed: 0.0,
            max_lifetime: MELEE_IMPACT_MAX_LIFETIME_SECS,
        },
        PlayingUi,
    ));
}

/// Where an enemy currently draws: the world position of the path cell it
/// last reached, lerped toward the next one by its cosmetic `progress`.
/// Shared by [`spawn_enemy_sprite`], [`spawn_enemy_hp_bar`] and
/// `sync::sync_enemies` (which moves an already-spawned quad in place), so
/// the three can't drift apart.
pub(crate) fn enemy_world_position(
    enemy: &EnemyUnit,
    path: &[GridPosition],
    state_size: (i32, i32),
) -> Vec3 {
    let (grid_width, grid_height) = state_size;
    let from = cell_to_world(enemy.position, grid_width, grid_height);
    let next_cell = path
        .get(enemy.path_index + 1)
        .copied()
        .unwrap_or(enemy.position);
    let to = cell_to_world(next_cell, grid_width, grid_height);
    let mut translation = from.lerp(to, enemy.progress.clamp(0.0, 1.0));
    translation.z = ENEMY_Z;
    translation
}

/// Placeholder enemy art: a small colored quad per archetype, tagged with
/// the enemy's [`EnemyId`] so `sync::sync_enemy_render_state` can keep this
/// exact entity alive (and projectiles keep chasing it) for as long as the
/// enemy lives — the same solid-`Sprite` idiom as [`spawn_tower_sprite`].
/// Its floating HP bar (background + fill) is spawned as its children, in
/// bar-local space centered on `Vec2::ZERO`, so `Transform` propagation
/// carries the parent's interpolated position to the bar for free — no
/// `PlayingUi` marker on the children, since despawning this parent entity
/// (in `sync::sync_enemy_render_state` or `screens::despawn_playing`)
/// recursively despawns them along with it.
pub(crate) fn spawn_enemy_sprite(
    commands: &mut Commands,
    enemy: &EnemyUnit,
    path: &[GridPosition],
    state_size: (i32, i32),
) {
    let pos = enemy_world_position(enemy, path, state_size);
    let bar_center = Vec2::new(
        0.0,
        ENEMY_SIZE.y / 2.0 + ENEMY_HP_BAR_GAP + ENEMY_HP_BAR_SIZE.y / 2.0,
    );
    let ratio = enemy_hp_ratio(enemy);
    commands
        .spawn((
            Sprite {
                color: enemy_color(enemy.kind),
                custom_size: Some(ENEMY_SIZE),
                ..default()
            },
            Transform::from_translation(pos),
            EnemySprite,
            EnemyId(enemy.id),
            EnemyRenderPos {
                prev: pos,
                curr: pos,
            },
            PlayingUi,
        ))
        .with_children(|parent| {
            parent.spawn((
                Sprite {
                    color: BAR_BACKGROUND_COLOR,
                    custom_size: Some(ENEMY_HP_BAR_SIZE),
                    ..default()
                },
                Transform::from_translation(bar_center.extend(ENEMY_HP_BAR_Z - ENEMY_Z)),
                EnemyHpBar,
            ));
            parent.spawn((
                Sprite {
                    color: HP_BAR_EMPTY_COLOR.mix(&HP_BAR_FULL_COLOR, ratio),
                    custom_size: Some(bar_fill_size(ENEMY_HP_BAR_SIZE, ratio)),
                    anchor: Anchor::CenterLeft,
                    ..default()
                },
                Transform::from_translation(
                    bar_fill_origin(bar_center, ENEMY_HP_BAR_SIZE)
                        .extend(ENEMY_HP_BAR_Z + 0.01 - ENEMY_Z),
                ),
                EnemyHpBarFill,
                EnemyId(enemy.id),
            ));
        });
}

/// Resizes/recolors an already-spawned HP-bar fill quad for an enemy's
/// current HP, without touching its (parent-relative, constant) position.
/// Called every tick by `sync::sync_enemy_render_state` on the
/// [`EnemyHpBarFill`] child of a still-alive [`EnemySprite`], replacing the
/// old despawn-and-respawn-the-whole-bar idiom now that the bar rides along
/// with its parent's interpolated `Transform` automatically.
pub(crate) fn update_enemy_hp_bar_fill(sprite: &mut Sprite, enemy: &EnemyUnit) {
    let ratio = enemy_hp_ratio(enemy);
    sprite.custom_size = Some(bar_fill_size(ENEMY_HP_BAR_SIZE, ratio));
    sprite.color = HP_BAR_EMPTY_COLOR.mix(&HP_BAR_FULL_COLOR, ratio);
}

/// Share of an enemy's max HP still standing, `0.0..=1.0`.
#[allow(clippy::cast_precision_loss)] // HP values are low hundreds, far below f32's mantissa
fn enemy_hp_ratio(enemy: &EnemyUnit) -> f32 {
    let max_hp = enemy.kind.max_hp();
    if max_hp <= 0 {
        return 0.0;
    }
    (enemy.hp.max(0) as f32 / max_hp as f32).clamp(0.0, 1.0)
}

/// Placeholder Wira art: a distinct gold quad, in the same solid-`Sprite`
/// idiom as [`spawn_tower_sprite`]/[`spawn_enemy_sprite`]. Returns the
/// spawned entity so `sync_wira` can reposition this single, always-present
/// sprite in place rather than despawning/respawning it.
pub(crate) fn spawn_wira_sprite(
    commands: &mut Commands,
    position: GridPosition,
    state_size: (i32, i32),
) -> Entity {
    let (grid_width, grid_height) = state_size;
    let mut translation = cell_to_world(position, grid_width, grid_height);
    translation.z = WIRA_Z;
    commands
        .spawn((
            Sprite {
                color: WIRA_COLOR,
                custom_size: Some(Vec2::splat(TILE_SIZE - CELL_GAP)),
                ..default()
            },
            Transform::from_translation(translation),
            WiraSprite,
            PlayingUi,
        ))
        .id()
}

/// Spawns Wira's placeholder sprite at his starting position, reading
/// `GameState.wira.position` from `level` the same way [`spawn_level`] reads
/// `GameState` for the grid.
#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
pub fn spawn_wira(mut commands: Commands, level: Res<Level>) {
    let state = &level.state;
    spawn_wira_sprite(
        &mut commands,
        state.wira.position,
        (state.grid_width, state.grid_height),
    );
}

/// Renders every grid cell as a placeholder colored `Sprite` quad — path
/// cells one color, buildable ground another — per the ticket's
/// no-ASCII-glyphs decision. Towers are drawn on top by `sync_towers`;
/// enemies are drawn on top by `sync_enemies`.
#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
pub fn spawn_level(mut commands: Commands, level: Res<Level>) {
    let state = &level.state;
    let gate = state.path.last().copied();
    let nyawa = nyawa_ratio(state);
    for y in 0..state.grid_height {
        for x in 0..state.grid_width {
            let position = GridPosition { x, y };
            let is_gate = gate == Some(position);
            let color = if is_gate {
                gate_color(nyawa)
            } else if state.is_path_cell(position) {
                PATH_COLOR
            } else {
                BUILDABLE_COLOR
            };
            let transform = Transform::from_translation(cell_to_world(
                position,
                state.grid_width,
                state.grid_height,
            ));
            let sprite = Sprite {
                color,
                custom_size: Some(Vec2::splat(TILE_SIZE - CELL_GAP)),
                ..default()
            };
            if is_gate {
                commands.spawn((sprite, transform, GateTile, PlayingUi));
            } else {
                commands.spawn((sprite, transform, GridTile, PlayingUi));
            }
        }
    }
}
