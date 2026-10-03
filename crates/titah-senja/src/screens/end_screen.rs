use bevy::prelude::*;
use bevy::window::WindowResized;

use super::layout::{
    BUTTON_FONT_SIZE, click_world_position, rect_contains, responsive_button_layout,
};
use crate::components::{AppState, ClickableSize, CurrentLevel, EndScreenUi, Level};
use crate::dialog::{DialogOutcome, PendingDialog, recruitment_dialog};
use crate::levels::babak_1_levels;
use crate::render::{SCALE, window_half_extent};

/// Baseline font size for the victory/defeat screen's title.
const END_TITLE_FONT_SIZE: f32 = 48.0 * SCALE;

const END_BUTTON_COLOR: Color = Color::srgb(0.3, 0.3, 0.35);

const VICTORY_COLOR: Color = Color::srgb(0.35, 0.75, 0.4);

const DEFEAT_COLOR: Color = Color::srgb(0.8, 0.35, 0.3);

/// Marker + payload on a victory/defeat-screen button.
#[derive(Component, Clone, Copy)]
pub(crate) enum EndScreenButton {
    Retry,
    BackToSelect,
}

/// Number of stacked elements on the end screen (title + 2 buttons), used by
/// `responsive_button_layout` to make sure the whole screen — not just the
/// two buttons — fits inside the window.
const END_SCREEN_STACK_LEN: usize = 3;

fn spawn_end_button(
    commands: &mut Commands,
    label: &str,
    action: EndScreenButton,
    y: f32,
    size: Vec2,
    font_scale: f32,
) {
    commands.spawn((
        Sprite {
            color: END_BUTTON_COLOR,
            custom_size: Some(size),
            ..default()
        },
        Transform::from_xyz(0.0, y, 0.0),
        EndScreenUi,
        action,
        ClickableSize(size),
    ));
    commands.spawn((
        Text2d::new(label),
        TextFont {
            font_size: BUTTON_FONT_SIZE * font_scale,
            ..default()
        },
        TextColor(Color::WHITE),
        Transform::from_xyz(0.0, y, 1.0),
        EndScreenUi,
    ));
}

fn spawn_end_screen(commands: &mut Commands, title: &str, accent: Color, windows: &Query<&Window>) {
    let (size, gap, font_scale) =
        responsive_button_layout(window_half_extent(windows), END_SCREEN_STACK_LEN);
    commands.spawn((
        Text2d::new(title),
        TextFont {
            font_size: END_TITLE_FONT_SIZE * font_scale,
            ..default()
        },
        TextColor(accent),
        Transform::from_xyz(0.0, size.y + gap * 3.0, 1.0),
        EndScreenUi,
    ));
    spawn_end_button(
        commands,
        "Main Lagi",
        EndScreenButton::Retry,
        0.0,
        size,
        font_scale,
    );
    spawn_end_button(
        commands,
        "Pilih Level",
        EndScreenButton::BackToSelect,
        -(size.y + gap),
        size,
        font_scale,
    );
}

/// `OnEnter(AppState::Victory)`.
#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
pub fn spawn_victory_screen(mut commands: Commands, windows: Query<&Window>) {
    spawn_end_screen(&mut commands, "Kemenangan!", VICTORY_COLOR, &windows);
}

/// `OnEnter(AppState::Defeat)`.
#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
pub fn spawn_defeat_screen(mut commands: Commands, windows: Query<&Window>) {
    spawn_end_screen(&mut commands, "Kekalahan", DEFEAT_COLOR, &windows);
}

/// `OnEnter`-equivalent rebuild triggered by a live window resize while a
/// victory/defeat screen is showing: despawns and respawns it at the new
/// window's scale, using the current `AppState` to know which title/accent
/// to rebuild with (neither is otherwise stored once spawned).
#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
pub fn reposition_end_screen_on_resize(
    mut commands: Commands,
    mut resize_events: EventReader<WindowResized>,
    existing: Query<Entity, With<EndScreenUi>>,
    windows: Query<&Window>,
    app_state: Res<State<AppState>>,
) {
    if resize_events.read().next().is_none() {
        return;
    }
    for entity in &existing {
        commands.entity(entity).despawn();
    }
    match app_state.get() {
        AppState::Victory => {
            spawn_end_screen(&mut commands, "Kemenangan!", VICTORY_COLOR, &windows);
        }
        AppState::Defeat => spawn_end_screen(&mut commands, "Kekalahan", DEFEAT_COLOR, &windows),
        _ => {}
    }
}

/// Click handling shared by `Victory` and `Defeat`: retry rebuilds the same
/// level and returns to `Playing`; back-to-select goes to `LevelSelect`.
#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
#[allow(clippy::too_many_arguments)] // Bevy systems take one param per resource/query, not a struct
pub fn handle_end_screen_click(
    mut commands: Commands,
    mouse: Res<ButtonInput<MouseButton>>,
    windows: Query<&Window>,
    cameras: Query<(&Camera, &GlobalTransform)>,
    buttons: Query<(&EndScreenButton, &Transform, &ClickableSize)>,
    current_level: Res<CurrentLevel>,
    mut level: ResMut<Level>,
    mut next_state: ResMut<NextState<AppState>>,
) {
    let Some(point) = click_world_position(&mouse, &windows, &cameras) else {
        return;
    };
    for (action, transform, size) in &buttons {
        if !rect_contains(transform.translation.truncate(), size.0, point) {
            continue;
        }
        match action {
            EndScreenButton::Retry => {
                level.state = babak_1_levels()[current_level.0].build();
                if current_level.0 == 0 {
                    commands.insert_resource(PendingDialog {
                        dialog: recruitment_dialog(),
                        outcome: DialogOutcome::EnterPlaying,
                    });
                    next_state.set(AppState::Dialog);
                } else {
                    next_state.set(AppState::Playing);
                }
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
