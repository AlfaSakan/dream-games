use bevy::prelude::*;

use crate::combat::{Direction, PlayerAction, step};
use crate::components::{
    ArmedSkill, AudioAssets, DAMAGE_TEXT_COLOR, DASH_TRAIL_COLOR, DASH_TRAIL_DURATION,
    DASH_TRAIL_THICKNESS, DamageFlash, ENEMY_HP_FG_COLOR, EnemyGlyph, EnemyHpBarFg, EnemyId,
    FLASH_COLOR, FLASH_DURATION, FloatingDamageText, GLYPH_BASE_TINT, GLYPH_FLASH_TINT,
    HEAL_TEXT_COLOR, Level, PLAYER_HP_FG_COLOR, PlayerGlyph, PlayerHpBarFg, RANGED_BEAM_COLOR,
    RANGED_BEAM_DURATION, RANGED_BEAM_THICKNESS, SkillEffectFx, THORNS_TEXT_COLOR, TILE_SIZE,
};
use crate::dungeon::{generate_level, generate_next_level};
use crate::game::{GameState, Position, Status};
use crate::render::tile_translation;
use crate::rewards::SkillCard;
use crate::sync::{spawn_floating_text, spawn_skill_effect_fx};

fn flash(commands: &mut Commands, entity: Entity, base_color: Color, flash_color: Color) {
    commands.entity(entity).insert(DamageFlash {
        timer: Timer::from_seconds(FLASH_DURATION, TimerMode::Once),
        base_color,
        flash_color,
    });
}

/// Spawns a one-shot sound-effect entity that despawns itself once playback
/// finishes — the SFX counterpart to `spawn_bgm`'s looping music entity.
fn play_sfx(commands: &mut Commands, clip: &Handle<AudioSource>) {
    commands.spawn((AudioPlayer(clip.clone()), PlaybackSettings::DESPAWN));
}

/// Lifesteal/Thorns feedback: a distinct green "+N" heal number (plus a
/// green HP-bar pulse) and/or an orange reflected-damage number, offset from
/// the generic hit-feedback so both read clearly even if they land the same
/// turn as a normal attack.
#[allow(clippy::type_complexity)] // Bevy query filters read clearest inline here
fn spawn_passive_skill_fx(
    commands: &mut Commands,
    player_hp_fg: &Query<Entity, With<PlayerHpBarFg>>,
    floating_text: &mut Query<(
        &mut Text2d,
        &mut TextColor,
        &mut Transform,
        &mut FloatingDamageText,
        &mut Visibility,
    )>,
    next: &GameState,
) {
    if next.player_healed > 0 {
        if let Ok(entity) = player_hp_fg.single() {
            flash(commands, entity, PLAYER_HP_FG_COLOR, HEAL_TEXT_COLOR);
        }
        spawn_floating_text(
            floating_text,
            tile_translation(next.player.x, next.player.y, next),
            Vec3::new(TILE_SIZE * 0.4, 0.0, 0.0),
            &format!("+{}", next.player_healed),
            HEAL_TEXT_COLOR,
        );
    }

    for (idx, amount) in &next.thorns_triggered {
        if *amount <= 0 {
            continue;
        }
        let Some(enemy) = next.enemies.get(*idx) else {
            continue;
        };
        spawn_floating_text(
            floating_text,
            tile_translation(enemy.position.x, enemy.position.y, next),
            Vec3::new(TILE_SIZE * 0.4, 0.0, 0.0),
            &format!("-{amount}"),
            THORNS_TEXT_COLOR,
        );
    }
}

