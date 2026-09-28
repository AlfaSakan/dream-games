use bevy::prelude::*;

use crate::components::{
    AudioAssets, DAMAGE_TEXT_COLOR, DAMAGE_TEXT_DURATION, DAMAGE_TEXT_FONT_SIZE,
    DEPTH_HUD_PANEL_FILL_COLOR, DEPTH_HUD_PANEL_HEIGHT, DEPTH_HUD_PANEL_WIDTH, DepthHud,
    DepthHudPanel, ENEMY_HP_FG_COLOR, EnemyGlyph, EnemyHpBarBg, EnemyHpBarFg, EnemyId,
    FLOATING_TEXT_CAP, FloatingDamageText, HP_BAR_HEIGHT, HP_BAR_WIDTH, HP_BAR_Y_OFFSET, Level,
    OWNED_SKILL_HUD_LINE_HEIGHT,
    OWNED_SKILL_HUD_PANEL_HEIGHT, OWNED_SKILL_HUD_PANEL_WIDTH, OwnedSkillHud, OwnedSkillHudPanel,
    OwnedSkillHudPanelBorder, PANEL_BORDER_COLOR, PANEL_BORDER_INSET, PLAYER_HP_FG_COLOR,
    PLAYER_TILE_INDEX, PlayerGlyph, PlayerHpBarBg, PlayerHpBarFg, REWARD_CARD_HEADER_OFFSET,
    REWARD_CARD_LINE_HEIGHT, REWARD_CARD_PANEL_HEIGHT, REWARD_CARD_PANEL_WIDTH,
    RestartScreenGlyph, RewardCardGlyph, RewardCardPanelBorder, RewardCardPanelFill,
    SKILL_FX_CAP, SkillEffectFx, TILE_ATLAS_COLUMNS, TILE_ATLAS_ROWS, TILE_ATLAS_TILE_PX,
    TILE_SIZE, TileAtlas, TileGlyph,
};
use crate::game::{ENEMY_CAP, EnemyArchetype, GRID_HEIGHT, GRID_WIDTH, STARTING_DEPTH};
use crate::render::{atlas_sprite, enemy_atlas_index, hp_bar_translation, tile_atlas_index, tile_translation};
use crate::rewards::SkillCard;

pub(crate) fn spawn_camera(mut commands: Commands) {
    commands.spawn(Camera2d);
}

/// Loads `assets/tiles/dungeon_tiles.png` and slices it into the fixed grid
/// every tile/player/enemy sprite indexes into, then inserts the result as
/// the `TileAtlas` resource. Must run before `spawn_level` (see `main.rs`'s
/// `.chain()`'d Startup ordering) since that system reads `Res<TileAtlas>`.
#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
pub(crate) fn setup_tile_atlas(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    mut layouts: ResMut<Assets<TextureAtlasLayout>>,
) {
    let image = asset_server.load("tiles/dungeon_tiles.png");
    let layout = layouts.add(TextureAtlasLayout::from_grid(
        UVec2::splat(TILE_ATLAS_TILE_PX),
        TILE_ATLAS_COLUMNS,
        TILE_ATLAS_ROWS,
        None,
        None,
    ));
    commands.insert_resource(TileAtlas { image, layout });
}

/// Loads every BGM/SFX clip under `assets/audio/` (see `CREDITS.txt` there)
/// and inserts the result as the `AudioAssets` resource, mirroring
/// `setup_tile_atlas`. Must run before `spawn_bgm` and before any system that
/// plays a sound off `Res<AudioAssets>`.
#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
pub(crate) fn setup_audio_assets(mut commands: Commands, asset_server: Res<AssetServer>) {
    commands.insert_resource(AudioAssets {
        music_dungeon_theme: asset_server.load("audio/music/dungeon_theme.mp3"),
        sfx_attack_hit: asset_server.load("audio/sfx/attack_hit.mp3"),
        sfx_enemy_death: asset_server.load("audio/sfx/enemy_death.mp3"),
        sfx_player_damage: asset_server.load("audio/sfx/player_damage.mp3"),
        sfx_player_death: asset_server.load("audio/sfx/player_death.mp3"),
        sfx_item_pickup: asset_server.load("audio/sfx/item_pickup.mp3"),
        sfx_level_up: asset_server.load("audio/sfx/level_up.mp3"),
        sfx_ui_select: asset_server.load("audio/sfx/ui_select.mp3"),
    });
}

/// Starts the looping dungeon BGM once at startup. Runs after
/// `setup_audio_assets` (see `main.rs`'s `.chain()`'d Startup ordering).
#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
pub(crate) fn spawn_bgm(mut commands: Commands, audio: Res<AudioAssets>) {
    commands.spawn((
        AudioPlayer(audio.music_dungeon_theme.clone()),
        PlaybackSettings::LOOP,
    ));
}

