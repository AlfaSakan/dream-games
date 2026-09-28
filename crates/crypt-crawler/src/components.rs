use bevy::prelude::*;

use crate::game::{ENEMY_CAP, GameState};
use crate::rewards::SkillCard;

pub(crate) const TILE_SIZE: f32 = 24.0;
pub(crate) const HP_BAR_WIDTH: f32 = TILE_SIZE * 0.9;
pub(crate) const HP_BAR_HEIGHT: f32 = 4.0;
pub(crate) const HP_BAR_Y_OFFSET: f32 = TILE_SIZE * 0.65;

pub(crate) const PLAYER_HP_FG_COLOR: Color = Color::srgb(0.2, 0.9, 0.3);
pub(crate) const ENEMY_HP_FG_COLOR: Color = Color::srgb(0.9, 0.2, 0.2);

/// Colour a glyph / HP bar is tinted with for the brief moment after its
/// owner takes damage, before it returns to its base colour.
pub(crate) const FLASH_COLOR: Color = Color::WHITE;
pub(crate) const FLASH_DURATION: f32 = 0.15;

/// Base (untinted) sprite tint for a player/enemy atlas glyph — the tile
/// texture itself supplies the visible color, so `WHITE` is a multiply
/// identity that leaves it unchanged.
pub(crate) const GLYPH_BASE_TINT: Color = Color::WHITE;
/// Overbright tint used to flash a *textured* glyph sprite on a hit. A plain
/// `Color::WHITE` tint would be a no-op multiply against the atlas texture's
/// own colors (unlike the old plain-text glyphs, which `TextColor` painted
/// directly) — values driven above 1.0 blow the multiplied result out toward
/// white instead, since there is no HDR/bloom pass to otherwise clamp it.
pub(crate) const GLYPH_FLASH_TINT: Color = Color::srgb(6.0, 6.0, 6.0);

/// Grid layout of `assets/tiles/dungeon_tiles.png` (Kenney "Tiny Dungeon",
/// CC0 — see `assets/tiles/CREDITS.txt`): 12x11 16px tiles, no spacing.
pub(crate) const TILE_ATLAS_COLUMNS: u32 = 12;
pub(crate) const TILE_ATLAS_ROWS: u32 = 11;
pub(crate) const TILE_ATLAS_TILE_PX: u32 = 16;

/// A staggered blue-grey brick tile (no brown bleeding through, unlike index
/// 4's decorative corner-block variant, and less mechanical-looking than
/// index 37's flat horizontal-stripe brick) — reads clearly as stone against
/// the brown/tan floor tile while still looking like a proper brick wall
/// when tiled.
pub(crate) const WALL_TILE_INDEX: usize = 40;
pub(crate) const FLOOR_TILE_INDEX: usize = 24;
/// A stone-framed dungeon door — Tiny Dungeon has no literal staircase tile,
/// and a doorway reads much more clearly as "the way to the next level" than
/// index 50's generic hazard-stripe icon.
pub(crate) const STAIRCASE_TILE_INDEX: usize = 45;
pub(crate) const PLAYER_TILE_INDEX: usize = 96;
pub(crate) const SKULKER_TILE_INDEX: usize = 120;
pub(crate) const CRAWLER_TILE_INDEX: usize = 122;
pub(crate) const STALKER_TILE_INDEX: usize = 111;
pub(crate) const BRUTE_TILE_INDEX: usize = 109;
pub(crate) const WARLORD_TILE_INDEX: usize = 98;

/// The loaded `dungeon_tiles.png` spritesheet and its slice layout, shared by
/// every tile/player/enemy sprite so each one only needs an index into it.
#[derive(Resource)]
pub(crate) struct TileAtlas {
    pub(crate) image: Handle<Image>,
    pub(crate) layout: Handle<TextureAtlasLayout>,
}

/// Every loaded sound handle, shared by the BGM-start system and every SFX
/// trigger — see `assets/audio/CREDITS.txt`. Mirrors `TileAtlas`: loaded once
/// by `setup_audio_assets` and read (never mutated) everywhere else.
#[derive(Resource)]
pub(crate) struct AudioAssets {
    pub(crate) music_dungeon_theme: Handle<AudioSource>,
    pub(crate) sfx_attack_hit: Handle<AudioSource>,
    pub(crate) sfx_enemy_death: Handle<AudioSource>,
    pub(crate) sfx_player_damage: Handle<AudioSource>,
    pub(crate) sfx_player_death: Handle<AudioSource>,
    pub(crate) sfx_item_pickup: Handle<AudioSource>,
    pub(crate) sfx_level_up: Handle<AudioSource>,
    pub(crate) sfx_ui_select: Handle<AudioSource>,
}