/// Ranged Attack/Dash feedback: an axis-aligned beam/trail effect between the
/// pre-turn player position and wherever the skill traveled to, driven off
/// `GameState::ranged_attack_target`/`dash_trail` (see `combat.rs`).
#[allow(clippy::type_complexity)] // Bevy query filters read clearest inline here
fn spawn_active_skill_fx(
    skill_fx: &mut Query<
        (&mut SkillEffectFx, &mut Sprite, &mut Transform, &mut Visibility),
        Without<FloatingDamageText>,
    >,
    pre_turn_player: Position,
    next: &GameState,
) {
    if let Some(target) = next.ranged_attack_target {
        spawn_skill_effect_fx(
            skill_fx,
            tile_translation(pre_turn_player.x, pre_turn_player.y, next),
            tile_translation(target.x, target.y, next),
            RANGED_BEAM_THICKNESS,
            RANGED_BEAM_COLOR,
            RANGED_BEAM_DURATION,
        );
    }

    if let Some((from, to)) = next.dash_trail {
        spawn_skill_effect_fx(
            skill_fx,
            tile_translation(from.x, from.y, next),
            tile_translation(to.x, to.y, next),
            DASH_TRAIL_THICKNESS,
            DASH_TRAIL_COLOR,
            DASH_TRAIL_DURATION,
        );
    }
}

#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
#[allow(clippy::type_complexity)] // Bevy query filters read clearest inline here
#[allow(clippy::too_many_arguments)] // each param is a distinct Bevy query/resource Bevy injects
pub(crate) fn handle_input(
    keyboard: Res<ButtonInput<KeyCode>>,
    mut level: ResMut<Level>,
    mut armed: ResMut<ArmedSkill>,
    audio: Res<AudioAssets>,
    mut commands: Commands,
    player_glyph: Query<Entity, With<PlayerGlyph>>,
    enemy_glyph: Query<(&EnemyId, Entity), With<EnemyGlyph>>,
    player_hp_fg: Query<Entity, With<PlayerHpBarFg>>,
    enemy_hp_fg: Query<(&EnemyId, Entity), With<EnemyHpBarFg>>,
    mut floating_text: Query<(
        &mut Text2d,
        &mut TextColor,
        &mut Transform,
        &mut FloatingDamageText,
        &mut Visibility,
    )>,
    mut skill_fx: Query<
        (&mut SkillEffectFx, &mut Sprite, &mut Transform, &mut Visibility),
        Without<FloatingDamageText>,
    >,
) {
    if level.state.status != Status::Playing {
        armed.0 = None;
        return;
    }

    // Q arms Ranged Attack, E arms Dash. A skill only arms if it's owned and
    // its cooldown is ready — pressing an arm key otherwise is a no-op. Arm
    // keys are checked (and consumed) before arrow keys so the same frame's
    // key press can't also be read as a move.
    for (key, skill) in [
        (KeyCode::KeyQ, SkillCard::RangedAttack),
        (KeyCode::KeyE, SkillCard::Dash),
    ] {
        if keyboard.just_pressed(key) {
            let owned = level.state.owned_skills.iter().any(|o| o.skill == skill);
            let ready = level
                .state
                .active_skill_cooldowns
                .iter()
                .find(|(s, _)| *s == skill)
                .is_some_and(|(_, remaining)| *remaining == 0);
            if owned && ready {
                armed.0 = Some(skill);
                play_sfx(&mut commands, &audio.sfx_ui_select);
            }
            return;
        }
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
        let action = match armed.0.take() {
            Some(skill) => PlayerAction::UseSkill(skill, direction),
            None => PlayerAction::Move(direction),
        };
        let next = step(&level.state, action, &mut rand::thread_rng());

        // Hit feedback is driven off `next`, so damage numbers appear at the
        // post-turn positions — including on a killing blow, where the
        // enemy's glyph is about to be hidden.
        if next.player_damage_taken > 0 {
            if let Ok(entity) = player_glyph.single() {
                flash(&mut commands, entity, GLYPH_BASE_TINT, GLYPH_FLASH_TINT);
            }
            if let Ok(entity) = player_hp_fg.single() {
                flash(&mut commands, entity, PLAYER_HP_FG_COLOR, FLASH_COLOR);
            }
            spawn_floating_text(
                &mut floating_text,
                tile_translation(next.player.x, next.player.y, &next),
                Vec3::ZERO,
                &format!("-{}", next.player_damage_taken),
                DAMAGE_TEXT_COLOR,
            );
            play_sfx(&mut commands, &audio.sfx_player_damage);
        }

        let mut any_enemy_hit = false;
        let mut any_enemy_died = false;
        for (idx, enemy) in next.enemies.iter().enumerate() {
            if enemy.damage_taken <= 0 {
                continue;
            }
            any_enemy_hit = true;
            if level.state.enemies.get(idx).is_some_and(|e| e.hp > 0) && enemy.hp <= 0 {
                any_enemy_died = true;
            }
            if let Some((_, entity)) = enemy_glyph.iter().find(|(id, _)| id.0 == idx) {
                flash(&mut commands, entity, GLYPH_BASE_TINT, GLYPH_FLASH_TINT);
            }
            if let Some((_, entity)) = enemy_hp_fg.iter().find(|(id, _)| id.0 == idx) {
                flash(&mut commands, entity, ENEMY_HP_FG_COLOR, FLASH_COLOR);
            }
            spawn_floating_text(
                &mut floating_text,
                tile_translation(enemy.position.x, enemy.position.y, &next),
                Vec3::ZERO,
                &format!("-{}", enemy.damage_taken),
                DAMAGE_TEXT_COLOR,
            );
        }
        if any_enemy_died {
            play_sfx(&mut commands, &audio.sfx_enemy_death);
        } else if any_enemy_hit {
            play_sfx(&mut commands, &audio.sfx_attack_hit);
        }

        if level.state.status == Status::Playing && next.status == Status::Died {
            play_sfx(&mut commands, &audio.sfx_player_death);
        }

        spawn_passive_skill_fx(&mut commands, &player_hp_fg, &mut floating_text, &next);
        spawn_active_skill_fx(&mut skill_fx, level.state.player, &next);

        level.state = next;
    }
}

