use bevy::prelude::*;

use crate::components::{HP_BAR_HEIGHT, HP_BAR_WIDTH, HP_BAR_Y_OFFSET, TILE_SIZE};
use crate::game::{GameState, Tile};
use crate::rewards::RarityTier;

#[allow(clippy::cast_precision_loss)] // grid coords are tile counts, far below f32's 24-bit mantissa
pub(crate) fn tile_translation(x: i32, y: i32, state: &GameState) -> Vec3 {
    let origin_x = -(state.width as f32) * TILE_SIZE / 2.0;
    let origin_y = -(state.height as f32) * TILE_SIZE / 2.0;
    Vec3::new(
        origin_x + x as f32 * TILE_SIZE + TILE_SIZE / 2.0,
        origin_y + y as f32 * TILE_SIZE + TILE_SIZE / 2.0,
        0.0,
    )
}

pub(crate) fn hp_bar_translation(x: i32, y: i32, state: &GameState) -> Vec3 {
    tile_translation(x, y, state) + Vec3::new(0.0, HP_BAR_Y_OFFSET, 1.0)
}

/// Tints a reward card's line by its rolled rarity, so a Legendary pick
/// visibly stands out from a Common one at a glance.
pub(crate) fn rarity_color(rarity: RarityTier) -> Color {
    match rarity {
        RarityTier::Common => Color::srgb(0.75, 0.75, 0.75),
        RarityTier::Rare => Color::srgb(0.35, 0.55, 1.0),
        RarityTier::SuperRare => Color::srgb(0.7, 0.35, 0.95),
        RarityTier::Legendary => Color::srgb(1.0, 0.65, 0.15),
    }
}

pub(crate) fn tile_glyph_and_color(tile: Tile) -> (&'static str, Color) {
    match tile {
        Tile::Wall => ("#", Color::srgb(0.5, 0.5, 0.55)),
        Tile::Floor => (".", Color::srgb(0.3, 0.3, 0.35)),
        Tile::Staircase => (">", Color::srgb(0.9, 0.8, 0.2)),
    }
}

/// Shrinks the foreground bar's width to `hp / max_hp`, keeping its left
/// edge aligned with the (fixed-width) background bar behind it.
pub(crate) fn update_hp_bar_fg(
    sprite: &mut Sprite,
    transform: &mut Transform,
    base: Vec3,
    hp: i32,
    max_hp: i32,
) {
    #[allow(clippy::cast_precision_loss)] // hp values are small integers, far below f32's mantissa
    let fraction = (hp.max(0) as f32 / max_hp as f32).clamp(0.0, 1.0);
    let scaled_width = HP_BAR_WIDTH * fraction;
    sprite.custom_size = Some(Vec2::new(scaled_width, HP_BAR_HEIGHT));
    transform.translation = base - Vec3::new((HP_BAR_WIDTH - scaled_width) / 2.0, 0.0, 0.0);
}
