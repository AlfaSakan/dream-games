use bevy::prelude::*;
use bevy::sprite::Anchor;
use bevy::text::TextBounds;
use bevy::window::WindowResized;

use super::building_panel::{BUILDING_UPGRADE_COLOR, spawn_building_button};
use super::layout::{
    BUILDING_BUTTON_SIZE, DIALOG_BORDER_WIDTH, DIALOG_PANEL_BORDER_COLOR, DIALOG_PANEL_FILL_COLOR,
    DIALOG_PANEL_PADDING, DialogLayout, PLAYING_PANEL_BORDER_Z, PLAYING_PANEL_CONTENT_Z,
    PLAYING_PANEL_FILL_Z, click_world_position, dialog_layout, rect_contains,
};
use crate::components::{
    ClickableSize, Level, PlayingUi, WiraInfoPanel, WiraInfoUi, WiraMoveButton, WiraSelected,
};
use crate::game::{WIRA_ATTACK_DAMAGE, WIRA_ATTACK_RANGE, WiraState};
use crate::render::{SCALE, window_half_extent};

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
        Transform::from_xyz(
            layout.name_anchor_x,
            layout.name_top_y,
            PLAYING_PANEL_CONTENT_Z,
        ),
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
