use bevy::prelude::*;
use bevy::sprite::Anchor;

use super::layout::{TILE_SIZE, bar_fill_size, hud_layout, nyawa_bar_layout, window_half_extent};
use super::style::{BAR_BACKGROUND_COLOR, gate_color};
use crate::components::{Level, NyawaRakyatBar, NyawaRakyatBarFill, PlayingUi, ResourceHud};
use crate::game::{EARLY_WAVE_BONUS_EMAS, GameState, TowerKind, WavePhase};

/// Share of Nyawa Rakyat still standing, `0.0..=1.0`. A level authored with
/// zero starting Nyawa Rakyat would be unwinnable, but the division still
/// has to be defined, so it reads as fully drained.
#[allow(clippy::cast_precision_loss)] // Nyawa Rakyat counts are single digits, far below f32's mantissa
pub(crate) fn nyawa_ratio(state: &GameState) -> f32 {
    if state.max_nyawa_rakyat == 0 {
        return 0.0;
    }
    state.nyawa_rakyat as f32 / state.max_nyawa_rakyat as f32
}

/// Spawns the HUD's Nyawa Rakyat bar — a dark backdrop plus a proportional
/// fill — under the HUD text. `sync::sync_nyawa_bar` resizes the fill as
/// Nyawa Rakyat are lost; `sync::reposition_hud_on_resize` keeps both quads
/// pinned to the window's top-left corner.
#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
pub fn spawn_nyawa_bar(mut commands: Commands, level: Res<Level>, windows: Query<&Window>) {
    let (center, fill_origin, size) = nyawa_bar_layout(window_half_extent(&windows));
    let ratio = nyawa_ratio(&level.state);
    commands.spawn((
        Sprite {
            color: BAR_BACKGROUND_COLOR,
            custom_size: Some(size),
            ..default()
        },
        Transform::from_translation(center.extend(10.0)),
        NyawaRakyatBar,
        PlayingUi,
    ));
    commands.spawn((
        Sprite {
            color: gate_color(ratio),
            custom_size: Some(bar_fill_size(size, ratio)),
            anchor: Anchor::CenterLeft,
            ..default()
        },
        Transform::from_translation(fill_origin.extend(10.1)),
        NyawaRakyatBarFill,
        PlayingUi,
    ));
}

/// Spawns the HUD's Emas/Nyawa Rakyat text pinned to the top of the current
/// window, sourced from `GameState` (`sync_hud` keeps its text in sync once
/// those values change; `sync::reposition_hud_on_resize` keeps its position
/// and wrap width in sync with the window's actual size).
#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
pub fn spawn_hud(mut commands: Commands, level: Res<Level>, windows: Query<&Window>) {
    let state = &level.state;
    let (position, bounds) = hud_layout(window_half_extent(&windows));
    commands.spawn((
        Text2d::new(hud_text(state)),
        TextFont {
            font_size: TILE_SIZE * 0.5,
            ..default()
        },
        TextColor(Color::WHITE),
        Anchor::TopCenter,
        bounds,
        Transform::from_translation(position),
        ResourceHud,
        PlayingUi,
    ));
}

pub(crate) fn hud_text(state: &GameState) -> String {
    let wave_line = wave_status_text(state);
    let wira_line = wira_status_text(state);
    let emas = state.emas;
    let nyawa_rakyat = state.nyawa_rakyat;
    format!(
        "Emas: {emas}   Nyawa Rakyat: {nyawa_rakyat}\n\
         {wave_line}   [Space] trigger wave early (+{EARLY_WAVE_BONUS_EMAS} Emas)\n\
         {wira_line} "
    )
}

/// Describes Wira's automatic attack readiness for the HUD's status line.
fn wira_status_text(state: &GameState) -> String {
    if state.wira.skill_cooldown > 0 {
        format!("Wira: cooldown {} ticks", state.wira.skill_cooldown)
    } else {
        "Wira: ready to attack".to_string()
    }
}

/// Describes `state.wave_phase` for the HUD's wave-status line.
fn wave_status_text(state: &GameState) -> String {
    match state.wave_phase {
        WavePhase::Countdown => format!(
            "Wave {}/{} in {:.1}s",
            state.wave_index + 1,
            state.waves.len(),
            state.wave_timer.max(0.0)
        ),
        WavePhase::Spawning { .. } => {
            format!(
                "Wave {}/{} spawning",
                state.wave_index + 1,
                state.waves.len()
            )
        }
        WavePhase::Finished => "All waves cleared".to_string(),
    }
}

pub(crate) fn tower_kind_label(kind: TowerKind) -> &'static str {
    match kind {
        TowerKind::MenaraTombak => "Menara Tombak",
        TowerKind::MenaraPemanah => "Menara Pemanah",
        TowerKind::MenaraSumpitan => "Menara Sumpitan",
        TowerKind::MenaraLantaka => "Menara Lantaka",
    }
}