/// Spawns a two-layer bordered panel: a full-size `border_marker` sprite in
/// `PANEL_BORDER_COLOR`, plus a `fill_marker` sprite inset by
/// `PANEL_BORDER_INSET` on each side and offset `0.1` above it on the Z axis.
/// Shared by reward cards, the owned-skill HUD, and `DepthHud` so the whole
/// HUD reads as one consistent panel style.
fn spawn_bordered_panel(
    commands: &mut Commands,
    translation: Vec3,
    size: Vec2,
    fill_color: Color,
    visibility: Visibility,
    border_marker: impl Bundle,
    fill_marker: impl Bundle,
) {
    commands.spawn((
        Sprite {
            color: PANEL_BORDER_COLOR,
            custom_size: Some(size),
            ..default()
        },
        Transform::from_translation(translation),
        visibility,
        border_marker,
    ));

    commands.spawn((
        Sprite {
            color: fill_color,
            custom_size: Some(size - Vec2::splat(PANEL_BORDER_INSET * 2.0)),
            ..default()
        },
        Transform::from_translation(translation + Vec3::new(0.0, 0.0, 0.1)),
        visibility,
        fill_marker,
    ));
}

#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
pub(crate) fn spawn_level(mut commands: Commands, level: Res<Level>, tile_atlas: Res<TileAtlas>) {
    let state = &level.state;
    for y in 0..state.height {
        for x in 0..state.width {
            #[allow(clippy::cast_sign_loss)] // loop bounds are non-negative by construction
            let idx = (y * state.width + x) as usize;
            commands.spawn((
                atlas_sprite(&tile_atlas, tile_atlas_index(state.tiles[idx])),
                Transform::from_translation(tile_translation(x, y, state)),
                TileGlyph { index: idx },
            ));
        }
    }

    commands.spawn((
        atlas_sprite(&tile_atlas, PLAYER_TILE_INDEX),
        Transform::from_translation(tile_translation(state.player.x, state.player.y, state)),
        PlayerGlyph,
    ));

    for i in 0..ENEMY_CAP {
        let (index, translation, visibility) = match state.enemies.get(i) {
            Some(enemy) => (
                enemy_atlas_index(enemy.archetype),
                tile_translation(enemy.position.x, enemy.position.y, state),
                Visibility::Visible,
            ),
            // Unused slot: the sprite index is whatever `sync_enemy_glyph`
            // writes the first time this slot is occupied, so the
            // placeholder is arbitrary.
            None => (
                enemy_atlas_index(EnemyArchetype::Crawler),
                Vec3::ZERO,
                Visibility::Hidden,
            ),
        };

        commands.spawn((
            atlas_sprite(&tile_atlas, index),
            Transform::from_translation(translation),
            visibility,
            EnemyGlyph,
            EnemyId(i),
        ));

        spawn_hp_bar(
            &mut commands,
            translation + Vec3::new(0.0, HP_BAR_Y_OFFSET, 1.0),
            ENEMY_HP_FG_COLOR,
            (EnemyHpBarBg, EnemyId(i)),
            (EnemyHpBarFg, EnemyId(i)),
        );
    }

    spawn_hp_bar(
        &mut commands,
        hp_bar_translation(state.player.x, state.player.y, state),
        PLAYER_HP_FG_COLOR,
        PlayerHpBarBg,
        PlayerHpBarFg,
    );
}