/// Picks reward slot 1/2/3 (number keys) while `Status::ChoosingReward`.
/// A no-op while any other status is active — `step` itself also guards this,
/// but checking here too avoids needlessly re-cloning `GameState` every frame.
#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
pub(crate) fn handle_reward_input(
    keyboard: Res<ButtonInput<KeyCode>>,
    mut level: ResMut<Level>,
    audio: Res<AudioAssets>,
    mut commands: Commands,
) {
    if level.state.status != Status::ChoosingReward {
        return;
    }

    let slot = if keyboard.just_pressed(KeyCode::Digit1) {
        Some(0)
    } else if keyboard.just_pressed(KeyCode::Digit2) {
        Some(1)
    } else if keyboard.just_pressed(KeyCode::Digit3) {
        Some(2)
    } else {
        None
    };

    if let Some(slot) = slot {
        level.state = step(
            &level.state,
            PlayerAction::PickReward(slot),
            &mut rand::thread_rng(),
        );
        play_sfx(&mut commands, &audio.sfx_item_pickup);
    }
}

#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
pub(crate) fn handle_restart_input(
    keyboard: Res<ButtonInput<KeyCode>>,
    mut level: ResMut<Level>,
    audio: Res<AudioAssets>,
    mut commands: Commands,
) {
    // Playing takes moves, not Enter; ChoosingReward takes number keys (see
    // `handle_reward_input`) and only becomes Descended once a card is
    // picked — the descend prompt isn't available before that.
    if level.state.status == Status::Playing || level.state.status == Status::ChoosingReward {
        return;
    }
    if !keyboard.just_pressed(KeyCode::Enter) {
        return;
    }
    level.layout_generation += 1;
    level.state = match level.state.status {
        Status::Died => {
            play_sfx(&mut commands, &audio.sfx_ui_select);
            generate_level(rand::random())
        }
        Status::Descended => {
            play_sfx(&mut commands, &audio.sfx_level_up);
            generate_next_level(
                rand::random(),
                level.state.depth + 1,
                level.state.player_hp,
                level.state.player_max_hp,
                level.state.player_min_damage,
                level.state.player_max_damage,
                level.state.player_hit_chance,
                level.state.owned_skills.clone(),
            )
        }
        Status::Playing | Status::ChoosingReward => unreachable!("guarded above"),
    };
}
