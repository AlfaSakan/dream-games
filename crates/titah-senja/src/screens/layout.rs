use bevy::prelude::*;

use crate::render::SCALE;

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
pub(super) const BUTTON_FONT_SIZE: f32 = 24.0 * SCALE;

/// Scale factor + resulting size/gap for a vertical stack of `stack_len`
/// buttons at the given window half-extent, so the whole stack fits inside
/// the window both horizontally (button width) and vertically (total stack
/// height). Shared by level-select and victory/defeat spawning/resizing so
/// they scale identically.
#[allow(clippy::cast_precision_loss)] // stack_len is tiny (levels/buttons count), far below f32's mantissa
pub(super) fn responsive_button_layout(half: Vec2, stack_len: usize) -> (Vec2, f32, f32) {
    let available_width = (2.0 * half.x - 2.0 * BUTTON_MARGIN).max(1.0);
    let available_height = (2.0 * half.y - 2.0 * BUTTON_MARGIN).max(1.0);
    let baseline_stack_height =
        stack_len as f32 * BUTTON_SIZE.y + (stack_len.saturating_sub(1)) as f32 * BUTTON_GAP;
    let scale = (available_width / BUTTON_SIZE.x)
        .min(available_height / baseline_stack_height.max(1.0))
        .clamp(MIN_BUTTON_SCALE, 1.0);
    (BUTTON_SIZE * scale, BUTTON_GAP * scale, scale)
}

pub(super) fn rect_contains(center: Vec2, size: Vec2, point: Vec2) -> bool {
    (point.x - center.x).abs() <= size.x / 2.0 && (point.y - center.y).abs() <= size.y / 2.0
}

/// Where the latest left click landed in world space, or `None` if this
/// frame had no click, or it missed the window/camera. Shared by every
/// screen's click-handling system.
pub(super) fn click_world_position(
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

pub(super) const DIALOG_PORTRAIT_SIZE: Vec2 = Vec2::new(160.0 * SCALE, 160.0 * SCALE);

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
pub(super) const BUILD_SELECTION_PANEL_HEIGHT: f32 = 260.0 * SCALE;

/// Space kept between the panel's border and the name/body/prompt text it
/// encloses.
pub(super) const DIALOG_PANEL_PADDING: f32 = 24.0 * SCALE;

/// Border thickness, in world units, for both the dialog panel and the
/// speaker nameplate — the visible border is the gap between each pair's
/// larger (border-colored) and smaller (fill-colored) `Sprite`.
pub(super) const DIALOG_BORDER_WIDTH: f32 = 3.0 * SCALE;

pub(super) const DIALOG_PANEL_FILL_COLOR: Color = Color::srgb(0.1, 0.1, 0.15);

pub(super) const DIALOG_PANEL_BORDER_COLOR: Color = Color::srgb(0.5, 0.5, 0.6);

pub(super) const DIALOG_NAMEPLATE_FILL_COLOR: Color = Color::srgb(0.18, 0.18, 0.26);

pub(super) const DIALOG_NAMEPLATE_BORDER_COLOR: Color = Color::srgb(0.6, 0.6, 0.72);

pub(super) const DIALOG_NAMEPLATE_HEIGHT: f32 = 34.0 * SCALE;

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
pub(super) const PLAYING_PANEL_BORDER_Z: f32 = 2.0;

pub(super) const PLAYING_PANEL_FILL_Z: f32 = 2.1;

pub(super) const PLAYING_PANEL_CONTENT_Z: f32 = 2.2;

/// Button label text, drawn on top of its own button sprite.
pub(super) const PLAYING_PANEL_CONTENT_TOP_Z: f32 = 2.3;

/// Dialog layout derived from the window's current half-extent: a
/// bottom-anchored, (nearly) full-width panel with the portrait sitting
/// outside it, flush above its top-left corner, and the nameplate/body/
/// prompt text laid out inside it, top-left anchored.
pub(super) struct DialogLayout {
    pub(super) portrait_center: Vec2,
    pub(super) name_anchor_x: f32,
    pub(super) name_top_y: f32,
    pub(super) text_x: f32,
    pub(super) text_top_y: f32,
    pub(super) text_wrap_width: f32,
    pub(super) prompt_pos: Vec2,
    pub(super) panel_center: Vec2,
    pub(super) panel_size: Vec2,
}

pub(super) fn dialog_layout(half: Vec2) -> DialogLayout {
    dialog_layout_with_height(half, DIALOG_PANEL_HEIGHT)
}

/// [`dialog_layout`] parameterized on panel height, so callers that need a
/// taller (or shorter) bottom panel than [`DIALOG_PANEL_HEIGHT`] — currently
/// just the build-selection panel — can reuse the same geometry.
pub(super) fn dialog_layout_with_height(half: Vec2, height: f32) -> DialogLayout {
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
pub(super) fn nameplate_size(speaker: &str) -> Vec2 {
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
pub(super) fn nameplate_center(anchor_x: f32, top_y: f32, size: Vec2) -> Vec2 {
    Vec2::new(anchor_x + size.x / 2.0, top_y - size.y / 2.0)
}

/// Size of the building info panel's Upgrade/Jual buttons (and the Wira
/// info panel's Pindahkan button). Smaller than `BUTTON_SIZE` because two of
/// them stack inside the panel's fixed `DIALOG_PANEL_HEIGHT` rather than
/// owning a whole screen.
pub(super) const BUILDING_BUTTON_SIZE: Vec2 = Vec2::new(200.0 * SCALE, 52.0 * SCALE);

pub(super) const BUILDING_BUTTON_GAP: f32 = 12.0 * SCALE;

pub(super) const BUILDING_BUTTON_FONT_SIZE: f32 = 20.0 * SCALE;

/// `count` button centers stacked against the panel's right edge, evenly
/// spaced and vertically centered as a group — the shared layout both
/// [`building_button_positions`] (2: Upgrade/Jual) and
/// [`spawn_build_selection_panel`] (one per `TowerKind`) build on.
#[allow(clippy::cast_precision_loss)] // button count is tiny (currently 4), far below f32's mantissa
pub(super) fn stacked_button_positions(layout: &DialogLayout, count: usize) -> Vec<Vec2> {
    let x = layout.panel_center.x + layout.panel_size.x / 2.0
        - DIALOG_PANEL_PADDING
        - BUILDING_BUTTON_SIZE.x / 2.0;
    let step = BUILDING_BUTTON_SIZE.y + BUILDING_BUTTON_GAP;
    let top_offset = step * (count.saturating_sub(1) as f32) / 2.0;
    (0..count)
        .map(|i| Vec2::new(x, layout.panel_center.y + top_offset - step * i as f32))
        .collect()
}
