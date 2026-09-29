//! Screen flow (#38): level select -> playing -> victory/defeat -> (retry
//! playing | back to level select). Built from the same no-`bevy_ui` idiom
//! as the rest of this crate — colored `Sprite` quads as clickable regions
//! plus `Text2d` labels, hit-tested by hand — rather than pulling in the
//! `bevy_ui`/`bevy_picking`/`bevy_a11y` feature flags this crate's
//! `Cargo.toml` deliberately trims (see its resource-usage comment).

use bevy::prelude::*;

use crate::components::{AppState, CurrentLevel, EndScreenUi, Level, LevelSelectUi, Progress};
use crate::game::LevelOutcome;
use crate::levels::babak_1_levels;
use crate::progress;

/// Shared size for every clickable region on the level-select and
/// victory/defeat screens.
const BUTTON_SIZE: Vec2 = Vec2::new(320.0, 80.0);
const BUTTON_GAP: f32 = 24.0;

const LOCKED_COLOR: Color = Color::srgb(0.2, 0.2, 0.22);
const UNLOCKED_COLOR: Color = Color::srgb(0.25, 0.35, 0.5);
const CLEARED_COLOR: Color = Color::srgb(0.25, 0.5, 0.3);
const END_BUTTON_COLOR: Color = Color::srgb(0.3, 0.3, 0.35);
const VICTORY_COLOR: Color = Color::srgb(0.35, 0.75, 0.4);
const DEFEAT_COLOR: Color = Color::srgb(0.8, 0.35, 0.3);

/// Marker + payload on a level-select card: which level it starts.
#[derive(Component, Clone, Copy)]
pub(crate) struct LevelCard {
    index: usize,
}

/// Marker + payload on a victory/defeat-screen button.
#[derive(Component, Clone, Copy)]
pub(crate) enum EndScreenButton {
    Retry,
    BackToSelect,
}

fn rect_contains(center: Vec2, size: Vec2, point: Vec2) -> bool {
    (point.x - center.x).abs() <= size.x / 2.0 && (point.y - center.y).abs() <= size.y / 2.0
}

/// Where the latest left click landed in world space, or `None` if this
/// frame had no click, or it missed the window/camera. Shared by every
/// screen's click-handling system.
fn click_world_position(
    mouse: &ButtonInput<MouseButton>,
    windows: &Query<&Window>,
    cameras: &Query<(&Camera, &GlobalTransform)>,
) -> Option<Vec2> {
    if !mouse.just_pressed(MouseButton::Left) {
        return None;
    }
    let window = windows.single().ok()?;
    let cursor = window.cursor_position()?;
    let (camera, camera_transform) = cameras.single().ok()?;
    camera.viewport_to_world_2d(camera_transform, cursor).ok()
}

/// Spawns one level card + label, stacked vertically and centered, colored
/// by lock/clear state so replayable-but-cleared levels read differently
/// from a fresh unlocked one.
fn spawn_level_card(commands: &mut Commands, index: usize, y: f32, progress: &Progress) {
    let unlocked = progress.0.is_unlocked(index);
    let cleared = progress.0.cleared.get(index).copied().unwrap_or(false);
    let (color, label) = match (unlocked, cleared) {
        (false, _) => (LOCKED_COLOR, format!("Level {} — Terkunci", index + 1)),
        (true, true) => (
            CLEARED_COLOR,
            format!("Level {} — Selesai (main lagi)", index + 1),
        ),
        (true, false) => (UNLOCKED_COLOR, format!("Level {}", index + 1)),
    };

    commands.spawn((
        Sprite {
            color,
            custom_size: Some(BUTTON_SIZE),
            ..default()
        },
        Transform::from_xyz(0.0, y, 0.0),
        LevelSelectUi,
        LevelCard { index },
    ));
    commands.spawn((
        Text2d::new(label),
        TextFont {
            font_size: 24.0,
            ..default()
        },
        TextColor(Color::WHITE),
        Transform::from_xyz(0.0, y, 1.0),
        LevelSelectUi,
    ));
}

/// `OnEnter(AppState::LevelSelect)`: draws one card per Babak I level,
/// locked/unlocked/cleared per `Progress`.
#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
#[allow(clippy::cast_precision_loss)] // level count is tiny (3), far below f32's mantissa
pub fn spawn_level_select(mut commands: Commands, progress: Res<Progress>) {
    let levels = babak_1_levels();
    let step = BUTTON_SIZE.y + BUTTON_GAP;
    let top = (levels.len() as f32 - 1.0) / 2.0 * step;
    for index in 0..levels.len() {
        let y = top - index as f32 * step;
        spawn_level_card(&mut commands, index, y, &progress);
    }
}

/// A click on an unlocked card starts that level and moves to `Playing`;
/// a click on a locked card, or missing every card, does nothing.
#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
#[allow(clippy::too_many_arguments)] // Bevy systems take one param per resource/query, not a struct
pub fn handle_level_select_click(
    mouse: Res<ButtonInput<MouseButton>>,
    windows: Query<&Window>,
    cameras: Query<(&Camera, &GlobalTransform)>,
    cards: Query<(&LevelCard, &Transform)>,
    progress: Res<Progress>,
    mut current_level: ResMut<CurrentLevel>,
    mut level: ResMut<Level>,
    mut next_state: ResMut<NextState<AppState>>,
) {
    let Some(point) = click_world_position(&mouse, &windows, &cameras) else {
        return;
    };
    for (card, transform) in &cards {
        if !rect_contains(transform.translation.truncate(), BUTTON_SIZE, point) {
            continue;
        }
        if !progress.0.is_unlocked(card.index) {
            return;
        }
        current_level.0 = card.index;
        level.state = babak_1_levels()[card.index].build();
        next_state.set(AppState::Playing);
        return;
    }
}

