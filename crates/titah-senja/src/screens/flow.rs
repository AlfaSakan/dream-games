use bevy::prelude::*;

use crate::components::{AppState, CurrentLevel, Level, Progress};
use crate::dialog::{DialogOutcome, PendingDialog, resolution_dialog};
use crate::game::LevelOutcome;
use crate::levels::BABAK_I_LEVEL_COUNT;
use crate::progress;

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
