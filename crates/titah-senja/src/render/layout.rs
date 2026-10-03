use bevy::prelude::*;
use bevy::text::TextBounds;

use crate::game::GridPosition;

/// Uniform scale-down factor applied to every visual size constant in this
/// crate (world and UI), so the game renders smaller without touching any
/// gameplay-balance values (speed, range-in-tiles, damage, HP, timers).
pub(crate) const SCALE: f32 = 0.85;

pub const TILE_SIZE: f32 = 48.0 * SCALE;

/// Fallback window half-extent (world units == screen pixels — every camera
/// in this crate is a bare `Camera2d` with no custom projection) used when
/// the primary window can't be queried yet, matching `main.rs`'s unset
/// `resolution` default (Bevy's own ~1280x720 default window size).
const DEFAULT_WINDOW_HALF_EXTENT: Vec2 = Vec2::new(1280.0 / 2.0, 720.0 / 2.0);

/// Margin, in world units, kept between the HUD text and the window edge.
const HUD_MARGIN: f32 = 24.0 * SCALE;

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

pub(super) const CELL_GAP: f32 = 2.0 * SCALE;

const NYAWA_BAR_SIZE: Vec2 = Vec2::new(220.0 * SCALE, 14.0 * SCALE);

/// Vertical gap between the bottom of the HUD's three text lines and the
/// Nyawa Rakyat bar hanging below them.
const NYAWA_BAR_TOP_GAP: f32 = 96.0 * SCALE;

/// A bar fill's size for a `0.0..=1.0` proportion, shrinking horizontally
/// only. Paired with `Anchor::CenterLeft` so the fill drains toward its
/// background's left edge instead of shrinking around its own center.
pub(crate) fn bar_fill_size(size: Vec2, ratio: f32) -> Vec2 {
    Vec2::new(size.x * ratio.clamp(0.0, 1.0), size.y)
}

/// Where a `Anchor::CenterLeft` fill sits so it starts at the left edge of a
/// background quad centered on `center`.
pub(super) fn bar_fill_origin(center: Vec2, size: Vec2) -> Vec2 {
    Vec2::new(center.x - size.x / 2.0, center.y)
}

/// The HUD Nyawa Rakyat bar's background center, fill origin, and size for
/// the given window half-extent — shared by `spawn_nyawa_bar`,
/// `sync::sync_nyawa_bar` and `sync::reposition_hud_on_resize` so the three
/// can't drift apart.
pub(crate) fn nyawa_bar_layout(half: Vec2) -> (Vec2, Vec2, Vec2) {
    let center = Vec2::new(
        -half.x + HUD_MARGIN + NYAWA_BAR_SIZE.x / 2.0,
        half.y - HUD_MARGIN - NYAWA_BAR_TOP_GAP,
    );
    (
        center,
        bar_fill_origin(center, NYAWA_BAR_SIZE),
        NYAWA_BAR_SIZE,
    )
}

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