/// `OnExit(AppState::LevelSelect)`.
pub fn despawn_level_select(mut commands: Commands, query: Query<Entity, With<LevelSelectUi>>) {
    for entity in &query {
        commands.entity(entity).despawn();
    }
}

/// Runs after `advance_game_tick` while `Playing`: checks whether the level
/// has resolved, and if so marks progress/saves (on victory) and switches
/// screens. A pure read of `Level` — see `GameState::outcome`.
#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
pub fn check_level_outcome(
    level: Res<Level>,
    current_level: Res<CurrentLevel>,
    mut progress: ResMut<Progress>,
    mut next_state: ResMut<NextState<AppState>>,
) {
    match level.state.outcome() {
        LevelOutcome::Victory => {
            progress.0.mark_cleared(current_level.0);
            progress::save(progress.0);
            next_state.set(AppState::Victory);
        }
        LevelOutcome::Defeat => next_state.set(AppState::Defeat),
        LevelOutcome::InProgress => {}
    }
}

/// `OnExit(AppState::Playing)`: clears the grid/HUD/tower/enemy sprites so
/// they don't bleed into the level-select or end screen. Every `Playing`
/// entity carries the `PlayingUi` marker alongside its more specific one
/// (`GridTile`/`TowerSprite`/`EnemySprite`/`ResourceHud`), so one query
/// covers the whole screen — `sync_towers`/`sync_enemies` only rebuild on
/// `Level` change, which doesn't fire on a screen transition, so without
/// this they'd otherwise survive untouched.
pub fn despawn_playing(
    mut commands: Commands,
    playing: Query<Entity, With<crate::components::PlayingUi>>,
) {
    for entity in &playing {
        commands.entity(entity).despawn();
    }
}

fn spawn_end_button(commands: &mut Commands, label: &str, action: EndScreenButton, y: f32) {
    commands.spawn((
        Sprite {
            color: END_BUTTON_COLOR,
            custom_size: Some(BUTTON_SIZE),
            ..default()
        },
        Transform::from_xyz(0.0, y, 0.0),
        EndScreenUi,
        action,
    ));
    commands.spawn((
        Text2d::new(label),
        TextFont {
            font_size: 24.0,
            ..default()
        },
        TextColor(Color::WHITE),
        Transform::from_xyz(0.0, y, 1.0),
        EndScreenUi,
    ));
}

fn spawn_end_screen(commands: &mut Commands, title: &str, accent: Color) {
    commands.spawn((
        Text2d::new(title),
        TextFont {
            font_size: 48.0,
            ..default()
        },
        TextColor(accent),
        Transform::from_xyz(0.0, BUTTON_SIZE.y + BUTTON_GAP * 3.0, 1.0),
        EndScreenUi,
    ));
    spawn_end_button(commands, "Main Lagi", EndScreenButton::Retry, 0.0);
    spawn_end_button(
        commands,
        "Pilih Level",
        EndScreenButton::BackToSelect,
        -(BUTTON_SIZE.y + BUTTON_GAP),
    );
}

/// `OnEnter(AppState::Victory)`.
pub fn spawn_victory_screen(mut commands: Commands) {
    spawn_end_screen(&mut commands, "Kemenangan!", VICTORY_COLOR);
}

/// `OnEnter(AppState::Defeat)`.
pub fn spawn_defeat_screen(mut commands: Commands) {
    spawn_end_screen(&mut commands, "Kekalahan", DEFEAT_COLOR);
}

/// Click handling shared by `Victory` and `Defeat`: retry rebuilds the same
/// level and returns to `Playing`; back-to-select goes to `LevelSelect`.
#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
pub fn handle_end_screen_click(
    mouse: Res<ButtonInput<MouseButton>>,
    windows: Query<&Window>,
    cameras: Query<(&Camera, &GlobalTransform)>,
    buttons: Query<(&EndScreenButton, &Transform)>,
    current_level: Res<CurrentLevel>,
    mut level: ResMut<Level>,
    mut next_state: ResMut<NextState<AppState>>,
) {
    let Some(point) = click_world_position(&mouse, &windows, &cameras) else {
        return;
    };
    for (action, transform) in &buttons {
        if !rect_contains(transform.translation.truncate(), BUTTON_SIZE, point) {
            continue;
        }
        match action {
            EndScreenButton::Retry => {
                level.state = babak_1_levels()[current_level.0].build();
                next_state.set(AppState::Playing);
            }
            EndScreenButton::BackToSelect => next_state.set(AppState::LevelSelect),
        }
        return;
    }
}

/// `OnExit(AppState::Victory)` / `OnExit(AppState::Defeat)`.
pub fn despawn_end_screen(mut commands: Commands, query: Query<Entity, With<EndScreenUi>>) {
    for entity in &query {
        commands.entity(entity).despawn();
    }
}
