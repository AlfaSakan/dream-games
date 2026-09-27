use bevy::prelude::*;

use crate::game::{ENEMY_CAP, GameState};
use crate::rewards::SkillCard;

pub(crate) const TILE_SIZE: f32 = 24.0;
pub(crate) const HP_BAR_WIDTH: f32 = TILE_SIZE * 0.9;
pub(crate) const HP_BAR_HEIGHT: f32 = 4.0;
pub(crate) const HP_BAR_Y_OFFSET: f32 = TILE_SIZE * 0.65;

pub(crate) const PLAYER_GLYPH_COLOR: Color = Color::srgb(1.0, 0.9, 0.2);
pub(crate) const ENEMY_GLYPH_COLOR: Color = Color::srgb(0.9, 0.2, 0.2);
pub(crate) const PLAYER_HP_FG_COLOR: Color = Color::srgb(0.2, 0.9, 0.3);
pub(crate) const ENEMY_HP_FG_COLOR: Color = Color::srgb(0.9, 0.2, 0.2);

/// Colour a glyph / HP bar is tinted with for the brief moment after its
/// owner takes damage, before it returns to its base colour.
pub(crate) const FLASH_COLOR: Color = Color::WHITE;
pub(crate) const FLASH_DURATION: f32 = 0.15;

pub(crate) const DAMAGE_TEXT_COLOR: Color = Color::srgb(1.0, 0.25, 0.25);
pub(crate) const DAMAGE_TEXT_DURATION: f32 = 0.75;
pub(crate) const DAMAGE_TEXT_FONT_SIZE: f32 = TILE_SIZE * 0.75;
/// How far, in world units per second, a floating damage number drifts up.
pub(crate) const RISE_SPEED: f32 = 24.0;
/// Fixed pool size for floating damage numbers: every enemy plus the player
/// can land/take a hit in the same turn, so this is the most that can be
/// shown at once.
pub(crate) const FLOATING_TEXT_CAP: usize = ENEMY_CAP + 1;

/// `layout_generation` only changes when a brand-new dungeon layout is
/// generated (startup / restart), not on every turn's `step()` call — it
/// lets `sync_tile_glyphs` skip re-stringifying the whole tile grid on turns
/// where the layout hasn't changed.
#[derive(Resource)]
pub(crate) struct Level {
    pub(crate) state: GameState,
    pub(crate) layout_generation: u32,
}

#[derive(Component)]
pub(crate) struct PlayerGlyph;

#[derive(Component)]
pub(crate) struct EnemyGlyph;

/// Tags a per-slot enemy glyph / HP bar entity with its index into
/// `GameState.enemies`. A fixed pool of `ENEMY_CAP` slots is pre-spawned once
/// (mirroring `TileGlyph`'s fixed-pool pattern) and hidden/repositioned per
/// frame rather than spawned/despawned per level.
#[derive(Component)]
pub(crate) struct EnemyId(pub(crate) usize);

#[derive(Component)]
pub(crate) struct PlayerHpBarBg;

#[derive(Component)]
pub(crate) struct PlayerHpBarFg;

#[derive(Component)]
pub(crate) struct EnemyHpBarBg;

#[derive(Component)]
pub(crate) struct EnemyHpBarFg;

#[derive(Component)]
pub(crate) struct RestartScreenGlyph;

/// One of the 3 reward-card choice lines shown while
/// `Status::ChoosingReward`, tagged with its slot index (0/1/2) into
/// `GameState::reward_offer`.
#[derive(Component)]
pub(crate) struct RewardCardGlyph(pub(crate) usize);

pub(crate) const REWARD_CARD_LINE_HEIGHT: f32 = TILE_SIZE * 1.4;
/// Vertical gap below the `RestartScreenGlyph` heading before the first
/// reward-card line, so the two don't render on top of each other — both are
/// otherwise centered at the same (0, 0) origin.
pub(crate) const REWARD_CARD_HEADER_OFFSET: f32 = TILE_SIZE * 1.5;

#[derive(Component)]
pub(crate) struct DepthHud;

/// UI-only: which owned active skill (if any) is armed, awaiting a
/// direction key. Not part of `GameState`/pure game logic — arming has no
/// turn-consuming effect, so it has no representation in `PlayerAction`; see
/// `PlayerAction::UseSkill`'s doc comment.
#[derive(Resource, Default)]
pub(crate) struct ArmedSkill(pub(crate) Option<SkillCard>);

/// One of the fixed active-skill status lines shown once that skill is
/// owned, tagged with which skill it reports on.
#[derive(Component)]
pub(crate) struct ActiveSkillHud(pub(crate) SkillCard);

/// Tints whatever it is attached to (a glyph's `TextColor` or an HP bar's
/// `Sprite`) with `FLASH_COLOR` for the length of `timer`, then restores
/// `base_color` and removes itself. Re-inserting it on an entity that is
/// already flashing simply restarts the timer.
#[derive(Component)]
pub(crate) struct DamageFlash {
    pub(crate) timer: Timer,
    pub(crate) base_color: Color,
}

/// A "-N" number that drifts upward and fades out. It is an independent
/// entity rather than a child of the damaged character, so it survives —
/// and keeps animating — even when a killing blow hides the enemy's glyph.
#[derive(Component)]
pub(crate) struct FloatingDamageText {
    pub(crate) timer: Timer,
}

/// Tags a tile-background glyph with the index into `GameState.tiles` it
/// renders. `generate_level` always produces a `GRID_WIDTH`x`GRID_HEIGHT`
/// grid regardless of seed, so the same fixed set of tile entities can be
/// re-synced to a freshly generated `GameState` on restart rather than
/// despawned and respawned.
#[derive(Component)]
pub(crate) struct TileGlyph {
    pub(crate) index: usize,
}
