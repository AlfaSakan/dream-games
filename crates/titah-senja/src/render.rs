use bevy::prelude::*;
use bevy::sprite::Anchor;
use bevy::text::TextBounds;

use crate::components::{
    EnemySprite, GridTile, Level, PlayingUi, ResourceHud, SelectedTowerKind, TowerSprite,
    WiraSprite,
};
use crate::game::{
    EARLY_WAVE_BONUS_EMAS, EnemyKind, EnemyUnit, GameState, GridPosition, MAX_TOWER_TIER,
    PlacedTower, TowerKind, TowerStats, WavePhase, tower_stats,
};

pub const TILE_SIZE: f32 = 48.0;

/// Fallback window half-extent (world units == screen pixels — every camera
/// in this crate is a bare `Camera2d` with no custom projection) used when
/// the primary window can't be queried yet, matching `main.rs`'s unset
/// `resolution` default (Bevy's own ~1280x720 default window size).
const DEFAULT_WINDOW_HALF_EXTENT: Vec2 = Vec2::new(1280.0 / 2.0, 720.0 / 2.0);

/// Margin, in world units, kept between the HUD text and the window edge.
const HUD_MARGIN: f32 = 24.0;

/// Half the primary window's size in world units — the single quantity every
/// screen-relative layout in this crate (HUD, dialog, level-select,
/// victory/defeat) derives its positions and wrap widths from.
pub(crate) fn window_half_extent(windows: &Query<&Window>) -> Vec2 {
    windows
        .single()
        .map(|window| Vec2::new(window.width(), window.height()) / 2.0)
        .unwrap_or(DEFAULT_WINDOW_HALF_EXTENT)
}

/// Where the HUD text's anchor point and wrap width should sit for the given
/// window half-extent — shared by `spawn_hud` and `sync::reposition_hud_on_resize`
/// so the two can't drift apart.
pub(crate) fn hud_layout(half: Vec2) -> (Vec3, TextBounds) {
    let position = Vec3::new(0.0, half.y - HUD_MARGIN, 10.0);
    let bounds = TextBounds::new_horizontal((2.0 * (half.x - HUD_MARGIN)).max(160.0));
    (position, bounds)
}

const BUILDABLE_COLOR: Color = Color::srgb(0.25, 0.3, 0.22);
const PATH_COLOR: Color = Color::srgb(0.55, 0.42, 0.24);
const TOMBAK_COLOR: Color = Color::srgb(0.85, 0.35, 0.25);
const PEMANAH_COLOR: Color = Color::srgb(0.35, 0.6, 0.9);
const PERAMPOK_COLOR: Color = Color::srgb(0.7, 0.15, 0.6);
const PEMANAH_ENEMY_COLOR: Color = Color::srgb(0.9, 0.75, 0.2);
const PRAJURIT_RIVAL_COLOR: Color = Color::srgb(0.6, 0.6, 0.65);
const KOMANDAN_BAYANGAN_COLOR: Color = Color::srgb(0.35, 0.02, 0.05);
/// Placeholder Wira art color: gold, visually distinct from every tower and
/// enemy color above.
const WIRA_COLOR: Color = Color::srgb(0.95, 0.85, 0.3);
const CELL_GAP: f32 = 2.0;
/// Enemies draw above the grid cells but below towers, so a tower standing
/// on the same cell an enemy is passing through still reads as "in front."
const ENEMY_Z: f32 = 0.5;
/// Towers draw above the grid cells but below the HUD text.
const TOWER_Z: f32 = 1.0;
/// Wira draws above towers — he's the hero unit, so he reads as "on top"
/// even when standing over a tower's cell.
const WIRA_Z: f32 = 1.5;

pub fn spawn_camera(mut commands: Commands) {
    commands.spawn(Camera2d);
}

/// Converts a grid cell to a world position, centering the grid on the
/// origin so `spawn_camera`'s default-positioned `Camera2d` frames it.
#[allow(clippy::cast_precision_loss)] // grid coords are tile counts, far below f32's mantissa
pub(crate) fn cell_to_world(position: GridPosition, grid_width: i32, grid_height: i32) -> Vec3 {
    let origin_x = -(grid_width as f32) * TILE_SIZE / 2.0 + TILE_SIZE / 2.0;
    let origin_y = (grid_height as f32) * TILE_SIZE / 2.0 - TILE_SIZE / 2.0;
    Vec3::new(
        origin_x + position.x as f32 * TILE_SIZE,
        origin_y - position.y as f32 * TILE_SIZE,
        0.0,
    )
}

/// The inverse of [`cell_to_world`]: which grid cell a world-space point
/// falls in, or `None` when it lands off the grid. Used to turn a click into
/// the `GridPosition` handed to `GameState::place_tower`.
#[allow(clippy::cast_precision_loss)] // grid coords are tile counts, far below f32's mantissa
#[allow(clippy::cast_possible_truncation)] // bounds-checked against the grid immediately below
pub fn world_to_cell(world: Vec2, grid_width: i32, grid_height: i32) -> Option<GridPosition> {
    let origin_x = -(grid_width as f32) * TILE_SIZE / 2.0 + TILE_SIZE / 2.0;
    let origin_y = (grid_height as f32) * TILE_SIZE / 2.0 - TILE_SIZE / 2.0;
    let x = ((world.x - origin_x) / TILE_SIZE).round();
    let y = ((origin_y - world.y) / TILE_SIZE).round();
    if x < 0.0 || y < 0.0 || x >= grid_width as f32 || y >= grid_height as f32 {
        return None;
    }
    Some(GridPosition {
        x: x as i32,
        y: y as i32,
    })
}

