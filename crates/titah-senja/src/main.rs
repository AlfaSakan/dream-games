mod components;
mod dialog;
mod game;
mod input;
mod levels;
mod progress;
mod render;
mod screens;
mod sync;

use bevy::prelude::*;
use components::{
    AppState, BuildingInfoPanel, BuildingSelectionPanel, CurrentLevel, HoveredBuildOption, Level,
    Progress, WiraInfoPanel, WiraSelected,
};
use game::TICK_DURATION_SECS;
use input::{
    advance_game_tick, handle_grid_click, reset_build_selection_panel, reset_building_info_panel,
    reset_wira_info_panel, reset_wira_selection, select_wira, trigger_wave_early,
};
use levels::babak_1_levels;
use render::{spawn_camera, spawn_hud, spawn_level, spawn_nyawa_bar, spawn_wira};
use screens::{
    check_level_outcome, despawn_dialog_screen, despawn_end_screen, despawn_level_select,
    despawn_playing, handle_build_selection_click, handle_building_info_click,
    handle_dialog_click, handle_end_screen_click, handle_level_select_click,
    handle_wira_info_click, reposition_dialog_on_resize, reposition_end_screen_on_resize,
    reposition_level_select_on_resize, spawn_defeat_screen, spawn_dialog_screen,
    spawn_level_select, spawn_victory_screen, sync_build_selection_panel,
    sync_building_info_panel, sync_wira_info_panel, track_build_option_hover,
};
use sync::{
    interpolate_enemy_transforms, reposition_hud_on_resize, spawn_attack_projectiles,
    sync_enemy_render_state, sync_gate_tile, sync_hud, sync_nyawa_bar, sync_towers,
    sync_tower_range_indicator, sync_wira, update_melee_impacts, update_projectiles,
};

#[allow(clippy::too_many_lines)] // one App-builder chain, not a candidate for splitting up
fn main() {
    App::new()
        .insert_resource(ClearColor(Color::srgb(0.1, 0.1, 0.15)))
        // Overwritten with the chosen level's fresh `GameState` the moment a
        // level-select card (or retry) is clicked; this initial value is
        // never actually played.
        .insert_resource(Level {
            state: babak_1_levels()[0].build(),
        })
        .insert_resource(Progress(progress::load()))
        .init_resource::<CurrentLevel>()
        .init_resource::<WiraSelected>()
        .init_resource::<BuildingInfoPanel>()
        .init_resource::<BuildingSelectionPanel>()
        .init_resource::<WiraInfoPanel>()
        .init_resource::<HoveredBuildOption>()
        // `desktop_app()` sets `focused_mode: Reactive`, which stalls the
        // Update schedule between input events even while focused and being
        // played — see this repo's CLAUDE.md crypt-crawler postmortem #4.
        .insert_resource(bevy::winit::WinitSettings {
            focused_mode: bevy::winit::UpdateMode::Continuous,
            unfocused_mode: bevy::winit::UpdateMode::reactive_low_power(
                std::time::Duration::from_millis(100),
            ),
        })
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Titah Senja".into(),
                // bevy_framepace is the single frame-pacing authority below;
                // leaving VSync on here would fight it and cause stutter.
                present_mode: bevy::window::PresentMode::AutoNoVsync,
                ..default()
            }),
            ..default()
        }))
        .add_plugins(bevy_framepace::FramepacePlugin)
        .insert_resource(bevy_framepace::FramepaceSettings {
            limiter: bevy_framepace::Limiter::from_framerate(60.0),
        })
        .insert_resource(Time::<Fixed>::from_seconds(f64::from(TICK_DURATION_SECS)))
        // Must come after `DefaultPlugins` (specifically `StatesPlugin`),
        // which registers the `StateTransition` schedule `init_state` wires
        // into.
        .init_state::<AppState>()
        .add_systems(Startup, spawn_camera)
        .add_systems(OnEnter(AppState::LevelSelect), spawn_level_select)
        .add_systems(OnExit(AppState::LevelSelect), despawn_level_select)
        .add_systems(
            Update,
            (handle_level_select_click, reposition_level_select_on_resize)
                .run_if(in_state(AppState::LevelSelect)),
        )
        .add_systems(
            OnEnter(AppState::Playing),
            (
                spawn_level,
                spawn_wira,
                spawn_hud,
                spawn_nyawa_bar,
                reset_wira_selection,
                reset_building_info_panel,
                reset_build_selection_panel,
                reset_wira_info_panel,
            )
                .chain(),
        )
        .add_systems(OnExit(AppState::Playing), despawn_playing)
        // Simulation ticks run on Bevy's fixed schedule, which always
        // completes before `Update` in the same frame — so a tick's effects
        // (including any wave auto-start, or the level resolving) are
        // visible to this frame's sync/outcome systems immediately below.
        // `spawn_attack_projectiles` runs right after the tick that just
        // applied tower damage and Wira's automatic attack. "In range this
        // tick" and "just hit this tick" are the same set for tower AoE
        // (cooldown-free), but not for Wira (who has a cooldown) — see its
        // doc comment for how each branch derives what to show.
        .add_systems(
            FixedUpdate,
            (
                advance_game_tick,
                spawn_attack_projectiles,
                sync_enemy_render_state,
                check_level_outcome,
            )
                .chain()
                .run_if(in_state(AppState::Playing)),
        )
        // Input mutates `Level` first (an early-trigger keystroke applies on
        // the next tick, at most `TICK_DURATION_SECS` later); the sync
        // systems then redraw from the new `GameState` in the same frame.
        .add_systems(
            Update,
            (
                track_build_option_hover,
                select_wira,
                // Runs before `handle_grid_click`, which bails out entirely
                // while a panel is open — the panel owns the click.
                handle_building_info_click,
                handle_build_selection_click,
                handle_wira_info_click,
                handle_grid_click,
                trigger_wave_early,
                sync_towers,
                interpolate_enemy_transforms,
                sync_tower_range_indicator,
                update_projectiles,
                update_melee_impacts,
                sync_wira,
                sync_gate_tile,
                sync_nyawa_bar,
                sync_hud,
                sync_building_info_panel,
                sync_build_selection_panel,
                sync_wira_info_panel,
                reposition_hud_on_resize,
            )
                .chain()
                .run_if(in_state(AppState::Playing)),
        )
        .add_systems(OnEnter(AppState::Dialog), spawn_dialog_screen)
        .add_systems(OnExit(AppState::Dialog), despawn_dialog_screen)
        .add_systems(
            Update,
            (handle_dialog_click, reposition_dialog_on_resize).run_if(in_state(AppState::Dialog)),
        )
        .add_systems(OnEnter(AppState::Victory), spawn_victory_screen)
        .add_systems(OnExit(AppState::Victory), despawn_end_screen)
        .add_systems(OnEnter(AppState::Defeat), spawn_defeat_screen)
        .add_systems(OnExit(AppState::Defeat), despawn_end_screen)
        .add_systems(
            Update,
            (handle_end_screen_click, reposition_end_screen_on_resize)
                .run_if(in_state(AppState::Victory)),
        )
        .add_systems(
            Update,
            (handle_end_screen_click, reposition_end_screen_on_resize)
                .run_if(in_state(AppState::Defeat)),
        )
        .run();
}
