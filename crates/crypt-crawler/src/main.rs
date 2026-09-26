mod game;

use bevy::prelude::*;
use game::{Direction, GameState, PlayerAction, Tile, generate_level, step};

const TILE_SIZE: f32 = 24.0;

#[derive(Resource)]
struct Level(GameState);

#[derive(Component)]
struct PlayerGlyph;

#[derive(Component)]
struct EnemyGlyph;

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
        .add_systems(Startup, (spawn_camera, spawn_level))
        .add_systems(
            Update,
            (handle_input, sync_player_glyph, sync_enemy_glyph).chain(),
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

#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
fn spawn_level(mut commands: Commands, level: Res<Level>) {
    let state = &level.0;
    for y in 0..state.height {
        for x in 0..state.width {
            #[allow(clippy::cast_sign_loss)] // loop bounds are non-negative by construction
            let idx = (y * state.width + x) as usize;
            let (glyph, color) = match state.tiles[idx] {
                Tile::Wall => ("#", Color::srgb(0.5, 0.5, 0.55)),
                Tile::Floor => (".", Color::srgb(0.3, 0.3, 0.35)),
                Tile::Staircase => (">", Color::srgb(0.9, 0.8, 0.2)),
            };
            commands.spawn((
                Text2d::new(glyph),
                TextFont {
                    font_size: TILE_SIZE,
                    ..default()
                },
                TextColor(color),
                Transform::from_translation(tile_translation(x, y, state)),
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

#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
fn handle_input(keyboard: Res<ButtonInput<KeyCode>>, mut level: ResMut<Level>) {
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
