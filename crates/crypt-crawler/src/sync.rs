use bevy::prelude::*;

use crate::components::{
    DAMAGE_TEXT_DURATION, DamageFlash, DepthHud, EnemyGlyph, EnemyHpBarBg, EnemyHpBarFg, EnemyId,
    FloatingDamageText, HP_BAR_Y_OFFSET, Level, OwnedSkillHud, OwnedSkillHudPanel,
    OwnedSkillHudPanelBorder, PlayerGlyph, PlayerHpBarBg, PlayerHpBarFg, RISE_SPEED,
    RestartScreenGlyph, RewardCardGlyph, RewardCardPanelBorder, RewardCardPanelFill,
    SkillEffectFx, TileGlyph,
};
use crate::game::Status;
use crate::render::{
    enemy_atlas_index, hp_bar_translation, rarity_color, tile_atlas_index, tile_translation,
    update_hp_bar_fg,
};
use crate::rewards::{LIFESTEAL_MAGNITUDE, SkillCard, THORNS_MAGNITUDE};

/// The tile layout never changes within a level — only `layout_generation`
/// ticking (a brand-new dungeon, on startup/restart) should trigger
/// re-stringifying all `GRID_WIDTH * GRID_HEIGHT` tile glyphs, not every
/// turn's `level.is_changed()` (which also fires on player/enemy moves).
#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
pub(crate) fn sync_tile_glyphs(
    level: Res<Level>,
    mut last_synced_generation: Local<Option<u32>>,
    mut query: Query<(&TileGlyph, &mut Sprite)>,
) {
    if *last_synced_generation == Some(level.layout_generation) {
        return;
    }
    *last_synced_generation = Some(level.layout_generation);
    for (tile_glyph, mut sprite) in &mut query {
        if let Some(atlas) = sprite.texture_atlas.as_mut() {
            atlas.index = tile_atlas_index(level.state.tiles[tile_glyph.index]);
        }
    }
}

#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
pub(crate) fn sync_player_glyph(
    level: Res<Level>,
    mut query: Query<&mut Transform, With<PlayerGlyph>>,
) {
    if !level.is_changed() {
        return;
    }
    let Ok(mut transform) = query.single_mut() else {
        return;
    };
    transform.translation =
        tile_translation(level.state.player.x, level.state.player.y, &level.state);
}

/// Mirrors each pool slot's position, visibility, *and* glyph character: which
/// archetype occupies a slot changes whenever a new level is generated, so the
/// glyph is re-read here alongside the position rather than being fixed at
/// spawn time.
#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
pub(crate) fn sync_enemy_glyph(
    level: Res<Level>,
    mut query: Query<(&EnemyId, &mut Sprite, &mut Transform, &mut Visibility), With<EnemyGlyph>>,
) {
    if !level.is_changed() {
        return;
    }
    for (id, mut sprite, mut transform, mut visibility) in &mut query {
        match level.state.enemies.get(id.0) {
            Some(enemy) if enemy.hp > 0 => {
                if let Some(atlas) = sprite.texture_atlas.as_mut() {
                    atlas.index = enemy_atlas_index(enemy.archetype);
                }
                transform.translation =
                    tile_translation(enemy.position.x, enemy.position.y, &level.state);
                *visibility = Visibility::Visible;
            }
            _ => *visibility = Visibility::Hidden,
        }
    }
}

#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
#[allow(clippy::type_complexity)] // Bevy query filters read clearest inline here
pub(crate) fn sync_player_hp_bar(
    level: Res<Level>,
    mut bg_query: Query<&mut Transform, (With<PlayerHpBarBg>, Without<PlayerHpBarFg>)>,
    mut fg_query: Query<
        (&mut Sprite, &mut Transform),
        (With<PlayerHpBarFg>, Without<PlayerHpBarBg>),
    >,
) {
    if !level.is_changed() {
        return;
    }
    let base = hp_bar_translation(level.state.player.x, level.state.player.y, &level.state);
    if let Ok(mut bg_transform) = bg_query.single_mut() {
        bg_transform.translation = base;
    }
    if let Ok((mut sprite, mut fg_transform)) = fg_query.single_mut() {
        update_hp_bar_fg(
            &mut sprite,
            &mut fg_transform,
            base + Vec3::new(0.0, 0.0, 0.1),
            level.state.player_hp,
            level.state.player_max_hp,
        );
    }
}

