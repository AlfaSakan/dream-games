mod components;
mod game;
mod render;
mod sync;

use bevy::prelude::*;
use components::Level;
use game::babak_1_level_1;
use render::{spawn_camera, spawn_hud, spawn_level};
use sync::sync_hud;

fn main() {
    App::new()
        .insert_resource(ClearColor(Color::srgb(0.1, 0.1, 0.15)))
        .insert_resource(Level {
            state: babak_1_level_1(),
        })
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
        .add_systems(Startup, (spawn_camera, spawn_level, spawn_hud).chain())
        .add_systems(Update, sync_hud)
        .run();
}
