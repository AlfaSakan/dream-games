//! Screen flow (#38): level select -> playing -> victory/defeat -> (retry
//! playing | back to level select). Built from the same no-`bevy_ui` idiom
//! as the rest of this crate — colored `Sprite` quads as clickable regions
//! plus `Text2d` labels, hit-tested by hand — rather than pulling in the
//! `bevy_ui`/`bevy_picking`/`bevy_a11y` feature flags this crate's
//! `Cargo.toml` deliberately trims (see its resource-usage comment).

use bevy::prelude::*;
use bevy::sprite::Anchor;
use bevy::text::TextBounds;
use bevy::window::WindowResized;

use crate::components::{
    AppState, ClickableSize, CurrentLevel, DialogLineText, DialogPortrait, DialogSpeakerText,
    DialogUi, EndScreenUi, Level, LevelSelectUi, Progress,
};
use crate::dialog::{DialogOutcome, PendingDialog, recruitment_dialog, resolution_dialog};
use crate::game::LevelOutcome;
use crate::levels::{BABAK_I_LEVEL_COUNT, babak_1_levels};
use crate::progress;
use crate::render::window_half_extent;

/// Baseline size for every clickable region on the level-select and
/// victory/defeat screens, before `responsive_button_layout` scales it down
/// to fit a smaller window.
const BUTTON_SIZE: Vec2 = Vec2::new(320.0, 80.0);
const BUTTON_GAP: f32 = 24.0;
/// Margin kept between the button stack and the window's edges.
const BUTTON_MARGIN: f32 = 32.0;
/// Buttons/labels never shrink below this fraction of `BUTTON_SIZE`/their
/// baseline font size, so they stay legible on a tiny window.
const MIN_BUTTON_SCALE: f32 = 0.5;
/// Baseline label font size for a level-select card / end-screen button —
/// scales by the same factor as the button size.
const BUTTON_FONT_SIZE: f32 = 24.0;
/// Baseline font size for the victory/defeat screen's title.
const END_TITLE_FONT_SIZE: f32 = 48.0;

/// Scale factor + resulting size/gap for a vertical stack of `stack_len`
/// buttons at the given window half-extent, so the whole stack fits inside
/// the window both horizontally (button width) and vertically (total stack
/// height). Shared by level-select and victory/defeat spawning/resizing so
/// they scale identically.
#[allow(clippy::cast_precision_loss)] // stack_len is tiny (levels/buttons count), far below f32's mantissa
fn responsive_button_layout(half: Vec2, stack_len: usize) -> (Vec2, f32, f32) {
    let available_width = (2.0 * half.x - 2.0 * BUTTON_MARGIN).max(1.0);
    let available_height = (2.0 * half.y - 2.0 * BUTTON_MARGIN).max(1.0);
    let baseline_stack_height =
        stack_len as f32 * BUTTON_SIZE.y + (stack_len.saturating_sub(1)) as f32 * BUTTON_GAP;
    let scale = (available_width / BUTTON_SIZE.x)
        .min(available_height / baseline_stack_height.max(1.0))
        .clamp(MIN_BUTTON_SCALE, 1.0);
    (BUTTON_SIZE * scale, BUTTON_GAP * scale, scale)
}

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