fn spawn_hp_bar(
    commands: &mut Commands,
    translation: Vec3,
    fg_color: Color,
    bg_marker: impl Bundle,
    fg_marker: impl Bundle,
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

#[allow(clippy::cast_precision_loss)] // grid coords are tile counts, far below f32's 24-bit mantissa
pub(crate) fn spawn_hud(mut commands: Commands) {
    let panel_translation = Vec3::new(
        -(GRID_WIDTH as f32) * TILE_SIZE / 2.0 + DEPTH_HUD_PANEL_WIDTH / 2.0 - PANEL_BORDER_INSET,
        (GRID_HEIGHT as f32) * TILE_SIZE / 2.0 + TILE_SIZE + TILE_SIZE * 0.3,
        9.0,
    );
    spawn_bordered_panel(
        &mut commands,
        panel_translation,
        Vec2::new(DEPTH_HUD_PANEL_WIDTH, DEPTH_HUD_PANEL_HEIGHT),
        DEPTH_HUD_PANEL_FILL_COLOR,
        Visibility::Visible,
        DepthHudPanel,
        DepthHudPanel,
    );

    commands.spawn((
        Text2d::new(format!("Depth: {STARTING_DEPTH}")),
        TextFont {
            font_size: TILE_SIZE * 0.8,
            ..default()
        },
        TextColor(Color::WHITE),
        Transform::from_translation(Vec3::new(
            -(GRID_WIDTH as f32) * TILE_SIZE / 2.0,
            (GRID_HEIGHT as f32) * TILE_SIZE / 2.0 + TILE_SIZE,
            10.0,
        )),
        DepthHud,
    ));
}

/// Pre-spawns one status line + rarity-tinted panel per possible owned skill
/// (active and passive — `SkillCard::ALL`), below `DepthHud`, hidden until
/// that skill is owned — mirroring `RewardCardGlyph`'s
/// fixed-pool-of-hidden-lines pattern. This is the persistent "skills you've
/// picked" row the reward-card panels (see `spawn_reward_screen`) feed into.
#[allow(clippy::cast_precision_loss)] // grid coords / small loop index, far below f32's 24-bit mantissa
pub(crate) fn spawn_owned_skill_hud(mut commands: Commands) {
    let origin_x = -(GRID_WIDTH as f32) * TILE_SIZE / 2.0;
    for (i, skill) in SkillCard::ALL.into_iter().enumerate() {
        let y = (GRID_HEIGHT as f32) * TILE_SIZE / 2.0 - OWNED_SKILL_HUD_LINE_HEIGHT * i as f32;

        spawn_bordered_panel(
            &mut commands,
            Vec3::new(origin_x + OWNED_SKILL_HUD_PANEL_WIDTH / 2.0, y, 4.0),
            Vec2::new(OWNED_SKILL_HUD_PANEL_WIDTH, OWNED_SKILL_HUD_PANEL_HEIGHT),
            Color::NONE,
            Visibility::Hidden,
            OwnedSkillHudPanelBorder(skill),
            OwnedSkillHudPanel(skill),
        );

        commands.spawn((
            Text2d::new(""),
            TextFont {
                font_size: TILE_SIZE * 0.6,
                ..default()
            },
            TextColor(Color::WHITE),
            Transform::from_translation(Vec3::new(origin_x, y, 5.0)),
            Visibility::Hidden,
            OwnedSkillHud(skill),
        ));
    }
}

pub(crate) fn spawn_restart_screen(mut commands: Commands) {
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

/// Pre-spawns the fixed 3-slot pool of reward-card choice lines plus their
/// backing border/fill panels, hidden until `Status::ChoosingReward`,
/// mirroring `spawn_restart_screen`'s pattern.
pub(crate) fn spawn_reward_screen(mut commands: Commands) {
    for i in 0..3usize {
        #[allow(clippy::cast_precision_loss)] // i is at most 2
        let y = -REWARD_CARD_HEADER_OFFSET - REWARD_CARD_LINE_HEIGHT * i as f32;

        spawn_bordered_panel(
            &mut commands,
            Vec3::new(0.0, y, 5.0),
            Vec2::new(REWARD_CARD_PANEL_WIDTH, REWARD_CARD_PANEL_HEIGHT),
            Color::NONE,
            Visibility::Hidden,
            RewardCardPanelBorder(i),
            RewardCardPanelFill(i),
        );

        commands.spawn((
            Text2d::new(""),
            TextFont {
                font_size: TILE_SIZE * 0.8,
                ..default()
            },
            TextColor(Color::WHITE),
            Transform::from_translation(Vec3::new(0.0, y, 10.0)),
            Visibility::Hidden,
            RewardCardGlyph(i),
        ));
    }
}

/// Pre-spawns the fixed `FLOATING_TEXT_CAP` pool of floating-damage-number
/// entities, all hidden, so `spawn_floating_damage_text` never needs to
/// spawn a new entity per hit — see that function's doc comment.
pub(crate) fn spawn_floating_text_pool(mut commands: Commands) {
    for _ in 0..FLOATING_TEXT_CAP {
        commands.spawn((
            Text2d::new(""),
            TextFont {
                font_size: DAMAGE_TEXT_FONT_SIZE,
                ..default()
            },
            TextColor(DAMAGE_TEXT_COLOR),
            Transform::default(),
            Visibility::Hidden,
            FloatingDamageText {
                timer: Timer::from_seconds(DAMAGE_TEXT_DURATION, TimerMode::Once),
                base_color: DAMAGE_TEXT_COLOR,
            },
        ));
    }
}

/// Pre-spawns the fixed `SKILL_FX_CAP` pool of `SkillEffectFx` beam/trail
/// entities, all hidden — see `sync::spawn_skill_effect_fx`.
pub(crate) fn spawn_skill_fx_pool(mut commands: Commands) {
    for _ in 0..SKILL_FX_CAP {
        commands.spawn((
            Sprite {
                color: Color::NONE,
                ..default()
            },
            Transform::default(),
            Visibility::Hidden,
            SkillEffectFx {
                timer: Timer::from_seconds(1.0, TimerMode::Once),
                base_color: Color::NONE,
            },
        ));
    }
}
