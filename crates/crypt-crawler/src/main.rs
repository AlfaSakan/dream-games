mod game;

use bevy::prelude::*;
use game::{
    Direction, ENEMY_STARTING_HP, GameState, PLAYER_STARTING_HP, PlayerAction, Status, Tile,
    generate_level, step,
};

const TILE_SIZE: f32 = 24.0;
const HP_BAR_WIDTH: f32 = TILE_SIZE * 0.9;
const HP_BAR_HEIGHT: f32 = 4.0;
const HP_BAR_Y_OFFSET: f32 = TILE_SIZE * 0.65;

#[derive(Resource)]
struct Level(GameState);

#[derive(Component)]
struct PlayerGlyph;

#[derive(Component)]
struct EnemyGlyph;

#[derive(Component)]
struct PlayerHpBarBg;

#[derive(Component)]
struct PlayerHpBarFg;

#[derive(Component)]
struct EnemyHpBarBg;

#[derive(Component)]
struct EnemyHpBarFg;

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
                sync_player_hp_bar,
                sync_enemy_hp_bar,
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

    spawn_hp_bar(
        &mut commands,
        hp_bar_translation(state.player.x, state.player.y, state),
        Color::srgb(0.2, 0.9, 0.3),
        PlayerHpBarBg,
        PlayerHpBarFg,
    );

    spawn_hp_bar(
        &mut commands,
        hp_bar_translation(state.enemy.x, state.enemy.y, state),
        Color::srgb(0.9, 0.2, 0.2),
        EnemyHpBarBg,
        EnemyHpBarFg,
    );
}

fn hp_bar_translation(x: i32, y: i32, state: &GameState) -> Vec3 {
    tile_translation(x, y, state) + Vec3::new(0.0, HP_BAR_Y_OFFSET, 1.0)
}

fn spawn_hp_bar(
    commands: &mut Commands,
    translation: Vec3,
    fg_color: Color,
    bg_marker: impl Component,
    fg_marker: impl Component,
) {
    commands.spawn((
        Sprite {
            color: Color::srgb(0.2, 0.2, 0.2),
            custom_size: Some(Vec2::new(HP_BAR_WIDTH, HP_BAR_HEIGHT)),
            ..default()
        },
        Transform::from_translation(translation),
        bg_marker,
    ));

    commands.spawn((
        Sprite {
            color: fg_color,
            custom_size: Some(Vec2::new(HP_BAR_WIDTH, HP_BAR_HEIGHT)),
            ..default()
        },
        Transform::from_translation(translation + Vec3::new(0.0, 0.0, 0.1)),
        fg_marker,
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

/// Shrinks the foreground bar's width to `hp / max_hp`, keeping its left
/// edge aligned with the (fixed-width) background bar behind it.
fn update_hp_bar_fg(sprite: &mut Sprite, transform: &mut Transform, base: Vec3, hp: i32, max_hp: i32) {
    #[allow(clippy::cast_precision_loss)] // hp values are small integers, far below f32's mantissa
    let fraction = (hp.max(0) as f32 / max_hp as f32).clamp(0.0, 1.0);
    let scaled_width = HP_BAR_WIDTH * fraction;
    sprite.custom_size = Some(Vec2::new(scaled_width, HP_BAR_HEIGHT));
    transform.translation = base - Vec3::new((HP_BAR_WIDTH - scaled_width) / 2.0, 0.0, 0.0);
}

#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
#[allow(clippy::type_complexity)] // Bevy query filters read clearest inline here
fn sync_player_hp_bar(
    level: Res<Level>,
    mut bg_query: Query<&mut Transform, (With<PlayerHpBarBg>, Without<PlayerHpBarFg>)>,
    mut fg_query: Query<(&mut Sprite, &mut Transform), (With<PlayerHpBarFg>, Without<PlayerHpBarBg>)>,
) {
    if !level.is_changed() {
        return;
    }
    let base = hp_bar_translation(level.0.player.x, level.0.player.y, &level.0);
    if let Ok(mut bg_transform) = bg_query.single_mut() {
        bg_transform.translation = base;
    }
    if let Ok((mut sprite, mut fg_transform)) = fg_query.single_mut() {
        update_hp_bar_fg(
            &mut sprite,
            &mut fg_transform,
            base + Vec3::new(0.0, 0.0, 0.1),
            level.0.player_hp,
            PLAYER_STARTING_HP,
        );
    }
}

#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
#[allow(clippy::type_complexity)] // Bevy query filters read clearest inline here
fn sync_enemy_hp_bar(
    level: Res<Level>,
    mut bg_query: Query<(&mut Transform, &mut Visibility), (With<EnemyHpBarBg>, Without<EnemyHpBarFg>)>,
    mut fg_query: Query<
        (&mut Sprite, &mut Transform, &mut Visibility),
        (With<EnemyHpBarFg>, Without<EnemyHpBarBg>),
    >,
) {
    if !level.is_changed() {
        return;
    }
    let base = hp_bar_translation(level.0.enemy.x, level.0.enemy.y, &level.0);
    let visibility = if level.0.enemy_hp > 0 {
        Visibility::Visible
    } else {
        Visibility::Hidden
    };
    if let Ok((mut bg_transform, mut bg_visibility)) = bg_query.single_mut() {
        bg_transform.translation = base;
        *bg_visibility = visibility;
    }
    if let Ok((mut sprite, mut fg_transform, mut fg_visibility)) = fg_query.single_mut() {
        update_hp_bar_fg(
            &mut sprite,
            &mut fg_transform,
            base + Vec3::new(0.0, 0.0, 0.1),
            level.0.enemy_hp,
            ENEMY_STARTING_HP,
        );
        *fg_visibility = visibility;
    }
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
