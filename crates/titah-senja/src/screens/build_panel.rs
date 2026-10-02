use bevy::prelude::*;
use bevy::sprite::Anchor;
use bevy::text::TextBounds;
use bevy::window::WindowResized;

use super::building_panel::{
    BUILDING_UPGRADE_COLOR, BUILDING_UPGRADE_DISABLED_COLOR, poison_stat_line, splash_stat_line,
};
use super::layout::{
    BUILD_SELECTION_PANEL_HEIGHT, BUILDING_BUTTON_FONT_SIZE, BUILDING_BUTTON_GAP,
    DIALOG_BORDER_WIDTH, DIALOG_PANEL_BORDER_COLOR, DIALOG_PANEL_FILL_COLOR, DIALOG_PANEL_PADDING,
    DialogLayout, PLAYING_PANEL_BORDER_Z, PLAYING_PANEL_CONTENT_TOP_Z, PLAYING_PANEL_CONTENT_Z,
    PLAYING_PANEL_FILL_Z, click_world_position, dialog_layout_with_height, rect_contains,
};
use crate::components::{
    BuildOptionButton, BuildSelectionUi, BuildingInfoPanel, BuildingSelectionPanel, ClickableSize,
    HoveredBuildOption, Level, PlayingUi,
};
use crate::game::{Rank, TowerKind, TowerStats, tower_stats};
use crate::render::{SCALE, tower_kind_label, window_half_extent};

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
    let longest_line = label
        .lines()
        .map(|line| line.chars().count())
        .max()
        .unwrap_or(0);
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

    let layout =
        dialog_layout_with_height(window_half_extent(windows), BUILD_SELECTION_PANEL_HEIGHT);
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
        Transform::from_xyz(
            layout.name_anchor_x,
            layout.name_top_y,
            PLAYING_PANEL_CONTENT_Z,
        ),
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
    let layout =
        dialog_layout_with_height(window_half_extent(&windows), BUILD_SELECTION_PANEL_HEIGHT);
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
