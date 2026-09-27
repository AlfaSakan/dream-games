use bevy::prelude::*;

use crate::components::{
    ActiveSkillHud, DAMAGE_TEXT_COLOR, DAMAGE_TEXT_DURATION, DamageFlash, DepthHud, EnemyGlyph,
    EnemyHpBarBg, EnemyHpBarFg, EnemyId, FLASH_COLOR, FloatingDamageText, HP_BAR_Y_OFFSET, Level,
    PlayerGlyph, PlayerHpBarBg, PlayerHpBarFg, RISE_SPEED, RestartScreenGlyph, RewardCardGlyph,
    TileGlyph,
};
use crate::game::Status;
use crate::render::{
    hp_bar_translation, rarity_color, tile_glyph_and_color, tile_translation, update_hp_bar_fg,
};
use crate::rewards::SkillCard;

/// The tile layout never changes within a level — only `layout_generation`
/// ticking (a brand-new dungeon, on startup/restart) should trigger
/// re-stringifying all `GRID_WIDTH * GRID_HEIGHT` tile glyphs, not every
/// turn's `level.is_changed()` (which also fires on player/enemy moves).
#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
pub(crate) fn sync_tile_glyphs(
    level: Res<Level>,
    mut last_synced_generation: Local<Option<u32>>,
    mut query: Query<(&TileGlyph, &mut Text2d, &mut TextColor)>,
) {
    if *last_synced_generation == Some(level.layout_generation) {
        return;
    }
    *last_synced_generation = Some(level.layout_generation);
    for (tile_glyph, mut text, mut color) in &mut query {
        let (glyph, tile_color) = tile_glyph_and_color(level.state.tiles[tile_glyph.index]);
        text.0 = glyph.to_string();
        color.0 = tile_color;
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

#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
pub(crate) fn sync_enemy_glyph(
    level: Res<Level>,
    mut query: Query<(&EnemyId, &mut Transform, &mut Visibility), With<EnemyGlyph>>,
) {
    if !level.is_changed() {
        return;
    }
    for (id, mut transform, mut visibility) in &mut query {
        match level.state.enemies.get(id.0) {
            Some(enemy) if enemy.hp > 0 => {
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

/// Shows/updates the 3 reward-card choice lines while `Status::ChoosingReward`
/// (name + rarity-scaled magnitude, tinted by rarity), hides them otherwise.
#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
pub(crate) fn sync_reward_screen(
    level: Res<Level>,
    mut query: Query<(
        &RewardCardGlyph,
        &mut Text2d,
        &mut TextColor,
        &mut Visibility,
    )>,
) {
    if !level.is_changed() {
        return;
    }
    for (id, mut text, mut color, mut visibility) in &mut query {
        let Status::ChoosingReward = level.state.status else {
            *visibility = Visibility::Hidden;
            continue;
        };
        let Some(offer) = level
            .state
            .reward_offer
            .and_then(|offer| offer.get(id.0).copied())
        else {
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

/// Shows "[key] Name: READY" once a skill is owned, or "[key] Name: N" with
/// the turns remaining while it's on cooldown; hidden until owned.
#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
pub(crate) fn sync_active_skill_hud(
    level: Res<Level>,
    mut query: Query<(&ActiveSkillHud, &mut Text2d, &mut Visibility)>,
) {
    if !level.is_changed() {
        return;
    }
    for (hud, mut text, mut visibility) in &mut query {
        if !level.state.owned_skills.iter().any(|o| o.skill == hud.0) {
            *visibility = Visibility::Hidden;
            continue;
        }
        let remaining = level
            .state
            .active_skill_cooldowns
            .iter()
            .find(|(s, _)| *s == hud.0)
            .map_or(0, |(_, r)| *r);
        let (key_label, name) = match hud.0 {
            SkillCard::RangedAttack => ("Q", "Ranged Attack"),
            SkillCard::Dash => ("E", "Dash"),
            SkillCard::Thorns | SkillCard::Lifesteal => ("?", ""),
        };
        text.0 = if remaining == 0 {
            format!("[{key_label}] {name}: READY")
        } else {
            format!("[{key_label}] {name}: {remaining}")
        };
        *visibility = Visibility::Visible;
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
            FLASH_COLOR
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

/// Drifts each floating damage number upward and fades it out over its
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
        color.0 = DAMAGE_TEXT_COLOR.with_alpha(floating.timer.fraction_remaining());
    }
}

/// Claims a hidden slot from the pre-spawned `FLOATING_TEXT_CAP` pool of
/// `FloatingDamageText` entities and shows a "-{amount}" number just above
/// `origin`, instead of spawning a brand-new entity per hit. If every slot is
/// already in use (more simultaneous hits than `FLOATING_TEXT_CAP` in one
/// turn — cannot happen today since the pool is sized for exactly that many),
/// this hit's number is silently skipped rather than growing the pool.
#[allow(clippy::type_complexity)] // Bevy query filters read clearest inline here
pub(crate) fn spawn_floating_damage_text(
    query: &mut Query<(
        &mut Text2d,
        &mut TextColor,
        &mut Transform,
        &mut FloatingDamageText,
        &mut Visibility,
    )>,
    origin: Vec3,
    amount: i32,
) {
    for (mut text, mut color, mut transform, mut floating, mut visibility) in query.iter_mut() {
        if *visibility != Visibility::Hidden {
            continue;
        }
        text.0 = format!("-{amount}");
        color.0 = DAMAGE_TEXT_COLOR;
        // z = 2.0 keeps the number in front of both the glyphs and HP bars.
        transform.translation = origin + Vec3::new(0.0, HP_BAR_Y_OFFSET, 2.0);
        floating.timer = Timer::from_seconds(DAMAGE_TEXT_DURATION, TimerMode::Once);
        *visibility = Visibility::Visible;
        return;
    }
}
