mod game;

use bevy::prelude::*;
use game::{Direction, GameState, PlayerAction, Status, Tile, generate_level, step};

const TILE_SIZE: f32 = 24.0;

#[derive(Resource)]
struct Level(GameState);

#[derive(Component)]
struct PlayerGlyph;

#[derive(Component)]
struct EnemyGlyph;

#[derive(Component)]
struct RestartScreenGlyph;

/// Tags a tile-background glyph with the index into `GameState.tiles` it
/// renders. `generate_level` always produces a `GRID_WIDTH`x`GRID_HEIGHT`
/// grid regardless of seed, so the same fixed set of tile entities can be
/// re-synced to a freshly generated `GameState` on restart rather than
/// despawned and respawned.
#[derive(Component)]
struct TileGlyph {
    index: usize,
}

fn main() {
    App::new()
        .insert_resource(ClearColor(Color::srgb(0.1, 0.1, 0.15)))
        .insert_resource(Level(generate_level(rand::random())))
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Crypt Crawler".into(),
                ..default()
            }),
            ..default()
        }))
        .add_systems(Startup, (spawn_camera, spawn_level, spawn_restart_screen))
        .add_systems(
            Update,
            (
                handle_input,
                handle_restart_input,
                sync_tile_glyphs,
                sync_player_glyph,
                sync_enemy_glyph,
                sync_restart_screen,
            )
                .chain(),
        )
        .run();
}

fn spawn_camera(mut commands: Commands) {
    commands.spawn(Camera2d);
}

#[allow(clippy::cast_precision_loss)] // grid coords are tile counts, far below f32's 24-bit mantissa
fn tile_translation(x: i32, y: i32, state: &GameState) -> Vec3 {
    let origin_x = -(state.width as f32) * TILE_SIZE / 2.0;
    let origin_y = -(state.height as f32) * TILE_SIZE / 2.0;
    Vec3::new(
        origin_x + x as f32 * TILE_SIZE + TILE_SIZE / 2.0,
        origin_y + y as f32 * TILE_SIZE + TILE_SIZE / 2.0,
        0.0,
    )
}

fn tile_glyph_and_color(tile: Tile) -> (&'static str, Color) {
    match tile {
        Tile::Wall => ("#", Color::srgb(0.5, 0.5, 0.55)),
        Tile::Floor => (".", Color::srgb(0.3, 0.3, 0.35)),
        Tile::Staircase => (">", Color::srgb(0.9, 0.8, 0.2)),
    }
}

#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
fn spawn_level(mut commands: Commands, level: Res<Level>) {
    let state = &level.0;
    for y in 0..state.height {
        for x in 0..state.width {
            #[allow(clippy::cast_sign_loss)] // loop bounds are non-negative by construction
            let idx = (y * state.width + x) as usize;
            let (glyph, color) = tile_glyph_and_color(state.tiles[idx]);
            commands.spawn((
                Text2d::new(glyph),
                TextFont {
                    font_size: TILE_SIZE,
                    ..default()
                },
                TextColor(color),
                Transform::from_translation(tile_translation(x, y, state)),
                TileGlyph { index: idx },
            ));
        }
    }

    commands.spawn((
        Text2d::new("@"),
        TextFont {
            font_size: TILE_SIZE,
            ..default()
        },
        TextColor(Color::srgb(1.0, 0.9, 0.2)),
        Transform::from_translation(tile_translation(state.player.x, state.player.y, state)),
        PlayerGlyph,
    ));

    commands.spawn((
        Text2d::new("e"),
        TextFont {
            font_size: TILE_SIZE,
            ..default()
        },
        TextColor(Color::srgb(0.9, 0.2, 0.2)),
        Transform::from_translation(tile_translation(state.enemy.x, state.enemy.y, state)),
        EnemyGlyph,
    ));
}

fn spawn_restart_screen(mut commands: Commands) {
    commands.spawn((
        Text2d::new(""),
        TextFont {
            font_size: TILE_SIZE,
            ..default()
        },
        TextColor(Color::WHITE),
        Transform::from_translation(Vec3::new(0.0, 0.0, 10.0)),
        Visibility::Hidden,
        RestartScreenGlyph,
    ));
}

#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
fn handle_input(keyboard: Res<ButtonInput<KeyCode>>, mut level: ResMut<Level>) {
    if level.0.status != Status::Playing {
        return;
    }

    let direction = if keyboard.just_pressed(KeyCode::ArrowUp) {
        Some(Direction::Up)
    } else if keyboard.just_pressed(KeyCode::ArrowDown) {
        Some(Direction::Down)
    } else if keyboard.just_pressed(KeyCode::ArrowLeft) {
        Some(Direction::Left)
    } else if keyboard.just_pressed(KeyCode::ArrowRight) {
        Some(Direction::Right)
    } else {
        None
    };

    if let Some(direction) = direction {
        level.0 = step(
            &level.0,
            PlayerAction::Move(direction),
            &mut rand::thread_rng(),
        );
    }
}

#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
fn sync_tile_glyphs(
    level: Res<Level>,
    mut query: Query<(&TileGlyph, &mut Text2d, &mut TextColor)>,
) {
    if !level.is_changed() {
        return;
    }
    for (tile_glyph, mut text, mut color) in &mut query {
        let (glyph, tile_color) = tile_glyph_and_color(level.0.tiles[tile_glyph.index]);
        text.0 = glyph.to_string();
        color.0 = tile_color;
    }
}

#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
fn sync_player_glyph(level: Res<Level>, mut query: Query<&mut Transform, With<PlayerGlyph>>) {
    if !level.is_changed() {
        return;
    }
    let Ok(mut transform) = query.single_mut() else {
        return;
    };
    transform.translation = tile_translation(level.0.player.x, level.0.player.y, &level.0);
}

#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
fn sync_enemy_glyph(
    level: Res<Level>,
    mut query: Query<(&mut Transform, &mut Visibility), With<EnemyGlyph>>,
) {
    if !level.is_changed() {
        return;
    }
    let Ok((mut transform, mut visibility)) = query.single_mut() else {
        return;
    };
    transform.translation = tile_translation(level.0.enemy.x, level.0.enemy.y, &level.0);
    *visibility = if level.0.enemy_hp > 0 {
        Visibility::Visible
    } else {
        Visibility::Hidden
    };
}

#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
fn handle_restart_input(keyboard: Res<ButtonInput<KeyCode>>, mut level: ResMut<Level>) {
    if level.0.status == Status::Playing {
        return;
    }
    if keyboard.just_pressed(KeyCode::Enter) {
        level.0 = generate_level(rand::random());
    }
}

#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
fn sync_restart_screen(
    level: Res<Level>,
    mut query: Query<(&mut Text2d, &mut Visibility), With<RestartScreenGlyph>>,
) {
    if !level.is_changed() {
        return;
    }
    let Ok((mut text, mut visibility)) = query.single_mut() else {
        return;
    };
    match level.0.status {
        Status::Playing => {
            *visibility = Visibility::Hidden;
        }
        Status::Died => {
            text.0 = "You died. Press Enter to restart.".to_string();
            *visibility = Visibility::Visible;
        }
        Status::Descended => {
            text.0 = "You reached the staircase! Press Enter to restart.".to_string();
            *visibility = Visibility::Visible;
        }
    }
}
