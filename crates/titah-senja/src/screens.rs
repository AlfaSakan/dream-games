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
    AppState, BuildOptionButton, BuildSelectionUi, BuildingInfoPanel, BuildingInfoUi,
    BuildingSelectionPanel, BuildingSellButton, BuildingUpgradeButton, ClickableSize, CurrentLevel,
    DialogLineText, DialogNameplateBorder, DialogNameplateFill, DialogPanelBorder, DialogPanelFill,
    DialogPortrait, DialogPromptText, DialogSpeakerText, DialogUi, EndScreenUi,
    HoveredBuildOption, Level, LevelSelectUi, PlayingUi, Progress, WiraInfoPanel, WiraInfoUi,
    WiraMoveButton, WiraSelected,
};
use crate::dialog::{DialogOutcome, PendingDialog, recruitment_dialog, resolution_dialog};
use crate::game::{
    LevelOutcome, MAX_TOWER_TIER, POISON_DURATION_TICKS, PlacedTower, Rank, SELL_REFUND_PERCENT,
    TowerKind, TowerStats, WIRA_ATTACK_DAMAGE, WIRA_ATTACK_RANGE, WiraState, tower_stats,
};
use crate::levels::{BABAK_I_LEVEL_COUNT, babak_1_levels};
use crate::progress;
use crate::render::{SCALE, tower_kind_label, window_half_extent};

/// Baseline size for every clickable region on the level-select and
/// victory/defeat screens, before `responsive_button_layout` scales it down
/// to fit a smaller window.
const BUTTON_SIZE: Vec2 = Vec2::new(320.0 * SCALE, 80.0 * SCALE);
const BUTTON_GAP: f32 = 24.0 * SCALE;
/// Margin kept between the button stack and the window's edges.
const BUTTON_MARGIN: f32 = 32.0 * SCALE;
/// Buttons/labels never shrink below this fraction of `BUTTON_SIZE`/their
/// baseline font size, so they stay legible on a tiny window.
const MIN_BUTTON_SCALE: f32 = 0.5;
/// Baseline label font size for a level-select card / end-screen button —
/// scales by the same factor as the button size.
const BUTTON_FONT_SIZE: f32 = 24.0 * SCALE;
/// Baseline font size for the victory/defeat screen's title.
const END_TITLE_FONT_SIZE: f32 = 48.0 * SCALE;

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

const DIALOG_PORTRAIT_SIZE: Vec2 = Vec2::new(160.0 * SCALE, 160.0 * SCALE);
/// Margin kept between the dialog panel and the window's left/right/bottom
/// edges — the panel spans the full window width minus this margin on each
/// side, and sits this far above the bottom edge.
const DIALOG_MARGIN: f32 = 32.0 * SCALE;
/// Fixed height of the bottom dialog panel, tall enough to frame the
/// nameplate plus a couple of wrapped body-text lines and the prompt.
const DIALOG_PANEL_HEIGHT: f32 = 200.0 * SCALE;
/// Fixed height of the build-selection panel specifically — taller than
/// [`DIALOG_PANEL_HEIGHT`] to give its horizontal row of archetype buttons
/// room to breathe below the "Pilih Bangunan" title.
const BUILD_SELECTION_PANEL_HEIGHT: f32 = 260.0 * SCALE;
/// Space kept between the panel's border and the name/body/prompt text it
/// encloses.
const DIALOG_PANEL_PADDING: f32 = 24.0 * SCALE;
/// Border thickness, in world units, for both the dialog panel and the
/// speaker nameplate — the visible border is the gap between each pair's
/// larger (border-colored) and smaller (fill-colored) `Sprite`.
const DIALOG_BORDER_WIDTH: f32 = 3.0 * SCALE;
const DIALOG_PANEL_FILL_COLOR: Color = Color::srgb(0.1, 0.1, 0.15);
const DIALOG_PANEL_BORDER_COLOR: Color = Color::srgb(0.5, 0.5, 0.6);
const DIALOG_NAMEPLATE_FILL_COLOR: Color = Color::srgb(0.18, 0.18, 0.26);
const DIALOG_NAMEPLATE_BORDER_COLOR: Color = Color::srgb(0.6, 0.6, 0.72);
const DIALOG_NAMEPLATE_HEIGHT: f32 = 34.0 * SCALE;
/// Rough per-character width used to size the nameplate to the speaker's
/// name, since no text-measurement API is available outside `bevy_text`'s
/// internals — consistent with this crate's existing placeholder-art idiom.
const DIALOG_NAMEPLATE_CHAR_WIDTH: f32 = 13.0 * SCALE;
const DIALOG_NAMEPLATE_H_PADDING: f32 = 24.0 * SCALE;
const DIALOG_NAMEPLATE_MIN_WIDTH: f32 = 90.0 * SCALE;
/// Gap between the nameplate's bottom edge and the body text below it.
const DIALOG_BODY_TEXT_GAP: f32 = 16.0 * SCALE;

/// Z stack for the three `Playing`-state bottom panels (build-selection,
/// building info, Wira info), which render alongside the live grid rather
/// than replacing it like the narrative dialog screen does. Must clear
/// every world-space Z in `render.rs` (`WIRA_Z` = 1.5 is the highest) so a
/// tower/enemy/Wira standing on a grid cell the panel now covers never
/// renders in front of it.
const PLAYING_PANEL_BORDER_Z: f32 = 2.0;
const PLAYING_PANEL_FILL_Z: f32 = 2.1;
const PLAYING_PANEL_CONTENT_Z: f32 = 2.2;
/// Button label text, drawn on top of its own button sprite.
const PLAYING_PANEL_CONTENT_TOP_Z: f32 = 2.3;

fn portrait_color(color: (u8, u8, u8)) -> Color {
    Color::srgb_u8(color.0, color.1, color.2)
}

/// Dialog layout derived from the window's current half-extent: a
/// bottom-anchored, (nearly) full-width panel with the portrait sitting
/// outside it, flush above its top-left corner, and the nameplate/body/
/// prompt text laid out inside it, top-left anchored.
struct DialogLayout {
    portrait_center: Vec2,
    name_anchor_x: f32,
    name_top_y: f32,
    text_x: f32,
    text_top_y: f32,
    text_wrap_width: f32,
    prompt_pos: Vec2,
    panel_center: Vec2,
    panel_size: Vec2,
}

fn dialog_layout(half: Vec2) -> DialogLayout {
    dialog_layout_with_height(half, DIALOG_PANEL_HEIGHT)
}