#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
#[allow(clippy::type_complexity)] // Bevy query filters read clearest inline here
pub(crate) fn sync_enemy_hp_bar(
    level: Res<Level>,
    mut bg_query: Query<
        (&EnemyId, &mut Transform, &mut Visibility),
        (With<EnemyHpBarBg>, Without<EnemyHpBarFg>),
    >,
    mut fg_query: Query<
        (&EnemyId, &mut Sprite, &mut Transform, &mut Visibility),
        (With<EnemyHpBarFg>, Without<EnemyHpBarBg>),
    >,
) {
    if !level.is_changed() {
        return;
    }
    for (id, mut transform, mut visibility) in &mut bg_query {
        let Some(enemy) = level.state.enemies.get(id.0) else {
            *visibility = Visibility::Hidden;
            continue;
        };
        transform.translation =
            hp_bar_translation(enemy.position.x, enemy.position.y, &level.state);
        *visibility = if enemy.hp > 0 {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
    }
    for (id, mut sprite, mut transform, mut visibility) in &mut fg_query {
        let Some(enemy) = level.state.enemies.get(id.0) else {
            *visibility = Visibility::Hidden;
            continue;
        };
        let base = hp_bar_translation(enemy.position.x, enemy.position.y, &level.state);
        update_hp_bar_fg(
            &mut sprite,
            &mut transform,
            base + Vec3::new(0.0, 0.0, 0.1),
            enemy.hp,
            enemy.max_hp,
        );
        *visibility = if enemy.hp > 0 {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
    }
}

#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
pub(crate) fn sync_restart_screen(
    level: Res<Level>,
    mut query: Query<(&mut Text2d, &mut Visibility), With<RestartScreenGlyph>>,
) {
    if !level.is_changed() {
        return;
    }
    let Ok((mut text, mut visibility)) = query.single_mut() else {
        return;
    };
    match level.state.status {
        Status::Playing => {
            *visibility = Visibility::Hidden;
        }
        Status::Died => {
            text.0 = "You died. Press Enter to restart.".to_string();
            *visibility = Visibility::Visible;
        }
        Status::ChoosingReward => {
            text.0 = "Choose a reward — press 1, 2, or 3.".to_string();
            *visibility = Visibility::Visible;
        }
        Status::Descended => {
            text.0 = format!(
                "You reached the staircase! Press Enter to descend to depth {}.",
                level.state.depth + 1
            );
            *visibility = Visibility::Visible;
        }
    }
}

/// Shows/updates the 3 reward-card choice lines (+ backing panels) while
/// `Status::ChoosingReward` (name + rarity-scaled magnitude, tinted by
/// rarity), hides them otherwise.
#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
#[allow(clippy::type_complexity)] // Bevy query filters read clearest inline here
pub(crate) fn sync_reward_screen(
    level: Res<Level>,
    mut glyph_query: Query<
        (&RewardCardGlyph, &mut Text2d, &mut TextColor, &mut Visibility),
        (Without<RewardCardPanelBorder>, Without<RewardCardPanelFill>),
    >,
    mut border_query: Query<
        (&RewardCardPanelBorder, &mut Visibility),
        (Without<RewardCardGlyph>, Without<RewardCardPanelFill>),
    >,
    mut fill_query: Query<
        (&RewardCardPanelFill, &mut Sprite, &mut Visibility),
        (Without<RewardCardGlyph>, Without<RewardCardPanelBorder>),
    >,
) {
    if !level.is_changed() {
        return;
    }
    let active_offer = matches!(level.state.status, Status::ChoosingReward)
        .then(|| level.state.reward_offer)
        .flatten();

    for (id, mut text, mut color, mut visibility) in &mut glyph_query {
        let Some(offer) = active_offer.and_then(|offer| offer.get(id.0).copied()) else {
            *visibility = Visibility::Hidden;
            continue;
        };
        text.0 = format!(
            "{}. {} [{}]",
            id.0 + 1,
            offer.magnitude_label(),
            offer.rarity.name()
        );
        color.0 = rarity_color(offer.rarity);
        *visibility = Visibility::Visible;
    }

    for (id, mut visibility) in &mut border_query {
        *visibility = if active_offer.and_then(|offer| offer.get(id.0).copied()).is_some() {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
    }

    for (id, mut sprite, mut visibility) in &mut fill_query {
        let Some(offer) = active_offer.and_then(|offer| offer.get(id.0).copied()) else {
            *visibility = Visibility::Hidden;
            continue;
        };
        sprite.color = rarity_color(offer.rarity).with_alpha(0.25);
        *visibility = Visibility::Visible;
    }
}

#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
pub(crate) fn sync_depth_hud(level: Res<Level>, mut query: Query<&mut Text2d, With<DepthHud>>) {
    if !level.is_changed() {
        return;
    }
    let Ok(mut text) = query.single_mut() else {
        return;
    };
    text.0 = format!("Depth: {}", level.state.depth);
}

/// Shows every owned skill (active or passive) as a small rarity-tinted
/// panel + label, hidden until that skill is owned. Actives show
/// "[key] Name: READY" or "[key] Name: N" turns remaining; passives show
/// their rarity-scaled magnitude, e.g. "Thorns 25%".
#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
#[allow(clippy::type_complexity)] // Bevy query filters read clearest inline here
pub(crate) fn sync_owned_skill_hud(
    level: Res<Level>,
    mut text_query: Query<(&OwnedSkillHud, &mut Text2d, &mut Visibility), Without<OwnedSkillHudPanel>>,
    mut panel_query: Query<(&OwnedSkillHudPanel, &mut Sprite, &mut Visibility), Without<OwnedSkillHud>>,
    mut border_query: Query<
        (&OwnedSkillHudPanelBorder, &mut Visibility),
        (Without<OwnedSkillHud>, Without<OwnedSkillHudPanel>),
    >,
) {
    if !level.is_changed() {
        return;
    }
    for (hud, mut text, mut visibility) in &mut text_query {
        let Some(owned) = level.state.owned_skills.iter().find(|o| o.skill == hud.0) else {
            *visibility = Visibility::Hidden;
            continue;
        };
        text.0 = match hud.0 {
            SkillCard::RangedAttack | SkillCard::Dash => {
                let remaining = level
                    .state
                    .active_skill_cooldowns
                    .iter()
                    .find(|(s, _)| *s == hud.0)
                    .map_or(0, |(_, r)| *r);
                let (key_label, name) = match hud.0 {
                    SkillCard::RangedAttack => ("Q", "Ranged Attack"),
                    SkillCard::Dash => ("E", "Dash"),
                    SkillCard::Thorns | SkillCard::Lifesteal => unreachable!(),
                };
                if remaining == 0 {
                    format!("[{key_label}] {name}: READY")
                } else {
                    format!("[{key_label}] {name}: {remaining}")
                }
            }
            #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)] // percentage values are small, exact multiples of 5
            SkillCard::Thorns => {
                format!(
                    "Thorns {}%",
                    (THORNS_MAGNITUDE[owned.rarity.index()] * 100.0).round() as i32
                )
            }
            #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)] // percentage values are small, exact multiples of 5
            SkillCard::Lifesteal => {
                format!(
                    "Lifesteal {}%",
                    (LIFESTEAL_MAGNITUDE[owned.rarity.index()] * 100.0).round() as i32
                )
            }
        };
        *visibility = Visibility::Visible;
    }

    for (panel, mut sprite, mut visibility) in &mut panel_query {
        let Some(owned) = level.state.owned_skills.iter().find(|o| o.skill == panel.0) else {
            *visibility = Visibility::Hidden;
            continue;
        };
        sprite.color = rarity_color(owned.rarity).with_alpha(0.3);
        *visibility = Visibility::Visible;
    }

    for (border, mut visibility) in &mut border_query {
        *visibility = if level.state.owned_skills.iter().any(|o| o.skill == border.0) {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
    }
}

/// Holds flashing entities at `FLASH_COLOR` until their timer elapses, then
/// restores the base colour and drops the component. One query covers both
/// kinds of target: text glyphs carry `TextColor`, HP bars carry `Sprite`.
#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
#[allow(clippy::type_complexity)] // Bevy query filters read clearest inline here
pub(crate) fn tick_damage_flash(
    time: Res<Time>,
    mut commands: Commands,
    mut query: Query<(
        Entity,
        &mut DamageFlash,
        Option<&mut TextColor>,
        Option<&mut Sprite>,
    )>,
) {
    for (entity, mut flash, text_color, sprite) in &mut query {
        flash.timer.tick(time.delta());
        let finished = flash.timer.finished();
        let color = if finished {
            flash.base_color
        } else {
            flash.flash_color
        };
        if let Some(mut text_color) = text_color {
            text_color.0 = color;
        }
        if let Some(mut sprite) = sprite {
            sprite.color = color;
        }
        if finished {
            commands.entity(entity).remove::<DamageFlash>();
        }
    }
}

/// Drifts each floating text number upward and fades it out over its
/// lifetime, despawning it once the timer elapses.
#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
pub(crate) fn animate_floating_damage_text(
    time: Res<Time>,
    mut query: Query<(
        &mut FloatingDamageText,
        &mut Transform,
        &mut TextColor,
        &mut Visibility,
    )>,
) {
    for (mut floating, mut transform, mut color, mut visibility) in &mut query {
        // Hidden slots are free pool entries, not currently animating —
        // skip them rather than ticking a timer nobody is watching.
        if *visibility == Visibility::Hidden {
            continue;
        }
        floating.timer.tick(time.delta());
        if floating.timer.finished() {
            *visibility = Visibility::Hidden;
            continue;
        }
        transform.translation.y += RISE_SPEED * time.delta_secs();
        color.0 = floating.base_color.with_alpha(floating.timer.fraction_remaining());
    }
}

/// Claims a hidden slot from the pre-spawned `FLOATING_TEXT_CAP` pool of
/// `FloatingDamageText` entities and shows `text` (already formatted, e.g.
/// `"-{amount}"` or `"+{amount}"`) tinted `color`, just above `origin` +
/// `offset`, instead of spawning a brand-new entity per hit. If every slot is
/// already in use (more simultaneous hits than `FLOATING_TEXT_CAP` in one
/// turn — cannot happen today since the pool is sized for exactly that many),
/// this number is silently skipped rather than growing the pool.
#[allow(clippy::type_complexity)] // Bevy query filters read clearest inline here
pub(crate) fn spawn_floating_text(
    query: &mut Query<(
        &mut Text2d,
        &mut TextColor,
        &mut Transform,
        &mut FloatingDamageText,
        &mut Visibility,
    )>,
    origin: Vec3,
    offset: Vec3,
    text: &str,
    color: Color,
) {
    for (mut text2d, mut text_color, mut transform, mut floating, mut visibility) in
        query.iter_mut()
    {
        if *visibility != Visibility::Hidden {
            continue;
        }
        text2d.0 = text.to_string();
        text_color.0 = color;
        // z = 2.0 keeps the number in front of both the glyphs and HP bars.
        transform.translation = origin + Vec3::new(0.0, HP_BAR_Y_OFFSET, 2.0) + offset;
        floating.timer = Timer::from_seconds(DAMAGE_TEXT_DURATION, TimerMode::Once);
        floating.base_color = color;
        *visibility = Visibility::Visible;
        return;
    }
}

/// Ticks every active `SkillEffectFx` slot, fading it out over its lifetime
/// and hiding it once finished — the shared beam/trail effect for Ranged
/// Attack and Dash, mirroring `animate_floating_damage_text`'s shape.
#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
pub(crate) fn tick_skill_effect_fx(
    time: Res<Time>,
    mut query: Query<(&mut SkillEffectFx, &mut Sprite, &mut Visibility)>,
) {
    for (mut fx, mut sprite, mut visibility) in &mut query {
        if *visibility == Visibility::Hidden {
            continue;
        }
        fx.timer.tick(time.delta());
        if fx.timer.finished() {
            *visibility = Visibility::Hidden;
            continue;
        }
        sprite.color = fx.base_color.with_alpha(fx.timer.fraction_remaining());
    }
}

/// Claims a hidden slot from the pre-spawned `SKILL_FX_CAP` pool and shows an
/// axis-aligned beam/trail sprite spanning `start`..`end` (never diagonal —
/// `Direction` only ever produces axis-aligned segments, so no rotation is
/// needed). A no-op if `start == end` (nothing to show, e.g. Ranged Attack
/// blocked on its very first tile).
pub(crate) fn spawn_skill_effect_fx<F: bevy::ecs::query::QueryFilter>(
    query: &mut Query<(&mut SkillEffectFx, &mut Sprite, &mut Transform, &mut Visibility), F>,
    start: Vec3,
    end: Vec3,
    thickness: f32,
    color: Color,
    duration: f32,
) {
    let delta = end - start;
    let length = delta.x.abs().max(delta.y.abs());
    if length <= f32::EPSILON {
        return;
    }
    let size = if delta.x.abs() >= delta.y.abs() {
        Vec2::new(length, thickness)
    } else {
        Vec2::new(thickness, length)
    };
    let midpoint = start + delta / 2.0;

    for (mut fx, mut sprite, mut transform, mut visibility) in query.iter_mut() {
        if *visibility != Visibility::Hidden {
            continue;
        }
        sprite.color = color;
        sprite.custom_size = Some(size);
        transform.translation = midpoint.with_z(1.5);
        fx.timer = Timer::from_seconds(duration, TimerMode::Once);
        fx.base_color = color;
        *visibility = Visibility::Visible;
        return;
    }
}
