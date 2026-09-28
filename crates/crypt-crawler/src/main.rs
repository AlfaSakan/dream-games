mod combat;
mod components;
mod dungeon;
mod game;
mod input;
mod render;
mod rewards;
mod spawn;
mod sync;

use bevy::prelude::*;
use components::{ArmedSkill, Level};
use dungeon::generate_level;
use input::{handle_input, handle_restart_input, handle_reward_input};
use spawn::{
    setup_audio_assets, setup_tile_atlas, spawn_bgm, spawn_camera, spawn_floating_text_pool,
    spawn_hud, spawn_level, spawn_owned_skill_hud, spawn_restart_screen, spawn_reward_screen,
    spawn_skill_fx_pool,
};
use sync::{
    animate_floating_damage_text, sync_depth_hud, sync_enemy_glyph, sync_enemy_hp_bar,
    sync_owned_skill_hud, sync_player_glyph, sync_player_hp_bar, sync_restart_screen,
    sync_reward_screen, sync_tile_glyphs, tick_damage_flash, tick_skill_effect_fx,
};

fn main() {
    App::new()
        .insert_resource(ClearColor(Color::srgb(0.1, 0.1, 0.15)))
        .insert_resource(Level {
            state: generate_level(rand::random()),
            layout_generation: 0,
        })
        .insert_resource(ArmedSkill::default())
        // `desktop_app()` sets `focused_mode: Reactive`, which stalls the
        // Update schedule (and every Timer-driven animation in it) between
        // input events even while the window is focused and being played —
        // so we only drop to a reactive, power-saving mode when unfocused.
        .insert_resource(bevy::winit::WinitSettings {
            focused_mode: bevy::winit::UpdateMode::Continuous,
            unfocused_mode: bevy::winit::UpdateMode::reactive_low_power(
                std::time::Duration::from_millis(100),
            ),
        })
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Crypt Crawler".into(),
                // The camera is unscaled, so the window has to be at least as
                // large as the world it draws: GRID_WIDTH x GRID_HEIGHT tiles
                // plus the Depth/skill HUD spawned above the grid. Bevy's
                // 1280x720 default is ~40px too short vertically and clips the
                // HUD off the top edge (on the web the canvas is pinned to this
                // size too, so the embed inherits the same crop).
                resolution: bevy::window::WindowResolution::new(1280.0, 800.0),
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
        .add_systems(
            Startup,
            (
                spawn_camera,
                // Must run before `spawn_level` — it inserts the `TileAtlas`
                // resource `spawn_level` reads to build tile/player/enemy
                // sprites, hence this whole tuple being `.chain()`'d below.
                setup_tile_atlas,
                // Must run before `spawn_bgm` — it inserts the `AudioAssets`
                // resource `spawn_bgm` (and every SFX-playing system) reads.
                setup_audio_assets,
                spawn_bgm,
                spawn_level,
                spawn_restart_screen,
                spawn_reward_screen,
                spawn_hud,
                spawn_owned_skill_hud,
                spawn_floating_text_pool,
                spawn_skill_fx_pool,
            )
                .chain(),
        )
        .add_systems(
            Update,
            (
                handle_input,
                handle_reward_input,
                handle_restart_input,
                sync_tile_glyphs,
                sync_player_glyph,
                sync_enemy_glyph,
                sync_player_hp_bar,
                sync_enemy_hp_bar,
                sync_restart_screen,
                sync_reward_screen,
                sync_depth_hud,
                sync_owned_skill_hud,
            )
                .chain(),
        )
        // Deliberately outside the chain above: those systems only do work on
        // a state change, whereas these must advance their timers on every
        // frame.
        .add_systems(
            Update,
            (
                tick_damage_flash,
                animate_floating_damage_text,
                tick_skill_effect_fx,
            ),
        )
        .run();
}