/// [`dialog_layout`] parameterized on panel height, so callers that need a
/// taller (or shorter) bottom panel than [`DIALOG_PANEL_HEIGHT`] — currently
/// just the build-selection panel — can reuse the same geometry.
fn dialog_layout_with_height(half: Vec2, height: f32) -> DialogLayout {
    let panel_size = Vec2::new(2.0 * half.x - 2.0 * DIALOG_MARGIN, height);
    let panel_center = Vec2::new(0.0, -half.y + DIALOG_MARGIN + panel_size.y / 2.0);
    let panel_left = panel_center.x - panel_size.x / 2.0;
    let panel_top = panel_center.y + panel_size.y / 2.0;
    let panel_bottom = panel_center.y - panel_size.y / 2.0;

    let portrait_center = Vec2::new(
        panel_left + DIALOG_PORTRAIT_SIZE.x / 2.0,
        panel_top + DIALOG_BORDER_WIDTH + DIALOG_PORTRAIT_SIZE.y / 2.0,
    );

    let name_anchor_x = panel_left + DIALOG_PANEL_PADDING;
    let name_top_y = panel_top - DIALOG_PANEL_PADDING;

    let text_x = panel_left + DIALOG_PANEL_PADDING;
    let text_top_y = name_top_y - DIALOG_NAMEPLATE_HEIGHT - DIALOG_BODY_TEXT_GAP;
    let text_wrap_width = panel_size.x - 2.0 * DIALOG_PANEL_PADDING;

    let prompt_pos = Vec2::new(
        panel_center.x + panel_size.x / 2.0 - DIALOG_PANEL_PADDING,
        panel_bottom + DIALOG_PANEL_PADDING,
    );

    DialogLayout {
        portrait_center,
        name_anchor_x,
        name_top_y,
        text_x,
        text_top_y,
        text_wrap_width,
        prompt_pos,
        panel_center,
        panel_size,
    }
}

/// The speaker nameplate's fill size, derived from the speaker name's
/// length (see `DIALOG_NAMEPLATE_CHAR_WIDTH`'s doc comment).
#[allow(clippy::cast_precision_loss)] // speaker names are a handful of chars, far below f32's mantissa
fn nameplate_size(speaker: &str) -> Vec2 {
    let width = (speaker.chars().count() as f32)
        .mul_add(DIALOG_NAMEPLATE_CHAR_WIDTH, DIALOG_NAMEPLATE_H_PADDING);
    Vec2::new(
        width.max(DIALOG_NAMEPLATE_MIN_WIDTH),
        DIALOG_NAMEPLATE_HEIGHT,
    )
}

/// The nameplate's center point for a fill size of `size`, top-left
/// anchored at `(anchor_x, top_y)` — matching `DialogSpeakerText`'s
/// `Anchor::CenterLeft` at the same X and top edge at `top_y`.
fn nameplate_center(anchor_x: f32, top_y: f32, size: Vec2) -> Vec2 {
    Vec2::new(anchor_x + size.x / 2.0, top_y - size.y / 2.0)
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
    let name_size = nameplate_size(line.speaker);
    let name_center = nameplate_center(layout.name_anchor_x, layout.name_top_y, name_size);

    commands.spawn((
        Sprite {
            color: DIALOG_PANEL_BORDER_COLOR,
            custom_size: Some(layout.panel_size + Vec2::splat(2.0 * DIALOG_BORDER_WIDTH)),
            ..default()
        },
        Transform::from_translation(layout.panel_center.extend(-0.2)),
        DialogUi,
        DialogPanelBorder,
    ));
    commands.spawn((
        Sprite {
            color: DIALOG_PANEL_FILL_COLOR,
            custom_size: Some(layout.panel_size),
            ..default()
        },
        Transform::from_translation(layout.panel_center.extend(-0.1)),
        DialogUi,
        DialogPanelFill,
    ));
    commands.spawn((
        Sprite {
            color: portrait_color(line.portrait_color),
            custom_size: Some(DIALOG_PORTRAIT_SIZE),
            ..default()
        },
        Transform::from_translation(layout.portrait_center.extend(0.0)),
        DialogUi,
        DialogPortrait,
    ));
    commands.spawn((
        Sprite {
            color: DIALOG_NAMEPLATE_BORDER_COLOR,
            custom_size: Some(name_size + Vec2::splat(2.0 * DIALOG_BORDER_WIDTH)),
            ..default()
        },
        Transform::from_translation(name_center.extend(0.8)),
        DialogUi,
        DialogNameplateBorder,
    ));
    commands.spawn((
        Sprite {
            color: DIALOG_NAMEPLATE_FILL_COLOR,
            custom_size: Some(name_size),
            ..default()
        },
        Transform::from_translation(name_center.extend(0.9)),
        DialogUi,
        DialogNameplateFill,
    ));
    commands.spawn((
        Text2d::new(line.speaker),
        TextFont {
            font_size: 22.0 * SCALE,
            ..default()
        },
        TextColor(Color::WHITE),
        Anchor::CenterLeft,
        Transform::from_xyz(layout.name_anchor_x, name_center.y, 1.0),
        DialogUi,
        DialogSpeakerText,
    ));
    commands.spawn((
        Text2d::new(line.text),
        TextFont {
            font_size: 20.0 * SCALE,
            ..default()
        },
        TextColor(Color::WHITE),
        Anchor::TopLeft,
        TextBounds::new_horizontal(layout.text_wrap_width),
        Transform::from_xyz(layout.text_x, layout.text_top_y, 1.0),
        DialogUi,
        DialogLineText,
    ));
    commands.spawn((
        Text2d::new("(klik untuk lanjut)"),
        TextFont {
            font_size: 16.0 * SCALE,
            ..default()
        },
        TextColor(Color::srgb(0.7, 0.7, 0.7)),
        Anchor::BottomRight,
        Transform::from_translation(layout.prompt_pos.extend(1.0)),
        DialogUi,
        DialogPromptText,
    ));
}