/// Runs after `advance_game_tick` while `Playing`: checks whether the level
/// has resolved, and if so marks progress/saves (on victory) and switches
/// screens. A pure read of `Level` — see `GameState::outcome`.
#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
pub fn check_level_outcome(
    mut commands: Commands,
    level: Res<Level>,
    current_level: Res<CurrentLevel>,
    mut progress: ResMut<Progress>,
    mut next_state: ResMut<NextState<AppState>>,
) {
    match level.state.outcome() {
        LevelOutcome::Victory => {
            progress.0.mark_cleared(current_level.0);
            progress::save(progress.0);
            if current_level.0 == BABAK_I_LEVEL_COUNT - 1 {
                commands.insert_resource(PendingDialog {
                    dialog: resolution_dialog(),
                    outcome: DialogOutcome::EnterVictory,
                });
                next_state.set(AppState::Dialog);
            } else {
                next_state.set(AppState::Victory);
            }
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

const DIALOG_PORTRAIT_SIZE: Vec2 = Vec2::new(160.0, 160.0);
/// Margin kept between the dialog block and the window's left/right edges.
const DIALOG_MARGIN: f32 = 32.0;
/// Gap between the portrait's right edge and the speaker/body text block.
const DIALOG_TEXT_GAP: f32 = 20.0;
/// Caps how far left the portrait moves on a wide window, so the dialog
/// keeps roughly its original look at common resolutions instead of
/// drifting toward the far edge of an ultrawide window.
const DIALOG_PORTRAIT_MAX_LEFT: f32 = -260.0;

fn portrait_color(color: (u8, u8, u8)) -> Color {
    Color::srgb_u8(color.0, color.1, color.2)
}

/// Dialog layout derived from the window's current half-extent. Replaces
/// the old fixed `DIALOG_PORTRAIT_X`/`DIALOG_TEXT_X` pixel constants so the
/// portrait/speaker/body block stays inside the window at any size, and the
/// body text has a concrete width to wrap against.
struct DialogLayout {
    portrait_x: f32,
    text_x: f32,
    text_wrap_width: f32,
}

fn dialog_layout(half: Vec2) -> DialogLayout {
    let portrait_half_w = DIALOG_PORTRAIT_SIZE.x / 2.0;
    let portrait_x = (-half.x + DIALOG_MARGIN + portrait_half_w).max(DIALOG_PORTRAIT_MAX_LEFT);
    let text_x = portrait_x + portrait_half_w + DIALOG_TEXT_GAP;
    let text_wrap_width = (half.x - DIALOG_MARGIN - text_x).max(120.0);
    DialogLayout {
        portrait_x,
        text_x,
        text_wrap_width,
    }
}

/// `OnEnter(AppState::Dialog)`: renders the current line of `PendingDialog`
/// as a portrait quad plus speaker/line text, following the same
/// hand-rolled-`Sprite`-and-`Text2d` idiom as every other screen in this
/// module. Panics if entered without a `PendingDialog` inserted — that would
/// be a caller bug in `screens.rs`, not a runtime condition to recover from.
#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
pub fn spawn_dialog_screen(
    mut commands: Commands,
    pending: Res<PendingDialog>,
    windows: Query<&Window>,
) {
    let line = pending
        .dialog
        .current_line()
        .expect("AppState::Dialog entered with an already-finished dialog");
    let layout = dialog_layout(window_half_extent(&windows));

    commands.spawn((
        Sprite {
            color: portrait_color(line.portrait_color),
            custom_size: Some(DIALOG_PORTRAIT_SIZE),
            ..default()
        },
        Transform::from_xyz(layout.portrait_x, 20.0, 0.0),
        DialogUi,
        DialogPortrait,
    ));
    commands.spawn((
        Text2d::new(line.speaker),
        TextFont {
            font_size: 22.0,
            ..default()
        },
        TextColor(Color::WHITE),
        Anchor::CenterLeft,
        Transform::from_xyz(layout.text_x, 90.0, 1.0),
        DialogUi,
        DialogSpeakerText,
    ));
    commands.spawn((
        Text2d::new(line.text),
        TextFont {
            font_size: 20.0,
            ..default()
        },
        TextColor(Color::WHITE),
        Anchor::TopLeft,
        TextBounds::new_horizontal(layout.text_wrap_width),
        Transform::from_xyz(layout.text_x, 40.0, 1.0),
        DialogUi,
        DialogLineText,
    ));
    commands.spawn((
        Text2d::new("(klik untuk lanjut)"),
        TextFont {
            font_size: 16.0,
            ..default()
        },
        TextColor(Color::srgb(0.7, 0.7, 0.7)),
        Transform::from_xyz(0.0, -140.0, 1.0),
        DialogUi,
    ));
}

/// Keeps the dialog box inside the window if it's resized mid-conversation —
/// bails out immediately on a frame with no resize, and independently of
/// `handle_dialog_click` since one reacts to clicks, the other to resizes.
#[allow(clippy::type_complexity)] // disjoint marker-filtered queries, same idiom as handle_dialog_click
pub fn reposition_dialog_on_resize(
    mut resize_events: EventReader<WindowResized>,
    windows: Query<&Window>,
    mut portraits: Query<
        &mut Transform,
        (
            With<DialogPortrait>,
            Without<DialogSpeakerText>,
            Without<DialogLineText>,
        ),
    >,
    mut speaker_text: Query<
        &mut Transform,
        (
            With<DialogSpeakerText>,
            Without<DialogPortrait>,
            Without<DialogLineText>,
        ),
    >,
    mut line_text: Query<
        (&mut Transform, &mut TextBounds),
        (
            With<DialogLineText>,
            Without<DialogPortrait>,
            Without<DialogSpeakerText>,
        ),
    >,
) {
    if resize_events.read().next().is_none() {
        return;
    }
    let layout = dialog_layout(window_half_extent(&windows));
    if let Ok(mut transform) = portraits.single_mut() {
        transform.translation.x = layout.portrait_x;
    }
    if let Ok(mut transform) = speaker_text.single_mut() {
        transform.translation.x = layout.text_x;
    }
    if let Ok((mut transform, mut bounds)) = line_text.single_mut() {
        transform.translation.x = layout.text_x;
        *bounds = TextBounds::new_horizontal(layout.text_wrap_width);
    }
}

/// Any left click anywhere advances the dialog — this is a narrative box,
/// not a multi-choice menu, so unlike `click_world_position`'s users
/// elsewhere in this module there's no hit-test target for the player to
/// aim at.
#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
#[allow(clippy::too_many_arguments)] // Bevy systems take one param per resource/query, not a struct
pub fn handle_dialog_click(
    mut commands: Commands,
    mouse: Res<ButtonInput<MouseButton>>,
    mut pending: ResMut<PendingDialog>,
    mut next_state: ResMut<NextState<AppState>>,
    mut portraits: Query<&mut Sprite, With<DialogPortrait>>,
    mut speaker_text: Query<&mut Text2d, (With<DialogSpeakerText>, Without<DialogLineText>)>,
    mut line_text: Query<&mut Text2d, (With<DialogLineText>, Without<DialogSpeakerText>)>,
) {
    if !mouse.just_pressed(MouseButton::Left) {
        return;
    }
    pending.dialog.advance();
    if pending.dialog.is_finished() {
        match pending.outcome {
            DialogOutcome::EnterPlaying => next_state.set(AppState::Playing),
            DialogOutcome::EnterVictory => next_state.set(AppState::Victory),
        }
        commands.remove_resource::<PendingDialog>();
        return;
    }
    let line = pending
        .dialog
        .current_line()
        .expect("just advanced a non-finished dialog, so a current line must exist");
    if let Ok(mut sprite) = portraits.single_mut() {
        sprite.color = portrait_color(line.portrait_color);
    }
    if let Ok(mut text) = speaker_text.single_mut() {
        *text = Text2d::new(line.speaker);
    }
    if let Ok(mut text) = line_text.single_mut() {
        *text = Text2d::new(line.text);
    }
}

/// `OnExit(AppState::Dialog)`.
pub fn despawn_dialog_screen(mut commands: Commands, query: Query<Entity, With<DialogUi>>) {
    for entity in &query {
        commands.entity(entity).despawn();
    }
}
