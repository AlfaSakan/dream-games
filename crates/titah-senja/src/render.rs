use bevy::prelude::*;

use crate::components::{Level, ResourceHud};
use crate::game::GridPosition;

pub const TILE_SIZE: f32 = 48.0;

const BUILDABLE_COLOR: Color = Color::srgb(0.25, 0.3, 0.22);
const PATH_COLOR: Color = Color::srgb(0.55, 0.42, 0.24);
const CELL_GAP: f32 = 2.0;

pub fn spawn_camera(mut commands: Commands) {
    commands.spawn(Camera2d);
}

/// Converts a grid cell to a world position, centering the grid on the
/// origin so `spawn_camera`'s default-positioned `Camera2d` frames it.
#[allow(clippy::cast_precision_loss)] // grid coords are tile counts, far below f32's mantissa
fn cell_to_world(position: GridPosition, grid_width: i32, grid_height: i32) -> Vec3 {
    let origin_x = -(grid_width as f32) * TILE_SIZE / 2.0 + TILE_SIZE / 2.0;
    let origin_y = (grid_height as f32) * TILE_SIZE / 2.0 - TILE_SIZE / 2.0;
    Vec3::new(
        origin_x + position.x as f32 * TILE_SIZE,
        origin_y - position.y as f32 * TILE_SIZE,
        0.0,
    )
}

/// Renders every grid cell as a placeholder colored `Sprite` quad — path
/// cells one color, buildable ground another — per the ticket's
/// no-ASCII-glyphs decision. Tower/enemy sprites are added by later
/// tickets (#34, #36) once those lists stop being empty.
#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
pub fn spawn_level(mut commands: Commands, level: Res<Level>) {
    let state = &level.state;
    for y in 0..state.grid_height {
        for x in 0..state.grid_width {
            let position = GridPosition { x, y };
            let color = if state.is_path_cell(position) {
                PATH_COLOR
            } else {
                BUILDABLE_COLOR
            };
            commands.spawn((
                Sprite {
                    color,
                    custom_size: Some(Vec2::splat(TILE_SIZE - CELL_GAP)),
                    ..default()
                },
                Transform::from_translation(cell_to_world(
                    position,
                    state.grid_width,
                    state.grid_height,
                )),
            ));
        }
    }
}

/// Spawns the HUD's Emas/Nyawa Rakyat text above the grid, sourced from
/// `GameState` (`sync_hud` keeps it in sync once those values change).
#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
#[allow(clippy::cast_precision_loss)] // grid_height is a tile count, far below f32's mantissa
pub fn spawn_hud(mut commands: Commands, level: Res<Level>) {
    let state = &level.state;
    commands.spawn((
        Text2d::new(hud_text(state.emas, state.nyawa_rakyat)),
        TextFont {
            font_size: TILE_SIZE * 0.5,
            ..default()
        },
        TextColor(Color::WHITE),
        Transform::from_translation(Vec3::new(
            0.0,
            (state.grid_height as f32) * TILE_SIZE / 2.0 + TILE_SIZE * 0.5,
            10.0,
        )),
        ResourceHud,
    ));
}

pub(crate) fn hud_text(emas: u32, nyawa_rakyat: u32) -> String {
    format!("Emas: {emas}   Nyawa Rakyat: {nyawa_rakyat}")
}