/// Keeps the dialog box inside the window if it's resized mid-conversation —
/// bails out immediately on a frame with no resize, and independently of
/// `handle_dialog_click` since one reacts to clicks, the other to resizes.
#[allow(clippy::type_complexity)] // disjoint marker-filtered queries, same idiom as handle_dialog_click
#[allow(clippy::too_many_arguments)] // one query per dialog entity kind, matching this file's existing idiom
pub fn reposition_dialog_on_resize(
    mut resize_events: EventReader<WindowResized>,
    windows: Query<&Window>,
    mut portraits: Query<
        &mut Transform,
        (
            With<DialogPortrait>,
            Without<DialogSpeakerText>,
            Without<DialogLineText>,
            Without<DialogPanelBorder>,
            Without<DialogPanelFill>,
            Without<DialogNameplateBorder>,
            Without<DialogNameplateFill>,
        ),
    >,
    mut speaker_text: Query<
        &mut Transform,
        (
            With<DialogSpeakerText>,
            Without<DialogPortrait>,
            Without<DialogLineText>,
            Without<DialogPanelBorder>,
            Without<DialogPanelFill>,
            Without<DialogNameplateBorder>,
            Without<DialogNameplateFill>,
        ),
    >,
    mut line_text: Query<
        (&mut Transform, &mut TextBounds),
        (
            With<DialogLineText>,
            Without<DialogPortrait>,
            Without<DialogSpeakerText>,
            Without<DialogPanelBorder>,
            Without<DialogPanelFill>,
            Without<DialogNameplateBorder>,
            Without<DialogNameplateFill>,
        ),
    >,
    mut panel_border: Query<
        (&mut Transform, &mut Sprite),
        (With<DialogPanelBorder>, Without<DialogPanelFill>),
    >,
    mut panel_fill: Query<
        (&mut Transform, &mut Sprite),
        (With<DialogPanelFill>, Without<DialogPanelBorder>),
    >,
    mut nameplate_border: Query<
        (&mut Transform, &Sprite),
        (
            With<DialogNameplateBorder>,
            Without<DialogNameplateFill>,
            Without<DialogPanelBorder>,
            Without<DialogPanelFill>,
        ),
    >,
    mut nameplate_fill: Query<
        (&mut Transform, &Sprite),
        (
            With<DialogNameplateFill>,
            Without<DialogNameplateBorder>,
            Without<DialogPanelBorder>,
            Without<DialogPanelFill>,
        ),
    >,
    mut prompt_text: Query<
        &mut Transform,
        (
            With<DialogPromptText>,
            Without<DialogPortrait>,
            Without<DialogSpeakerText>,
            Without<DialogLineText>,
            Without<DialogPanelBorder>,
            Without<DialogPanelFill>,
            Without<DialogNameplateBorder>,
            Without<DialogNameplateFill>,
        ),
    >,
) {
    if resize_events.read().next().is_none() {
        return;
    }
    let layout = dialog_layout(window_half_extent(&windows));
    if let Ok(mut transform) = portraits.single_mut() {
        transform.translation.x = layout.portrait_center.x;
        transform.translation.y = layout.portrait_center.y;
    }
    // The nameplate's width depends on the speaker name's length, not the
    // window size, so only the shared name row's Y (from `layout`) and each
    // entity's centered X (from its own current width) need updating here.
    let name_center_y = layout.name_top_y - DIALOG_NAMEPLATE_HEIGHT / 2.0;
    if let Ok(mut transform) = speaker_text.single_mut() {
        transform.translation.x = layout.name_anchor_x;
        transform.translation.y = name_center_y;
    }
    if let Ok((mut transform, mut bounds)) = line_text.single_mut() {
        transform.translation.x = layout.text_x;
        transform.translation.y = layout.text_top_y;
        *bounds = TextBounds::new_horizontal(layout.text_wrap_width);
    }
    if let Ok((mut transform, mut sprite)) = panel_border.single_mut() {
        transform.translation.x = layout.panel_center.x;
        transform.translation.y = layout.panel_center.y;
        sprite.custom_size = Some(layout.panel_size + Vec2::splat(2.0 * DIALOG_BORDER_WIDTH));
    }
    if let Ok((mut transform, mut sprite)) = panel_fill.single_mut() {
        transform.translation.x = layout.panel_center.x;
        transform.translation.y = layout.panel_center.y;
        sprite.custom_size = Some(layout.panel_size);
    }
    if let Ok((mut transform, sprite)) = nameplate_fill.single_mut() {
        let width = sprite.custom_size.map_or(0.0, |size| size.x);
        transform.translation.x = layout.name_anchor_x + width / 2.0;
        transform.translation.y = name_center_y;
    }
    if let Ok((mut transform, sprite)) = nameplate_border.single_mut() {
        // The border's stored width includes the border padding added at
        // spawn time, so undo it to recover the same logical width the fill
        // sprite uses, keeping both sprites centered on the same point.
        let width = sprite.custom_size.map_or(0.0, |size| size.x) - 2.0 * DIALOG_BORDER_WIDTH;
        transform.translation.x = layout.name_anchor_x + width / 2.0;
        transform.translation.y = name_center_y;
    }
    if let Ok(mut transform) = prompt_text.single_mut() {
        transform.translation.x = layout.prompt_pos.x;
        transform.translation.y = layout.prompt_pos.y;
    }
}