pub(crate) const DAMAGE_TEXT_COLOR: Color = Color::srgb(1.0, 0.25, 0.25);
/// Reflected-damage number color (Thorns), distinct from a plain hit so a
/// reflected tick reads differently from the attack that provoked it.
pub(crate) const THORNS_TEXT_COLOR: Color = Color::srgb(1.0, 0.6, 0.15);
/// Healed-HP number color (Lifesteal).
pub(crate) const HEAL_TEXT_COLOR: Color = Color::srgb(0.3, 1.0, 0.4);
pub(crate) const DAMAGE_TEXT_DURATION: f32 = 0.75;
pub(crate) const DAMAGE_TEXT_FONT_SIZE: f32 = TILE_SIZE * 0.75;
/// How far, in world units per second, a floating damage number drifts up.
pub(crate) const RISE_SPEED: f32 = 24.0;
/// Fixed pool size for floating damage numbers. Sized for every enemy plus
/// the player taking damage, plus a Lifesteal heal number and one Thorns
/// reflect number landing in the same turn.
pub(crate) const FLOATING_TEXT_CAP: usize = ENEMY_CAP + 3;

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

/// The dark border behind a reward-card slot's text line, giving it a
/// panel-like edge. Sized `REWARD_CARD_PANEL_WIDTH`x`REWARD_CARD_PANEL_HEIGHT`.
#[derive(Component)]
pub(crate) struct RewardCardPanelBorder(pub(crate) usize);

/// The rarity-tinted fill inset within a `RewardCardPanelBorder`, so a
/// Legendary card's panel reads as visibly different from a Common one.
#[derive(Component)]
pub(crate) struct RewardCardPanelFill(pub(crate) usize);

pub(crate) const REWARD_CARD_LINE_HEIGHT: f32 = TILE_SIZE * 1.4;
/// Vertical gap below the `RestartScreenGlyph` heading before the first
/// reward-card line, so the two don't render on top of each other — both are
/// otherwise centered at the same (0, 0) origin.
pub(crate) const REWARD_CARD_HEADER_OFFSET: f32 = TILE_SIZE * 1.5;

pub(crate) const REWARD_CARD_PANEL_WIDTH: f32 = TILE_SIZE * 16.0;
pub(crate) const REWARD_CARD_PANEL_HEIGHT: f32 = REWARD_CARD_LINE_HEIGHT * 0.9;
/// How far a bordered panel's tinted/solid fill is inset from its border on
/// each side. Shared by reward cards, the owned-skill HUD, and `DepthHud`.
pub(crate) const PANEL_BORDER_INSET: f32 = 3.0;
pub(crate) const PANEL_BORDER_COLOR: Color = Color::srgb(0.15, 0.15, 0.2);

#[derive(Component)]
pub(crate) struct DepthHud;

/// The static backing panel behind `DepthHud`'s text, always visible (no
/// rarity tint, no show/hide toggling) — just gives the depth counter a
/// solid background instead of floating directly over the tile grid.
#[derive(Component)]
pub(crate) struct DepthHudPanel;

pub(crate) const DEPTH_HUD_PANEL_WIDTH: f32 = TILE_SIZE * 6.0;
pub(crate) const DEPTH_HUD_PANEL_HEIGHT: f32 = TILE_SIZE * 1.1;
pub(crate) const DEPTH_HUD_PANEL_FILL_COLOR: Color = Color::srgba(0.1, 0.1, 0.15, 0.6);

/// UI-only: which owned active skill (if any) is armed, awaiting a
/// direction key. Not part of `GameState`/pure game logic — arming has no
/// turn-consuming effect, so it has no representation in `PlayerAction`; see
/// `PlayerAction::UseSkill`'s doc comment.
#[derive(Resource, Default)]
pub(crate) struct ArmedSkill(pub(crate) Option<SkillCard>);

