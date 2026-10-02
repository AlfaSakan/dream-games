use bevy::prelude::*;
use bevy::sprite::Anchor;
use bevy::text::TextBounds;
use bevy::window::WindowResized;

use super::layout::{
    BUILDING_BUTTON_FONT_SIZE, BUILDING_BUTTON_SIZE, DIALOG_BORDER_WIDTH,
    DIALOG_PANEL_BORDER_COLOR, DIALOG_PANEL_FILL_COLOR, DIALOG_PANEL_PADDING, DialogLayout,
    PLAYING_PANEL_BORDER_Z, PLAYING_PANEL_CONTENT_TOP_Z, PLAYING_PANEL_CONTENT_Z,
    PLAYING_PANEL_FILL_Z, click_world_position, dialog_layout, rect_contains,
    stacked_button_positions,
};
use crate::components::{
    BuildingInfoPanel, BuildingInfoUi, BuildingSellButton, BuildingUpgradeButton, ClickableSize,
    Level, PlayingUi,
};
use crate::game::{
    MAX_TOWER_TIER, POISON_DURATION_TICKS, PlacedTower, SELL_REFUND_PERCENT, TowerKind, tower_stats,
};
use crate::render::{SCALE, tower_kind_label, window_half_extent};

pub(super) const BUILDING_UPGRADE_COLOR: Color = Color::srgb(0.25, 0.5, 0.3);

/// Upgrade button color once the tower is at `MAX_TOWER_TIER` or the player
/// can't afford the next tier — the button is still drawn (so the panel's
/// layout doesn't jump) but clicking it is a no-op `upgrade_tower` rejection.
pub(super) const BUILDING_UPGRADE_DISABLED_COLOR: Color = Color::srgb(0.28, 0.28, 0.3);

/// The building info panel's "Jual" (sell) button color — a distinct muted
/// red/brown so it doesn't read as another shade of the upgrade button.
const SELL_BUTTON_COLOR: Color = Color::srgb(0.55, 0.25, 0.2);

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
pub(super) fn poison_stat_line(kind: TowerKind, tier: u8) -> String {
    match kind.poison_magnitude(tier) {
        Some(magnitude) => format!("\nRacun: {magnitude}/tick selama {POISON_DURATION_TICKS} tick"),
        None => String::new(),
    }
}

/// A `\nLedakan: ...` line describing `kind`'s splash radius at `tier` (see
/// [`TowerKind::splash_radius`]), or an empty string for archetypes without
/// one — the [`poison_stat_line`] sibling for Menara Lantaka, whose breadth
/// (not its per-hit [`TowerKind::base_damage`]) is its actual power.
pub(super) fn splash_stat_line(kind: TowerKind, tier: u8) -> String {
    match kind.splash_radius(tier) {
        Some(radius) => format!("\nLedakan: radius {radius}"),
        None => String::new(),
    }
}

pub(super) fn spawn_building_button(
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
        Transform::from_xyz(
            layout.name_anchor_x,
            layout.name_top_y,
            PLAYING_PANEL_CONTENT_Z,
        ),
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

    let upgradable = tower
        .kind
        .upgrade_cost(tower.tier)
        .is_some_and(|cost| emas >= cost);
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