/// Any left click anywhere advances the dialog — this is a narrative box,
/// not a multi-choice menu, so unlike `click_world_position`'s users
/// elsewhere in this module there's no hit-test target for the player to
/// aim at.
#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
#[allow(clippy::too_many_arguments)] // Bevy systems take one param per resource/query, not a struct
#[allow(clippy::type_complexity)] // disjoint marker-filtered queries, same idiom as reposition_dialog_on_resize
pub fn handle_dialog_click(
    mut commands: Commands,
    mouse: Res<ButtonInput<MouseButton>>,
    mut pending: ResMut<PendingDialog>,
    mut next_state: ResMut<NextState<AppState>>,
    mut portraits: Query<&mut Sprite, With<DialogPortrait>>,
    mut speaker_text: Query<
        (&mut Text2d, &Transform),
        (With<DialogSpeakerText>, Without<DialogLineText>),
    >,
    mut line_text: Query<&mut Text2d, (With<DialogLineText>, Without<DialogSpeakerText>)>,
    mut nameplate_border: Query<
        (&mut Transform, &mut Sprite),
        (
            With<DialogNameplateBorder>,
            Without<DialogNameplateFill>,
            Without<DialogPortrait>,
            Without<DialogSpeakerText>,
        ),
    >,
    mut nameplate_fill: Query<
        (&mut Transform, &mut Sprite),
        (
            With<DialogNameplateFill>,
            Without<DialogNameplateBorder>,
            Without<DialogPortrait>,
            Without<DialogSpeakerText>,
        ),
    >,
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
    if let Ok((mut text, transform)) = speaker_text.single_mut() {
        *text = Text2d::new(line.speaker);
        // `transform.translation.x` is the nameplate row's left anchor
        // (unaffected by a speaker change, only by a window resize), so only
        // the center X shifts here, matching each nameplate's new width; the
        // row's Y is untouched since the nameplate's height never changes.
        let name_size = nameplate_size(line.speaker);
        let center_x = transform.translation.x + name_size.x / 2.0;
        if let Ok((mut nameplate_transform, mut nameplate_sprite)) = nameplate_border.single_mut() {
            nameplate_transform.translation.x = center_x;
            nameplate_sprite.custom_size = Some(name_size + Vec2::splat(2.0 * DIALOG_BORDER_WIDTH));
        }
        if let Ok((mut nameplate_transform, mut nameplate_sprite)) = nameplate_fill.single_mut() {
            nameplate_transform.translation.x = center_x;
            nameplate_sprite.custom_size = Some(name_size);
        }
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

/// Size of the building info panel's Upgrade/Jual buttons (and the Wira
/// info panel's Pindahkan button). Smaller than `BUTTON_SIZE` because two of
/// them stack inside the panel's fixed `DIALOG_PANEL_HEIGHT` rather than
/// owning a whole screen.
const BUILDING_BUTTON_SIZE: Vec2 = Vec2::new(200.0 * SCALE, 52.0 * SCALE);
const BUILDING_BUTTON_GAP: f32 = 12.0 * SCALE;
const BUILDING_BUTTON_FONT_SIZE: f32 = 20.0 * SCALE;
/// Floor size for the build-selection panel's three archetype buttons —
/// wider/taller than `BUILDING_BUTTON_SIZE` so the two-line label
/// (`build_option_label`) fits without overflowing into the next button.
/// [`build_option_button_size`] grows past this floor for longer labels
/// (e.g. Menara Sumpitan's extra poison line), and
/// `spawn_build_selection_panel` applies the resulting max size to all
/// three buttons uniformly so the row stays visually even.
const BUILD_OPTION_BUTTON_SIZE: Vec2 = Vec2::new(280.0 * SCALE, 88.0 * SCALE);
/// Rough per-character width for `BUILDING_BUTTON_FONT_SIZE`-sized text,
/// used by [`build_option_button_size`] — same placeholder-art idiom as
/// `DIALOG_NAMEPLATE_CHAR_WIDTH`, since no text-measurement API is
/// available outside `bevy_text`'s internals. Deliberately generous (real
/// glyphs average narrower than this): the box width also becomes
/// `TextBounds`'s wrap width in `spawn_build_option_button`, so
/// underestimating here lets a long line silently wrap into an unbudgeted
/// extra line and overflow the box's bottom edge instead of just leaving
/// unused side margin.
const BUILD_OPTION_CHAR_WIDTH: f32 = 12.5 * SCALE;
/// Total horizontal padding `build_option_button_size` adds around a
/// label's longest line, and `spawn_build_option_button` splits evenly
/// between the `TextBounds` inset and the left inset of the top-left
/// anchored label text.
const BUILD_OPTION_H_PADDING: f32 = 16.0 * SCALE;
/// Rough per-line height for `BUILDING_BUTTON_FONT_SIZE`-sized text, used by
/// [`build_option_button_size`] to grow a button past
/// `BUILD_OPTION_BUTTON_SIZE`'s height for labels with more than two lines.
const BUILD_OPTION_LINE_HEIGHT: f32 = 26.0 * SCALE;
/// Total vertical padding `build_option_button_size` adds around a label's
/// text block (tuned to reproduce `BUILD_OPTION_BUTTON_SIZE`'s existing
/// 88px height for today's two-line labels), and `spawn_build_option_button`
/// splits evenly into the top inset of the top-left anchored label text and
/// the breathing room left below it.
const BUILD_OPTION_V_PADDING: f32 = 36.0 * SCALE;
const BUILDING_UPGRADE_COLOR: Color = Color::srgb(0.25, 0.5, 0.3);
/// Upgrade button color once the tower is at `MAX_TOWER_TIER` or the player
/// can't afford the next tier — the button is still drawn (so the panel's
/// layout doesn't jump) but clicking it is a no-op `upgrade_tower` rejection.
const BUILDING_UPGRADE_DISABLED_COLOR: Color = Color::srgb(0.28, 0.28, 0.3);
/// The building info panel's "Jual" (sell) button color — a distinct muted
/// red/brown so it doesn't read as another shade of the upgrade button.
const SELL_BUTTON_COLOR: Color = Color::srgb(0.55, 0.25, 0.2);

/// `count` button centers stacked against the panel's right edge, evenly
/// spaced and vertically centered as a group — the shared layout both
/// [`building_button_positions`] (2: Upgrade/Jual) and
/// [`spawn_build_selection_panel`] (one per `TowerKind`) build on.
#[allow(clippy::cast_precision_loss)] // button count is tiny (currently 4), far below f32's mantissa
fn stacked_button_positions(layout: &DialogLayout, count: usize) -> Vec<Vec2> {
    let x = layout.panel_center.x + layout.panel_size.x / 2.0
        - DIALOG_PANEL_PADDING
        - BUILDING_BUTTON_SIZE.x / 2.0;
    let step = BUILDING_BUTTON_SIZE.y + BUILDING_BUTTON_GAP;
    let top_offset = step * (count.saturating_sub(1) as f32) / 2.0;
    (0..count)
        .map(|i| Vec2::new(x, layout.panel_center.y + top_offset - step * i as f32))
        .collect()
}

/// Where the info panel's two buttons (Upgrade/Jual) sit inside a panel
/// laid out by [`dialog_layout`]. See [`stacked_button_positions`].
fn building_button_positions(layout: &DialogLayout) -> (Vec2, Vec2) {
    let positions = stacked_button_positions(layout, 2);
    (positions[0], positions[1])
}

/// The panel's stats body — tier, combat numbers, and what the next tier
/// costs — phrased in the same Indonesian domain vocabulary as the HUD.
fn building_info_text(tower: &PlacedTower) -> String {
    let stats = tower_stats(tower.kind, tower.tier);
    let damage = stats.damage;
    let range = stats.range;
    let tier = tower.tier;
    let description = tower.kind.description();
    let poison = poison_stat_line(tower.kind, tower.tier);
    let splash = splash_stat_line(tower.kind, tower.tier);
    let next = match tower.kind.upgrade_cost(tower.tier) {
        Some(cost) => format!("Biaya naik tingkat: {cost} Emas"),
        None => "Sudah tingkat maksimal".to_string(),
    };
    format!(
        "{description}\n\
         Tingkat: {tier}/{MAX_TOWER_TIER}\n\
         Damage: {damage}   Jangkauan: {range}{poison}{splash}\n\
         {next}"
    )
}

/// A `\nRacun: ...` line describing `kind`'s poison damage-over-time at
/// `tier` (see [`TowerKind::poison_magnitude`]), or an empty string for
/// archetypes without one — shared by [`building_info_text`] and
/// [`build_option_label`] so Menara Sumpitan's `DoT` (its actual power,
/// given its deliberately low instant [`TowerKind::base_damage`]) isn't
/// invisible in either panel.
fn poison_stat_line(kind: TowerKind, tier: u8) -> String {
    match kind.poison_magnitude(tier) {
        Some(magnitude) => format!("\nRacun: {magnitude}/tick selama {POISON_DURATION_TICKS} tick"),
        None => String::new(),
    }
}

/// A `\nLedakan: ...` line describing `kind`'s splash radius at `tier` (see
/// [`TowerKind::splash_radius`]), or an empty string for archetypes without
/// one — the [`poison_stat_line`] sibling for Menara Lantaka, whose breadth
/// (not its per-hit [`TowerKind::base_damage`]) is its actual power.
fn splash_stat_line(kind: TowerKind, tier: u8) -> String {
    match kind.splash_radius(tier) {
        Some(radius) => format!("\nLedakan: radius {radius}"),
        None => String::new(),
    }
}

fn spawn_building_button(
    commands: &mut Commands,
    label: &str,
    color: Color,
    center: Vec2,
    marker: impl Bundle,
) {
    commands.spawn((
        Sprite {
            color,
            custom_size: Some(BUILDING_BUTTON_SIZE),
            ..default()
        },
        Transform::from_translation(center.extend(PLAYING_PANEL_CONTENT_Z)),
        BuildingInfoUi,
        PlayingUi,
        ClickableSize(BUILDING_BUTTON_SIZE),
        marker,
    ));
    commands.spawn((
        Text2d::new(label),
        TextFont {
            font_size: BUILDING_BUTTON_FONT_SIZE,
            ..default()
        },
        TextColor(Color::WHITE),
        Transform::from_translation(center.extend(PLAYING_PANEL_CONTENT_TOP_Z)),
        BuildingInfoUi,
        PlayingUi,
    ));
}

/// Draws the whole panel for `tower`, reusing [`dialog_layout`] so it lands
/// in the same bottom, (nearly) full-width band the narrative dialog uses —
/// the player already reads that strip as "the game talking to me". Every
/// entity also carries `PlayingUi` so leaving `Playing` with the panel open
/// tears it down along with the rest of the screen.
fn spawn_building_info_panel(
    commands: &mut Commands,
    tower: &PlacedTower,
    emas: u32,
    windows: &Query<&Window>,
) {
    let layout = dialog_layout(window_half_extent(windows));
    let (upgrade_center, sell_center) = building_button_positions(&layout);
    // The stats body stops short of the button column so long lines can't
    // wrap underneath the buttons.
    let text_wrap_width =
        (layout.text_wrap_width - BUILDING_BUTTON_SIZE.x - 2.0 * DIALOG_PANEL_PADDING).max(120.0);

    commands.spawn((
        Sprite {
            color: DIALOG_PANEL_BORDER_COLOR,
            custom_size: Some(layout.panel_size + Vec2::splat(2.0 * DIALOG_BORDER_WIDTH)),
            ..default()
        },
        Transform::from_translation(layout.panel_center.extend(PLAYING_PANEL_BORDER_Z)),
        BuildingInfoUi,
        PlayingUi,
    ));
    commands.spawn((
        Sprite {
            color: DIALOG_PANEL_FILL_COLOR,
            custom_size: Some(layout.panel_size),
            ..default()
        },
        Transform::from_translation(layout.panel_center.extend(PLAYING_PANEL_FILL_Z)),
        BuildingInfoUi,
        PlayingUi,
    ));
    commands.spawn((
        Text2d::new(tower_kind_label(tower.kind)),
        TextFont {
            font_size: 24.0 * SCALE,
            ..default()
        },
        TextColor(Color::WHITE),
        Anchor::TopLeft,
        Transform::from_xyz(layout.name_anchor_x, layout.name_top_y, PLAYING_PANEL_CONTENT_Z),
        BuildingInfoUi,
        PlayingUi,
    ));
    commands.spawn((
        Text2d::new(building_info_text(tower)),
        TextFont {
            font_size: 20.0 * SCALE,
            ..default()
        },
        TextColor(Color::WHITE),
        Anchor::TopLeft,
        TextBounds::new_horizontal(text_wrap_width),
        Transform::from_xyz(layout.text_x, layout.text_top_y, PLAYING_PANEL_CONTENT_Z),
        BuildingInfoUi,
        PlayingUi,
    ));

    let upgradable = tower.kind.upgrade_cost(tower.tier).is_some_and(|cost| emas >= cost);
    let upgrade_color = if upgradable {
        BUILDING_UPGRADE_COLOR
    } else {
        BUILDING_UPGRADE_DISABLED_COLOR
    };
    spawn_building_button(
        commands,
        "Naikkan Tingkat",
        upgrade_color,
        upgrade_center,
        BuildingUpgradeButton,
    );
    let refund = tower.emas_spent * SELL_REFUND_PERCENT / 100;
    spawn_building_button(
        commands,
        &format!("Jual (+{refund} Emas)"),
        SELL_BUTTON_COLOR,
        sell_center,
        BuildingSellButton,
    );
}

/// Rebuilds the building info panel whenever it opens, closes, the window
/// resizes, or `GameState` changes — the last one so an upgrade bought from
/// inside the panel immediately shows its new tier and cost. Follows
/// `sync::sync_towers`'s despawn-everything-and-respawn pattern rather than
/// updating text in place, since the panel is a handful of entities rebuilt
/// at most a couple of times a second.
#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
pub fn sync_building_info_panel(
    mut commands: Commands,
    mut resize_events: EventReader<WindowResized>,
    panel: Res<BuildingInfoPanel>,
    level: Res<Level>,
    windows: Query<&Window>,
    existing: Query<Entity, With<BuildingInfoUi>>,
) {
    let resized = resize_events.read().next().is_some();
    if !resized && !panel.is_changed() && !level.is_changed() {
        return;
    }
    for entity in &existing {
        commands.entity(entity).despawn();
    }
    let Some(cell) = panel.0 else {
        return;
    };
    let Some(tower) = level.state.tower_at(cell) else {
        return;
    };
    spawn_building_info_panel(&mut commands, tower, level.state.emas, &windows);
}

/// Routes a click while the building info panel is open: Naikkan Tingkat
/// buys the next tier (the panel stays open so the player sees the new
/// numbers), Jual sells the tower and closes the panel (there is no longer a
/// tower to describe), and a click anywhere outside the panel closes it
/// without selling. Runs before `input::handle_grid_click`, whose panel
/// guard keeps the same click from also hitting the grid underneath.
#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
#[allow(clippy::too_many_arguments)] // Bevy systems take one param per resource/query, not a struct
pub fn handle_building_info_click(
    mouse: Res<ButtonInput<MouseButton>>,
    windows: Query<&Window>,
    cameras: Query<(&Camera, &GlobalTransform)>,
    upgrade_buttons: Query<(&Transform, &ClickableSize), With<BuildingUpgradeButton>>,
    sell_buttons: Query<(&Transform, &ClickableSize), With<BuildingSellButton>>,
    mut panel: ResMut<BuildingInfoPanel>,
    mut level: ResMut<Level>,
) {
    let Some(cell) = panel.0 else {
        return;
    };
    let Some(point) = click_world_position(&mouse, &windows, &cameras) else {
        return;
    };
    for (transform, size) in &upgrade_buttons {
        if rect_contains(transform.translation.truncate(), size.0, point) {
            // Same `bypass_change_detection` reasoning as
            // `input::handle_grid_click`: a rejected upgrade (max tier, or
            // not enough Emas) mutates nothing, so it must not mark `Level`
            // changed and trigger a pointless redraw of every sprite.
            let mutated = level
                .bypass_change_detection()
                .state
                .upgrade_tower(cell)
                .is_ok();
            if mutated {
                level.set_changed();
            }
            return;
        }
    }
    for (transform, size) in &sell_buttons {
        if rect_contains(transform.translation.truncate(), size.0, point) {
            let sold = level
                .bypass_change_detection()
                .state
                .sell_tower(cell)
                .is_ok();
            if sold {
                level.set_changed();
                panel.0 = None;
            }
            return;
        }
    }
    let layout = dialog_layout(window_half_extent(&windows));
    if !rect_contains(layout.panel_center, layout.panel_size, point) {
        panel.0 = None;
    }
}

/// Where the Wira info panel's single "Pindahkan" button sits: the same
/// button-column x as the building info panel's pair
/// ([`building_button_positions`]), but vertically centered on the panel
/// since there's only one button instead of two stacked.
fn wira_button_position(layout: &DialogLayout) -> Vec2 {
    let x = layout.panel_center.x + layout.panel_size.x / 2.0
        - DIALOG_PANEL_PADDING
        - BUILDING_BUTTON_SIZE.x / 2.0;
    Vec2::new(x, layout.panel_center.y)
}

/// The Wira info panel's stats body: his automatic attack's damage/range and
/// cooldown status, in the same vocabulary as [`building_info_text`].
fn wira_info_text(wira: &WiraState) -> String {
    let damage = WIRA_ATTACK_DAMAGE;
    let range = WIRA_ATTACK_RANGE;
    let status = if wira.skill_cooldown > 0 {
        format!("Cooldown: {} tick", wira.skill_cooldown)
    } else {
        "Siap menyerang".to_string()
    };
    format!("Damage: {damage}   Jangkauan: {range}\n{status}")
}

/// Draws the Wira info panel, reusing [`dialog_layout`] like
/// [`spawn_building_info_panel`] so it lands in the same bottom band. Unlike
/// the tower panel's Upgrade/Jual pair, Wira only offers one action
/// ("Pindahkan", which arms move-mode — see `handle_wira_info_click`).
fn spawn_wira_info_panel(commands: &mut Commands, wira: &WiraState, windows: &Query<&Window>) {
    let layout = dialog_layout(window_half_extent(windows));
    let button_center = wira_button_position(&layout);
    let text_wrap_width =
        (layout.text_wrap_width - BUILDING_BUTTON_SIZE.x - 2.0 * DIALOG_PANEL_PADDING).max(120.0);

    commands.spawn((
        Sprite {
            color: DIALOG_PANEL_BORDER_COLOR,
            custom_size: Some(layout.panel_size + Vec2::splat(2.0 * DIALOG_BORDER_WIDTH)),
            ..default()
        },
        Transform::from_translation(layout.panel_center.extend(PLAYING_PANEL_BORDER_Z)),
        WiraInfoUi,
        PlayingUi,
    ));
    commands.spawn((
        Sprite {
            color: DIALOG_PANEL_FILL_COLOR,
            custom_size: Some(layout.panel_size),
            ..default()
        },
        Transform::from_translation(layout.panel_center.extend(PLAYING_PANEL_FILL_Z)),
        WiraInfoUi,
        PlayingUi,
    ));
    commands.spawn((
        Text2d::new("Wira"),
        TextFont {
            font_size: 24.0 * SCALE,
            ..default()
        },
        TextColor(Color::WHITE),
        Anchor::TopLeft,
        Transform::from_xyz(layout.name_anchor_x, layout.name_top_y, PLAYING_PANEL_CONTENT_Z),
        WiraInfoUi,
        PlayingUi,
    ));
    commands.spawn((
        Text2d::new(wira_info_text(wira)),
        TextFont {
            font_size: 20.0 * SCALE,
            ..default()
        },
        TextColor(Color::WHITE),
        Anchor::TopLeft,
        TextBounds::new_horizontal(text_wrap_width),
        Transform::from_xyz(layout.text_x, layout.text_top_y, PLAYING_PANEL_CONTENT_Z),
        WiraInfoUi,
        PlayingUi,
    ));

    spawn_building_button(
        commands,
        "Pindahkan",
        BUILDING_UPGRADE_COLOR,
        button_center,
        WiraMoveButton,
    );
}

/// Rebuilds the Wira info panel whenever it opens, closes, the window
/// resizes, or `GameState` changes — the last one so the cooldown readout
/// stays live tick-to-tick. Mirrors `sync_building_info_panel`'s
/// despawn-everything-and-respawn pattern.
#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
pub fn sync_wira_info_panel(
    mut commands: Commands,
    mut resize_events: EventReader<WindowResized>,
    panel: Res<WiraInfoPanel>,
    level: Res<Level>,
    windows: Query<&Window>,
    existing: Query<Entity, With<WiraInfoUi>>,
) {
    let resized = resize_events.read().next().is_some();
    if !resized && !panel.is_changed() && !level.is_changed() {
        return;
    }
    for entity in &existing {
        commands.entity(entity).despawn();
    }
    if !panel.0 {
        return;
    }
    spawn_wira_info_panel(&mut commands, &level.state.wira, &windows);
}

/// Routes a click while the Wira info panel is open: "Pindahkan" arms
/// move-mode (`WiraSelected`) and closes the panel so the next click on the
/// grid moves him, and a click anywhere else (including outside the panel)
/// just closes it, mirroring `handle_building_info_click`'s
/// outside-click-closes fallback. Runs before `input::handle_grid_click`,
/// whose panel guard keeps the same click from also hitting the grid
/// underneath.
#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
pub fn handle_wira_info_click(
    mouse: Res<ButtonInput<MouseButton>>,
    windows: Query<&Window>,
    cameras: Query<(&Camera, &GlobalTransform)>,
    move_buttons: Query<(&Transform, &ClickableSize), With<WiraMoveButton>>,
    mut panel: ResMut<WiraInfoPanel>,
    mut wira_selected: ResMut<WiraSelected>,
) {
    if !panel.0 {
        return;
    }
    let Some(point) = click_world_position(&mouse, &windows, &cameras) else {
        return;
    };
    for (transform, size) in &move_buttons {
        if rect_contains(transform.translation.truncate(), size.0, point) {
            wira_selected.0 = true;
            panel.0 = false;
            return;
        }
    }
    panel.0 = false;
}

/// Where the build-selection panel's `count` archetype buttons sit: a
/// horizontal row starting at the panel's left content edge (the same
/// `text_x` anchor the "Pilih Bangunan" title uses), vertically centered in
/// the body area below the title rather than hugging it — so a taller panel
/// doesn't just leave dead space between the row and the bottom border.
#[allow(clippy::cast_precision_loss)] // button count is tiny (currently 4), far below f32's mantissa
fn build_option_positions(layout: &DialogLayout, count: usize, button_size: Vec2) -> Vec<Vec2> {
    let panel_bottom = layout.panel_center.y - layout.panel_size.y / 2.0;
    let body_bottom = panel_bottom + DIALOG_PANEL_PADDING;
    let row_y = f32::midpoint(layout.text_top_y, body_bottom);
    let step = button_size.x + BUILDING_BUTTON_GAP;
    let first_x = layout.text_x + button_size.x / 2.0;
    (0..count)
        .map(|i| Vec2::new(first_x + step * i as f32, row_y))
        .collect()
}

/// A build-option button's label: archetype name plus tier-1 cost/damage/
/// range, in the same vocabulary as [`building_info_text`] and the HUD line
/// it replaces.
fn build_option_label(kind: TowerKind) -> String {
    let name = tower_kind_label(kind);
    let cost = kind.place_cost();
    let TowerStats { damage, range } = tower_stats(kind, 1);
    let poison = poison_stat_line(kind, 1);
    let splash = splash_stat_line(kind, 1);
    format!("{name}\n{cost} Emas — dmg {damage}, jangkauan {range}{poison}{splash}")
}

/// A build-option button's fill size, derived from its label — the same
/// rough per-character/per-line heuristic idiom as [`nameplate_size`],
/// floored at [`BUILD_OPTION_BUTTON_SIZE`]. Needed because some archetypes'
/// labels carry an extra stat line the others' don't (Menara Sumpitan's
/// poison, Menara Lantaka's splash — see `poison_stat_line` and
/// `splash_stat_line`), which the fixed floor size alone doesn't fit.
#[allow(clippy::cast_precision_loss)] // label lines/chars are a few dozen, far below f32's mantissa
fn build_option_button_size(label: &str) -> Vec2 {
    let longest_line = label.lines().map(|line| line.chars().count()).max().unwrap_or(0);
    let line_count = label.lines().count().max(1);
    let width = (longest_line as f32).mul_add(BUILD_OPTION_CHAR_WIDTH, BUILD_OPTION_H_PADDING);
    let height = (line_count as f32).mul_add(BUILD_OPTION_LINE_HEIGHT, BUILD_OPTION_V_PADDING);
    Vec2::new(width, height).max(BUILD_OPTION_BUTTON_SIZE)
}

fn spawn_build_option_button(
    commands: &mut Commands,
    label: &str,
    color: Color,
    center: Vec2,
    kind: TowerKind,
    size: Vec2,
) {
    commands.spawn((
        Sprite {
            color,
            custom_size: Some(size),
            ..default()
        },
        Transform::from_translation(center.extend(PLAYING_PANEL_CONTENT_Z)),
        BuildSelectionUi,
        PlayingUi,
        ClickableSize(size),
        BuildOptionButton(kind),
    ));
    let text_origin = center
        + Vec2::new(
            BUILD_OPTION_H_PADDING.mul_add(0.5, size.x * -0.5),
            BUILD_OPTION_V_PADDING.mul_add(-0.5, size.y * 0.5),
        );
    commands.spawn((
        Text2d::new(label),
        TextFont {
            font_size: BUILDING_BUTTON_FONT_SIZE,
            ..default()
        },
        TextColor(Color::WHITE),
        TextBounds::new_horizontal(size.x - BUILD_OPTION_H_PADDING),
        Anchor::TopLeft,
        Transform::from_translation(text_origin.extend(PLAYING_PANEL_CONTENT_TOP_Z)),
        BuildSelectionUi,
        PlayingUi,
    ));
}

/// Draws the build-selection panel for the empty cell just clicked, reusing
/// [`dialog_layout_with_height`]/[`build_option_positions`] like
/// [`spawn_building_info_panel`] so it lands in the same bottom band — one
/// button per `TowerKind`. The disabled color is only a preview:
/// `handle_build_selection_click` still calls `GameState::place_tower`,
/// which is the single source of truth for affordability/rank.
fn spawn_build_selection_panel(
    commands: &mut Commands,
    emas: u32,
    rank: Rank,
    windows: &Query<&Window>,
) {
    let kinds = [
        TowerKind::MenaraTombak,
        TowerKind::MenaraPemanah,
        TowerKind::MenaraSumpitan,
        TowerKind::MenaraLantaka,
    ];
    let labels = kinds.map(build_option_label);
    let button_size = labels
        .iter()
        .map(|label| build_option_button_size(label))
        .fold(BUILD_OPTION_BUTTON_SIZE, Vec2::max);

    let layout = dialog_layout_with_height(window_half_extent(windows), BUILD_SELECTION_PANEL_HEIGHT);
    let centers = build_option_positions(&layout, kinds.len(), button_size);

    commands.spawn((
        Sprite {
            color: DIALOG_PANEL_BORDER_COLOR,
            custom_size: Some(layout.panel_size + Vec2::splat(2.0 * DIALOG_BORDER_WIDTH)),
            ..default()
        },
        Transform::from_translation(layout.panel_center.extend(PLAYING_PANEL_BORDER_Z)),
        BuildSelectionUi,
        PlayingUi,
    ));
    commands.spawn((
        Sprite {
            color: DIALOG_PANEL_FILL_COLOR,
            custom_size: Some(layout.panel_size),
            ..default()
        },
        Transform::from_translation(layout.panel_center.extend(PLAYING_PANEL_FILL_Z)),
        BuildSelectionUi,
        PlayingUi,
    ));
    commands.spawn((
        Text2d::new("Pilih Bangunan"),
        TextFont {
            font_size: 24.0 * SCALE,
            ..default()
        },
        TextColor(Color::WHITE),
        Anchor::TopLeft,
        Transform::from_xyz(layout.name_anchor_x, layout.name_top_y, PLAYING_PANEL_CONTENT_Z),
        BuildSelectionUi,
        PlayingUi,
    ));

    for ((kind, label), center) in kinds.iter().zip(labels.iter()).zip(centers.iter()) {
        let color = if emas >= kind.place_cost() && rank >= kind.unlock_rank() {
            BUILDING_UPGRADE_COLOR
        } else {
            BUILDING_UPGRADE_DISABLED_COLOR
        };
        spawn_build_option_button(commands, label, color, *center, *kind, button_size);
    }
}

/// Rebuilds the build-selection panel whenever it opens, closes, the window
/// resizes, or `Level` changes (Emas changing can flip a button's
/// afford-preview color). Mirrors `sync_building_info_panel`'s
/// despawn-everything-and-respawn idiom.
#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
pub fn sync_build_selection_panel(
    mut commands: Commands,
    mut resize_events: EventReader<WindowResized>,
    panel: Res<BuildingSelectionPanel>,
    level: Res<Level>,
    windows: Query<&Window>,
    existing: Query<Entity, With<BuildSelectionUi>>,
) {
    let resized = resize_events.read().next().is_some();
    if !resized && !panel.is_changed() && !level.is_changed() {
        return;
    }
    for entity in &existing {
        commands.entity(entity).despawn();
    }
    if panel.0.is_none() {
        return;
    }
    spawn_build_selection_panel(&mut commands, level.state.emas, level.state.rank, &windows);
}

/// Routes a click while the build-selection panel is open: a build-option
/// button attempts `GameState::place_tower` for that archetype on the
/// pending cell — success closes this panel and opens `BuildingInfoPanel` on
/// the same cell, auto-focusing the tower just placed (a rejection, e.g. not
/// enough Emas, leaves both panels' state untouched so the player can pick
/// again); a click anywhere outside the panel closes it without building,
/// mirroring `handle_building_info_click`'s outside-click-closes fallback.
/// Runs before `input::handle_grid_click`, whose panel guard keeps the same
/// click from also hitting the grid underneath.
#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
#[allow(clippy::too_many_arguments)] // Bevy systems take one param per resource/query, not a struct
pub fn handle_build_selection_click(
    mouse: Res<ButtonInput<MouseButton>>,
    windows: Query<&Window>,
    cameras: Query<(&Camera, &GlobalTransform)>,
    buttons: Query<(&Transform, &ClickableSize, &BuildOptionButton)>,
    mut panel: ResMut<BuildingSelectionPanel>,
    mut info_panel: ResMut<BuildingInfoPanel>,
    mut level: ResMut<Level>,
) {
    let Some(cell) = panel.0 else {
        return;
    };
    let Some(point) = click_world_position(&mouse, &windows, &cameras) else {
        return;
    };
    for (transform, size, option) in &buttons {
        if rect_contains(transform.translation.truncate(), size.0, point) {
            // Same `bypass_change_detection` reasoning as
            // `input::handle_grid_click`: a rejected placement (unaffordable)
            // mutates nothing, so it must not mark `Level` changed.
            let placed = level
                .bypass_change_detection()
                .state
                .place_tower(cell, option.0)
                .is_ok();
            if placed {
                level.set_changed();
                panel.0 = None;
                info_panel.0 = Some(cell);
            }
            return;
        }
    }
    let layout = dialog_layout_with_height(window_half_extent(&windows), BUILD_SELECTION_PANEL_HEIGHT);
    if !rect_contains(layout.panel_center, layout.panel_size, point) {
        panel.0 = None;
    }
}

/// Tracks which build-selection button the cursor is currently over, with no
/// click required — `sync::sync_tower_range_indicator` reads this to preview
/// an archetype's range before the player commits to building it. Only does
/// anything while `BuildingSelectionPanel` is open; clears back to `None`
/// once it closes (or the cursor leaves the window) so a stale hover can't
/// leak into the next time the panel opens.
#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
pub fn track_build_option_hover(
    windows: Query<&Window>,
    cameras: Query<(&Camera, &GlobalTransform)>,
    panel: Res<BuildingSelectionPanel>,
    buttons: Query<(&Transform, &ClickableSize, &BuildOptionButton)>,
    mut hovered: ResMut<HoveredBuildOption>,
) {
    if panel.0.is_none() {
        if hovered.0.is_some() {
            hovered.0 = None;
        }
        return;
    }
    let Ok(window) = windows.single() else {
        return;
    };
    let Some(cursor) = window.cursor_position() else {
        if hovered.0.is_some() {
            hovered.0 = None;
        }
        return;
    };
    let Ok((camera, camera_transform)) = cameras.single() else {
        return;
    };
    let Ok(point) = camera.viewport_to_world_2d(camera_transform, cursor) else {
        return;
    };

    let new_hover = buttons
        .iter()
        .find(|(transform, size, _)| rect_contains(transform.translation.truncate(), size.0, point))
        .map(|(_, _, option)| option.0);

    if hovered.0 != new_hover {
        hovered.0 = new_hover;
    }
}