/// One of the fixed owned-skill status lines shown once that skill (active
/// or passive) is owned, tagged with which skill it reports on. Shown as a
/// small rarity-tinted panel (`OwnedSkillHudPanel`) + this text label,
/// stacked in `SkillCard::ALL` order below `DepthHud`.
#[derive(Component)]
pub(crate) struct OwnedSkillHud(pub(crate) SkillCard);

/// The rarity-tinted fill inset behind an `OwnedSkillHud` line, paired with
/// an `OwnedSkillHudPanelBorder` — mirrors `RewardCardPanelFill`.
#[derive(Component)]
pub(crate) struct OwnedSkillHudPanel(pub(crate) SkillCard);

/// The dark border around an owned-skill HUD panel, giving it the same
/// panel-like edge as a reward card. Shown/hidden in lockstep with its
/// `OwnedSkillHudPanel` fill, but never changes color.
#[derive(Component)]
pub(crate) struct OwnedSkillHudPanelBorder(pub(crate) SkillCard);

pub(crate) const OWNED_SKILL_HUD_LINE_HEIGHT: f32 = TILE_SIZE;
pub(crate) const OWNED_SKILL_HUD_PANEL_WIDTH: f32 = TILE_SIZE * 7.0;
pub(crate) const OWNED_SKILL_HUD_PANEL_HEIGHT: f32 = TILE_SIZE * 0.9;

/// Tints whatever it is attached to (a glyph's `TextColor` or an HP bar's
/// `Sprite`) with `flash_color` for the length of `timer`, then restores
/// `base_color` and removes itself. Re-inserting it on an entity that is
/// already flashing simply restarts the timer. `flash_color` is `FLASH_COLOR`
/// (white) for a hit, but e.g. `HEAL_TEXT_COLOR` (green) for a Lifesteal
/// pulse — so a heal reads differently from a hit even if both land the same
/// turn.
#[derive(Component)]
pub(crate) struct DamageFlash {
    pub(crate) timer: Timer,
    pub(crate) base_color: Color,
    pub(crate) flash_color: Color,
}

/// A "-N"/"+N" number that drifts upward and fades out. It is an independent
/// entity rather than a child of the damaged character, so it survives —
/// and keeps animating — even when a killing blow hides the enemy's glyph.
/// `base_color` is set per-use at claim time (`spawn_floating_text`) so the
/// same pool can show a red damage number, an orange Thorns reflect number,
/// or a green Lifesteal heal number.
#[derive(Component)]
pub(crate) struct FloatingDamageText {
    pub(crate) timer: Timer,
    pub(crate) base_color: Color,
}

/// An axis-aligned beam/trail effect between two tile positions — the shared
/// rendering for Ranged Attack's beam and Dash's motion trail, differing only
/// in the color/thickness/duration passed to `spawn_skill_effect_fx`.
/// `base_color` drives its fade, exactly like `FloatingDamageText`.
#[derive(Component)]
pub(crate) struct SkillEffectFx {
    pub(crate) timer: Timer,
    pub(crate) base_color: Color,
}

/// Fixed pool size for `SkillEffectFx`: only one active skill can be used per
/// turn, but 2 slots avoid any edge-case contention with headroom to spare.
pub(crate) const SKILL_FX_CAP: usize = 2;

pub(crate) const RANGED_BEAM_COLOR: Color = Color::srgb(1.0, 0.9, 0.25);
pub(crate) const RANGED_BEAM_THICKNESS: f32 = 5.0;
pub(crate) const RANGED_BEAM_DURATION: f32 = 0.25;

pub(crate) const DASH_TRAIL_COLOR: Color = Color::srgba(0.3, 0.85, 1.0, 0.6);
pub(crate) const DASH_TRAIL_THICKNESS: f32 = TILE_SIZE * 0.5;
pub(crate) const DASH_TRAIL_DURATION: f32 = 0.2;

/// Tags a tile-background glyph with the index into `GameState.tiles` it
/// renders. `generate_level` always produces a `GRID_WIDTH`x`GRID_HEIGHT`
/// grid regardless of seed, so the same fixed set of tile entities can be
/// re-synced to a freshly generated `GameState` on restart rather than
/// despawned and respawned.
#[derive(Component)]
pub(crate) struct TileGlyph {
    pub(crate) index: usize,
}
