use bevy::prelude::*;

use crate::components::{
    BRUTE_TILE_INDEX, CRAWLER_TILE_INDEX, FLOOR_TILE_INDEX, HP_BAR_HEIGHT, HP_BAR_WIDTH,
    HP_BAR_Y_OFFSET, SKULKER_TILE_INDEX, STAIRCASE_TILE_INDEX, STALKER_TILE_INDEX, TILE_SIZE,
    TileAtlas, WALL_TILE_INDEX, WARLORD_TILE_INDEX,
};
use crate::game::{EnemyArchetype, GameState, Tile};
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

/// Index into `dungeon_tiles.png` (see `TileAtlas`) this tile is drawn with.
pub(crate) fn tile_atlas_index(tile: Tile) -> usize {
    match tile {
        Tile::Wall => WALL_TILE_INDEX,
        Tile::Floor => FLOOR_TILE_INDEX,
        Tile::Staircase => STAIRCASE_TILE_INDEX,
    }
}

/// Index into `dungeon_tiles.png` this enemy archetype is drawn with.
pub(crate) fn enemy_atlas_index(archetype: EnemyArchetype) -> usize {
    match archetype {
        EnemyArchetype::Skulker => SKULKER_TILE_INDEX,
        EnemyArchetype::Crawler => CRAWLER_TILE_INDEX,
        EnemyArchetype::Stalker => STALKER_TILE_INDEX,
        EnemyArchetype::Brute => BRUTE_TILE_INDEX,
        EnemyArchetype::Warlord => WARLORD_TILE_INDEX,
    }
}

/// Builds a `TILE_SIZE`-square sprite showing atlas slice `index` from
/// `tile_atlas`, tinted `Color::WHITE` (untinted — see `GLYPH_BASE_TINT`).
pub(crate) fn atlas_sprite(tile_atlas: &TileAtlas, index: usize) -> Sprite {
    Sprite {
        image: tile_atlas.image.clone(),
        custom_size: Some(Vec2::splat(TILE_SIZE)),
        texture_atlas: Some(TextureAtlas {
            layout: tile_atlas.layout.clone(),
            index,
        }),
        ..default()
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