fn tower_color(kind: TowerKind) -> Color {
    match kind {
        TowerKind::MenaraTombak => TOMBAK_COLOR,
        TowerKind::MenaraPemanah => PEMANAH_COLOR,
    }
}

fn enemy_color(kind: EnemyKind) -> Color {
    match kind {
        EnemyKind::PerampokBayangan => PERAMPOK_COLOR,
        EnemyKind::PemanahBayangan => PEMANAH_ENEMY_COLOR,
        EnemyKind::PrajuritRival => PRAJURIT_RIVAL_COLOR,
        EnemyKind::KomandanBayangan => KOMANDAN_BAYANGAN_COLOR,
    }
}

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

/// Placeholder enemy art: a small colored quad per archetype, positioned by
/// lerping between the path cell it last reached and the next one, by
/// `progress` — the same solid-`Sprite` idiom as [`spawn_tower_sprite`].
pub(crate) fn spawn_enemy_sprite(
    commands: &mut Commands,
    enemy: &EnemyUnit,
    path: &[GridPosition],
    state_size: (i32, i32),
) {
    let (grid_width, grid_height) = state_size;
    let from = cell_to_world(enemy.position, grid_width, grid_height);
    let next_cell = path
        .get(enemy.path_index + 1)
        .copied()
        .unwrap_or(enemy.position);
    let to = cell_to_world(next_cell, grid_width, grid_height);
    let mut translation = from.lerp(to, enemy.progress.clamp(0.0, 1.0));
    translation.z = ENEMY_Z;
    commands.spawn((
        Sprite {
            color: enemy_color(enemy.kind),
            custom_size: Some(Vec2::splat((TILE_SIZE - CELL_GAP) * 0.5)),
            ..default()
        },
        Transform::from_translation(translation),
        EnemySprite,
        PlayingUi,
    ));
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
    for y in 0..state.grid_height {
        for x in 0..state.grid_width {
            let position = GridPosition { x, y };
            let color = if state.is_path_cell(position) {
                PATH_COLOR
            } else {
                BUILDABLE_COLOR
            };
            commands.spawn((
                Sprite {
                    color,
                    custom_size: Some(Vec2::splat(TILE_SIZE - CELL_GAP)),
                    ..default()
                },
                Transform::from_translation(cell_to_world(
                    position,
                    state.grid_width,
                    state.grid_height,
                )),
                GridTile,
                PlayingUi,
            ));
        }
    }
}

/// Spawns the HUD's Emas/Nyawa Rakyat text pinned to the top of the current
/// window, sourced from `GameState` (`sync_hud` keeps its text in sync once
/// those values change; `sync::reposition_hud_on_resize` keeps its position
/// and wrap width in sync with the window's actual size).
#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
pub fn spawn_hud(
    mut commands: Commands,
    level: Res<Level>,
    selected: Res<SelectedTowerKind>,
    windows: Query<&Window>,
) {
    let state = &level.state;
    let (position, bounds) = hud_layout(window_half_extent(&windows));
    commands.spawn((
        Text2d::new(hud_text(state, selected.kind)),
        TextFont {
            font_size: TILE_SIZE * 0.5,
            ..default()
        },
        TextColor(Color::WHITE),
        Anchor::TopCenter,
        bounds,
        Transform::from_translation(position),
        ResourceHud,
        PlayingUi,
    ));
}

pub(crate) fn hud_text(state: &GameState, selected: TowerKind) -> String {
    let name = tower_kind_label(selected);
    let cost = selected.place_cost();
    // Tier-1 numbers, so the panel stand-in shows what a fresh tower buys.
    let TowerStats { damage, range } = tower_stats(selected, 1);
    let wave_line = wave_status_text(state);
    let wira_line = wira_status_text(state);
    let emas = state.emas;
    let nyawa_rakyat = state.nyawa_rakyat;
    format!(
        "Emas: {emas}   Nyawa Rakyat: {nyawa_rakyat}   \
         [1/2] {name} ({cost} Emas, dmg {damage}, range {range})   \
         click=build/upgrade  shift+click=sell\n\
         {wave_line}   [Space] trigger wave early (+{EARLY_WAVE_BONUS_EMAS} Emas)\n\
         {wira_line}   [W] select Wira, click=move   [F] use skill"
    )
}

/// Describes Wira's skill readiness for the HUD's status line.
fn wira_status_text(state: &GameState) -> String {
    if state.wira.skill_cooldown > 0 {
        format!("Wira skill: cooldown {} ticks", state.wira.skill_cooldown)
    } else {
        "Wira skill: ready".to_string()
    }
}

/// Describes `state.wave_phase` for the HUD's wave-status line.
fn wave_status_text(state: &GameState) -> String {
    match state.wave_phase {
        WavePhase::Countdown => format!(
            "Wave {}/{} in {:.1}s",
            state.wave_index + 1,
            state.waves.len(),
            state.wave_timer.max(0.0)
        ),
        WavePhase::Spawning { .. } => {
            format!(
                "Wave {}/{} spawning",
                state.wave_index + 1,
                state.waves.len()
            )
        }
        WavePhase::Finished => "All waves cleared".to_string(),
    }
}

pub(crate) fn tower_kind_label(kind: TowerKind) -> &'static str {
    match kind {
        TowerKind::MenaraTombak => "Menara Tombak",
        TowerKind::MenaraPemanah => "Menara Pemanah",
    }
}
