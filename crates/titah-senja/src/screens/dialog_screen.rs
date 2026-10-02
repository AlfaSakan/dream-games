use bevy::prelude::*;
use bevy::sprite::Anchor;
use bevy::text::TextBounds;
use bevy::window::WindowResized;

use super::layout::{
    DIALOG_BORDER_WIDTH, DIALOG_NAMEPLATE_BORDER_COLOR, DIALOG_NAMEPLATE_FILL_COLOR,
    DIALOG_NAMEPLATE_HEIGHT, DIALOG_PANEL_BORDER_COLOR, DIALOG_PANEL_FILL_COLOR,
    DIALOG_PORTRAIT_SIZE, dialog_layout, nameplate_center, nameplate_size,
};
use crate::components::{
    AppState, DialogLineText, DialogNameplateBorder, DialogNameplateFill, DialogPanelBorder,
    DialogPanelFill, DialogPortrait, DialogPromptText, DialogSpeakerText, DialogUi,
};
use crate::dialog::{DialogOutcome, PendingDialog};
use crate::render::{SCALE, window_half_extent};

fn portrait_color(color: (u8, u8, u8)) -> Color {
    Color::srgb_u8(color.0, color.1, color.2)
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
