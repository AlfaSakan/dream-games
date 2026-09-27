use bevy::prelude::*;

use crate::components::{
    DAMAGE_TEXT_COLOR, DAMAGE_TEXT_DURATION, DAMAGE_TEXT_FONT_SIZE, DEPTH_HUD_PANEL_FILL_COLOR,
    DEPTH_HUD_PANEL_HEIGHT, DEPTH_HUD_PANEL_WIDTH, DepthHud, DepthHudPanel, ENEMY_GLYPH_COLOR,
    ENEMY_HP_FG_COLOR, EnemyGlyph, EnemyHpBarBg, EnemyHpBarFg, EnemyId, FLOATING_TEXT_CAP,
    FloatingDamageText, HP_BAR_HEIGHT, HP_BAR_WIDTH, HP_BAR_Y_OFFSET, Level,
    OWNED_SKILL_HUD_LINE_HEIGHT, OWNED_SKILL_HUD_PANEL_HEIGHT, OWNED_SKILL_HUD_PANEL_WIDTH,
    OwnedSkillHud, OwnedSkillHudPanel, OwnedSkillHudPanelBorder, PANEL_BORDER_COLOR,
    PANEL_BORDER_INSET, PLAYER_GLYPH_COLOR, PLAYER_HP_FG_COLOR, PlayerGlyph, PlayerHpBarBg,
    PlayerHpBarFg, REWARD_CARD_HEADER_OFFSET, REWARD_CARD_LINE_HEIGHT, REWARD_CARD_PANEL_HEIGHT,
    REWARD_CARD_PANEL_WIDTH, RestartScreenGlyph, RewardCardGlyph, RewardCardPanelBorder,
    RewardCardPanelFill, SKILL_FX_CAP, SkillEffectFx, TILE_SIZE, TileGlyph,
};
use crate::game::{ENEMY_CAP, EnemyArchetype, GRID_HEIGHT, GRID_WIDTH, STARTING_DEPTH};
use crate::render::{hp_bar_translation, tile_glyph_and_color, tile_translation};
use crate::rewards::SkillCard;

pub(crate) fn spawn_camera(mut commands: Commands) {
    commands.spawn(Camera2d);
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
pub(crate) fn spawn_level(mut commands: Commands, level: Res<Level>) {
    let state = &level.state;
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
        TextColor(PLAYER_GLYPH_COLOR),
        Transform::from_translation(tile_translation(state.player.x, state.player.y, state)),
        PlayerGlyph,
    ));

    for i in 0..ENEMY_CAP {
        let (glyph, translation, visibility) = match state.enemies.get(i) {
            Some(enemy) => (
                enemy.archetype.glyph(),
                tile_translation(enemy.position.x, enemy.position.y, state),
                Visibility::Visible,
            ),
            // Unused slot: the glyph is whatever `sync_enemy_glyph` writes the
            // first time this slot is occupied, so the placeholder is arbitrary.
            None => (
                EnemyArchetype::Crawler.glyph(),
                Vec3::ZERO,
                Visibility::Hidden,
            ),
        };

        commands.spawn((
            Text2d::new(glyph),
            TextFont {
                font_size: TILE_SIZE,
                ..default()
            },
            TextColor(ENEMY_GLYPH_COLOR),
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
