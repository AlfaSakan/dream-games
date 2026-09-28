mod components;
mod game;
mod input;
mod render;
mod sync;

use bevy::prelude::*;
use components::{Level, SelectedTowerKind};
use game::{TICK_DURATION_SECS, babak_1_level_1};
use input::{advance_game_tick, handle_grid_click, select_tower_kind, trigger_wave_early};
use render::{spawn_camera, spawn_hud, spawn_level};
use sync::{sync_enemies, sync_hud, sync_towers};

fn main() {
    App::new()
        .insert_resource(ClearColor(Color::srgb(0.1, 0.1, 0.15)))
        .insert_resource(Level {
            state: babak_1_level_1(),
        })
        .init_resource::<SelectedTowerKind>()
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
        .add_systems(Startup, (spawn_camera, spawn_level, spawn_hud).chain())
        // Simulation ticks run on Bevy's fixed schedule, which always
        // completes before `Update` in the same frame — so a tick's effects
        // (including any wave auto-start) are visible to this frame's sync
        // systems immediately below.
        .add_systems(FixedUpdate, advance_game_tick)
        // Input mutates `Level` first (an early-trigger keystroke applies on
        // the next tick, at most `TICK_DURATION_SECS` later); the sync
        // systems then redraw from the new `GameState` in the same frame.
        .add_systems(
            Update,
            (
                select_tower_kind,
                handle_grid_click,
                trigger_wave_early,
                sync_towers,
                sync_enemies,
                sync_hud,
            )
                .chain(),
        )
        .run();
}
