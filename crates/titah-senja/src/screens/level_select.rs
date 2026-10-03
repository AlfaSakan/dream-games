use bevy::prelude::*;
use bevy::window::WindowResized;

use super::layout::{
    BUTTON_FONT_SIZE, click_world_position, rect_contains, responsive_button_layout,
};
use crate::components::{AppState, ClickableSize, CurrentLevel, Level, LevelSelectUi, Progress};
use crate::dialog::{DialogOutcome, PendingDialog, recruitment_dialog};
use crate::levels::babak_1_levels;
use crate::render::window_half_extent;

const LOCKED_COLOR: Color = Color::srgb(0.2, 0.2, 0.22);

const UNLOCKED_COLOR: Color = Color::srgb(0.25, 0.35, 0.5);

const CLEARED_COLOR: Color = Color::srgb(0.25, 0.5, 0.3);

/// Marker + payload on a level-select card: which level it starts.
#[derive(Component, Clone, Copy)]
pub(crate) struct LevelCard {
    index: usize,
}

/// Spawns one level card + label, stacked vertically and centered, colored
/// by lock/clear state so replayable-but-cleared levels read differently
/// from a fresh unlocked one. `size`/`font_scale` come from
/// `responsive_button_layout` so the card fits the current window.
fn spawn_level_card(
    commands: &mut Commands,
    index: usize,
    y: f32,
    progress: &Progress,
    size: Vec2,
    font_scale: f32,
) {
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
            custom_size: Some(size),
            ..default()
        },
        Transform::from_xyz(0.0, y, 0.0),
        LevelSelectUi,
        LevelCard { index },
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
        LevelSelectUi,
    ));
}

/// `OnEnter(AppState::LevelSelect)`: draws one card per Babak I level,
/// locked/unlocked/cleared per `Progress`, scaled to fit the current window.
#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
#[allow(clippy::cast_precision_loss)] // level count is tiny (3), far below f32's mantissa
pub fn spawn_level_select(
    mut commands: Commands,
    progress: Res<Progress>,
    windows: Query<&Window>,
) {
    let levels = babak_1_levels();
    let (size, gap, font_scale) =
        responsive_button_layout(window_half_extent(&windows), levels.len());
    let step = size.y + gap;
    let top = (levels.len() as f32 - 1.0) / 2.0 * step;
    for index in 0..levels.len() {
        let y = top - index as f32 * step;
        spawn_level_card(&mut commands, index, y, &progress, size, font_scale);
    }
}

/// `OnEnter`-equivalent rebuild triggered by a live window resize: despawns
/// and respawns every level-select card at the new window's scale. Cheap
/// since this screen's content is small and static between resizes.
#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
pub fn reposition_level_select_on_resize(
    mut commands: Commands,
    mut resize_events: EventReader<WindowResized>,
    existing: Query<Entity, With<LevelSelectUi>>,
    progress: Res<Progress>,
    windows: Query<&Window>,
) {
    if resize_events.read().next().is_none() {
        return;
    }
    for entity in &existing {
        commands.entity(entity).despawn();
    }
    let levels = babak_1_levels();
    let (size, gap, font_scale) =
        responsive_button_layout(window_half_extent(&windows), levels.len());
    let step = size.y + gap;
    #[allow(clippy::cast_precision_loss)] // level count is tiny (3), far below f32's mantissa
    let top = (levels.len() as f32 - 1.0) / 2.0 * step;
    for index in 0..levels.len() {
        #[allow(clippy::cast_precision_loss)] // level count is tiny (3), far below f32's mantissa
        let y = top - index as f32 * step;
        spawn_level_card(&mut commands, index, y, &progress, size, font_scale);
    }
}

/// A click on an unlocked card starts that level and moves to `Playing`;
/// a click on a locked card, or missing every card, does nothing.
#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
#[allow(clippy::too_many_arguments)] // Bevy systems take one param per resource/query, not a struct
pub fn handle_level_select_click(
    mut commands: Commands,
    mouse: Res<ButtonInput<MouseButton>>,
    windows: Query<&Window>,
    cameras: Query<(&Camera, &GlobalTransform)>,
    cards: Query<(&LevelCard, &Transform, &ClickableSize)>,
    progress: Res<Progress>,
    mut current_level: ResMut<CurrentLevel>,
    mut level: ResMut<Level>,
    mut next_state: ResMut<NextState<AppState>>,
) {
    let Some(point) = click_world_position(&mouse, &windows, &cameras) else {
        return;
    };
    for (card, transform, size) in &cards {
        if !rect_contains(transform.translation.truncate(), size.0, point) {
            continue;
        }
        if !progress.0.is_unlocked(card.index) {
            return;
        }
        current_level.0 = card.index;
        level.state = babak_1_levels()[card.index].build();
        if card.index == 0 {
            commands.insert_resource(PendingDialog {
                dialog: recruitment_dialog(),
                outcome: DialogOutcome::EnterPlaying,
            });
            next_state.set(AppState::Dialog);
        } else {
            next_state.set(AppState::Playing);
        }
        return;
    }
}

/// `OnExit(AppState::LevelSelect)`.
pub fn despawn_level_select(mut commands: Commands, query: Query<Entity, With<LevelSelectUi>>) {
    for entity in &query {
        commands.entity(entity).despawn();
    }
}
