mod game;

use bevy::prelude::*;
use game::{
    Direction, ENEMY_CAP, GameState, PlayerAction, RarityTier, SkillCard, Status, Tile,
    generate_level, generate_next_level, step,
};

const TILE_SIZE: f32 = 24.0;
const HP_BAR_WIDTH: f32 = TILE_SIZE * 0.9;
const HP_BAR_HEIGHT: f32 = 4.0;
const HP_BAR_Y_OFFSET: f32 = TILE_SIZE * 0.65;

const PLAYER_GLYPH_COLOR: Color = Color::srgb(1.0, 0.9, 0.2);
const ENEMY_GLYPH_COLOR: Color = Color::srgb(0.9, 0.2, 0.2);
const PLAYER_HP_FG_COLOR: Color = Color::srgb(0.2, 0.9, 0.3);
const ENEMY_HP_FG_COLOR: Color = Color::srgb(0.9, 0.2, 0.2);

/// Colour a glyph / HP bar is tinted with for the brief moment after its
/// owner takes damage, before it returns to its base colour.
const FLASH_COLOR: Color = Color::WHITE;
const FLASH_DURATION: f32 = 0.15;

const DAMAGE_TEXT_COLOR: Color = Color::srgb(1.0, 0.25, 0.25);
const DAMAGE_TEXT_DURATION: f32 = 0.75;
const DAMAGE_TEXT_FONT_SIZE: f32 = TILE_SIZE * 0.75;
/// How far, in world units per second, a floating damage number drifts up.
const RISE_SPEED: f32 = 24.0;
/// Fixed pool size for floating damage numbers: every enemy plus the player
/// can land/take a hit in the same turn, so this is the most that can be
/// shown at once.
const FLOATING_TEXT_CAP: usize = ENEMY_CAP + 1;

/// `layout_generation` only changes when a brand-new dungeon layout is
/// generated (startup / restart), not on every turn's `step()` call — it
/// lets `sync_tile_glyphs` skip re-stringifying the whole tile grid on turns
/// where the layout hasn't changed.
#[derive(Resource)]
struct Level {
    state: GameState,
    layout_generation: u32,
}

#[derive(Component)]
struct PlayerGlyph;

#[derive(Component)]
struct EnemyGlyph;

/// Tags a per-slot enemy glyph / HP bar entity with its index into
/// `GameState.enemies`. A fixed pool of `ENEMY_CAP` slots is pre-spawned once
/// (mirroring `TileGlyph`'s fixed-pool pattern) and hidden/repositioned per
/// frame rather than spawned/despawned per level.
#[derive(Component)]
struct EnemyId(usize);

#[derive(Component)]
struct PlayerHpBarBg;

#[derive(Component)]
struct PlayerHpBarFg;

#[derive(Component)]
struct EnemyHpBarBg;

#[derive(Component)]
struct EnemyHpBarFg;

#[derive(Component)]
struct RestartScreenGlyph;

/// One of the 3 reward-card choice lines shown while
/// `Status::ChoosingReward`, tagged with its slot index (0/1/2) into
/// `GameState::reward_offer`.
#[derive(Component)]
struct RewardCardGlyph(usize);

const REWARD_CARD_LINE_HEIGHT: f32 = TILE_SIZE * 1.4;
/// Vertical gap below the `RestartScreenGlyph` heading before the first
/// reward-card line, so the two don't render on top of each other — both are
/// otherwise centered at the same (0, 0) origin.
const REWARD_CARD_HEADER_OFFSET: f32 = TILE_SIZE * 1.5;

#[derive(Component)]
struct DepthHud;

/// UI-only: which owned active skill (if any) is armed, awaiting a
/// direction key. Not part of `GameState`/pure game logic — arming has no
/// turn-consuming effect, so it has no representation in `PlayerAction`; see
/// `PlayerAction::UseSkill`'s doc comment.
#[derive(Resource, Default)]
struct ArmedSkill(Option<SkillCard>);

/// One of the fixed active-skill status lines shown once that skill is
/// owned, tagged with which skill it reports on.
#[derive(Component)]
struct ActiveSkillHud(SkillCard);

/// Tints whatever it is attached to (a glyph's `TextColor` or an HP bar's
/// `Sprite`) with `FLASH_COLOR` for the length of `timer`, then restores
/// `base_color` and removes itself. Re-inserting it on an entity that is
/// already flashing simply restarts the timer.
#[derive(Component)]
struct DamageFlash {
    timer: Timer,
    base_color: Color,
}

/// A "-N" number that drifts upward and fades out. It is an independent
/// entity rather than a child of the damaged character, so it survives —
/// and keeps animating — even when a killing blow hides the enemy's glyph.
#[derive(Component)]
struct FloatingDamageText {
    timer: Timer,
}

/// Tags a tile-background glyph with the index into `GameState.tiles` it
/// renders. `generate_level` always produces a `GRID_WIDTH`x`GRID_HEIGHT`
/// grid regardless of seed, so the same fixed set of tile entities can be
/// re-synced to a freshly generated `GameState` on restart rather than
/// despawned and respawned.
#[derive(Component)]
struct TileGlyph {
    index: usize,
}

fn main() {
    App::new()
        .insert_resource(ClearColor(Color::srgb(0.1, 0.1, 0.15)))
        .insert_resource(Level {
            state: generate_level(rand::random()),
            layout_generation: 0,
        })
        .insert_resource(ArmedSkill::default())
        // `desktop_app()` sets `focused_mode: Reactive`, which stalls the
        // Update schedule (and every Timer-driven animation in it) between
        // input events even while the window is focused and being played —
        // so we only drop to a reactive, power-saving mode when unfocused.
        .insert_resource(bevy::winit::WinitSettings {
            focused_mode: bevy::winit::UpdateMode::Continuous,
            unfocused_mode: bevy::winit::UpdateMode::reactive_low_power(
                std::time::Duration::from_millis(100),
            ),
        })
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Crypt Crawler".into(),
                // bevy_framepace is the single frame-pacing authority below;
                // leaving VSync on here would fight it and cause stutter.
                present_mode: bevy::window::PresentMode::AutoNoVsync,
                ..default()
            }),
            ..default()
        }))
        .add_plugins(bevy_framepace::FramepacePlugin)
        .insert_resource(bevy_framepace::FramepaceSettings {
            limiter: bevy_framepace::Limiter::from_framerate(60.0),
        })
        .add_systems(
            Startup,
            (
                spawn_camera,
                spawn_level,
                spawn_restart_screen,
                spawn_reward_screen,
                spawn_hud,
                spawn_active_skill_hud,
                spawn_floating_text_pool,
            ),
        )
        .add_systems(
            Update,
            (
                handle_input,
                handle_reward_input,
                handle_restart_input,
                sync_tile_glyphs,
                sync_player_glyph,
                sync_enemy_glyph,
                sync_player_hp_bar,
                sync_enemy_hp_bar,
                sync_restart_screen,
                sync_reward_screen,
                sync_depth_hud,
                sync_active_skill_hud,
            )
                .chain(),
        )
        // Deliberately outside the chain above: those systems only do work on
        // a state change, whereas these two must advance their timers on
        // every frame.
        .add_systems(Update, (tick_damage_flash, animate_floating_damage_text))
        .run();
}

fn spawn_camera(mut commands: Commands) {
    commands.spawn(Camera2d);
}

#[allow(clippy::cast_precision_loss)] // grid coords are tile counts, far below f32's 24-bit mantissa
fn tile_translation(x: i32, y: i32, state: &GameState) -> Vec3 {
    let origin_x = -(state.width as f32) * TILE_SIZE / 2.0;
    let origin_y = -(state.height as f32) * TILE_SIZE / 2.0;
    Vec3::new(
        origin_x + x as f32 * TILE_SIZE + TILE_SIZE / 2.0,
        origin_y + y as f32 * TILE_SIZE + TILE_SIZE / 2.0,
        0.0,
    )
}

/// Tints a reward card's line by its rolled rarity, so a Legendary pick
/// visibly stands out from a Common one at a glance.
fn rarity_color(rarity: RarityTier) -> Color {
    match rarity {
        RarityTier::Common => Color::srgb(0.75, 0.75, 0.75),
        RarityTier::Rare => Color::srgb(0.35, 0.55, 1.0),
        RarityTier::SuperRare => Color::srgb(0.7, 0.35, 0.95),
        RarityTier::Legendary => Color::srgb(1.0, 0.65, 0.15),
    }
}

fn tile_glyph_and_color(tile: Tile) -> (&'static str, Color) {
    match tile {
        Tile::Wall => ("#", Color::srgb(0.5, 0.5, 0.55)),
        Tile::Floor => (".", Color::srgb(0.3, 0.3, 0.35)),
        Tile::Staircase => (">", Color::srgb(0.9, 0.8, 0.2)),
    }
}

#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
fn spawn_level(mut commands: Commands, level: Res<Level>) {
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
        let (translation, visibility) = match state.enemies.get(i) {
            Some(enemy) => (
                tile_translation(enemy.position.x, enemy.position.y, state),
                Visibility::Visible,
            ),
            None => (Vec3::ZERO, Visibility::Hidden),
        };

        commands.spawn((
            Text2d::new("e"),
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

fn hp_bar_translation(x: i32, y: i32, state: &GameState) -> Vec3 {
    tile_translation(x, y, state) + Vec3::new(0.0, HP_BAR_Y_OFFSET, 1.0)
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
fn spawn_hud(mut commands: Commands) {
    commands.spawn((
        Text2d::new(format!("Depth: {}", game::STARTING_DEPTH)),
        TextFont {
            font_size: TILE_SIZE * 0.8,
            ..default()
        },
        TextColor(Color::WHITE),
        Transform::from_translation(Vec3::new(
            -(game::GRID_WIDTH as f32) * TILE_SIZE / 2.0,
            (game::GRID_HEIGHT as f32) * TILE_SIZE / 2.0 + TILE_SIZE,
            10.0,
        )),
        DepthHud,
    ));
}

#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
fn sync_depth_hud(level: Res<Level>, mut query: Query<&mut Text2d, With<DepthHud>>) {
    if !level.is_changed() {
        return;
    }
    let Ok(mut text) = query.single_mut() else {
        return;
    };
    text.0 = format!("Depth: {}", level.state.depth);
}

/// Pre-spawns one status line per possible active skill, below `DepthHud`,
/// hidden until that skill is owned — mirroring `RewardCardGlyph`'s
/// fixed-pool-of-hidden-lines pattern.
#[allow(clippy::cast_precision_loss)] // grid coords / small loop index, far below f32's 24-bit mantissa
fn spawn_active_skill_hud(mut commands: Commands) {
    for (i, skill) in [SkillCard::RangedAttack, SkillCard::Dash].into_iter().enumerate() {
        commands.spawn((
            Text2d::new(""),
            TextFont {
                font_size: TILE_SIZE * 0.6,
                ..default()
            },
            TextColor(Color::WHITE),
            Transform::from_translation(Vec3::new(
                -(game::GRID_WIDTH as f32) * TILE_SIZE / 2.0,
                (game::GRID_HEIGHT as f32) * TILE_SIZE / 2.0 - TILE_SIZE * i as f32,
                10.0,
            )),
            Visibility::Hidden,
            ActiveSkillHud(skill),
        ));
    }
}

/// Shows "[key] Name: READY" once a skill is owned, or "[key] Name: N" with
/// the turns remaining while it's on cooldown; hidden until owned.
#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
fn sync_active_skill_hud(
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

fn spawn_restart_screen(mut commands: Commands) {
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

/// Pre-spawns the fixed 3-slot pool of reward-card choice lines, hidden until
/// `Status::ChoosingReward`, mirroring `spawn_restart_screen`'s pattern.
fn spawn_reward_screen(mut commands: Commands) {
    for i in 0..3usize {
        #[allow(clippy::cast_precision_loss)] // i is at most 2
        let y = -REWARD_CARD_HEADER_OFFSET - REWARD_CARD_LINE_HEIGHT * i as f32;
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
fn spawn_floating_text_pool(mut commands: Commands) {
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
            },
        ));
    }
}

/// Claims a hidden slot from the pre-spawned `FLOATING_TEXT_CAP` pool of
/// `FloatingDamageText` entities and shows a "-{amount}" number just above
/// `origin`, instead of spawning a brand-new entity per hit. If every slot is
/// already in use (more simultaneous hits than `FLOATING_TEXT_CAP` in one
/// turn — cannot happen today since the pool is sized for exactly that many),
/// this hit's number is silently skipped rather than growing the pool.
#[allow(clippy::type_complexity)] // Bevy query filters read clearest inline here
fn spawn_floating_damage_text(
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

fn flash(commands: &mut Commands, entity: Entity, base_color: Color) {
    commands.entity(entity).insert(DamageFlash {
        timer: Timer::from_seconds(FLASH_DURATION, TimerMode::Once),
        base_color,
    });
}

#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
#[allow(clippy::type_complexity)] // Bevy query filters read clearest inline here
#[allow(clippy::too_many_arguments)] // each param is a distinct Bevy query/resource Bevy injects
fn handle_input(
    keyboard: Res<ButtonInput<KeyCode>>,
    mut level: ResMut<Level>,
    mut armed: ResMut<ArmedSkill>,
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
) {
    if level.state.status != Status::Playing {
        armed.0 = None;
        return;
    }

    // Q arms Ranged Attack, E arms Dash. A skill only arms if it's owned and
    // its cooldown is ready — pressing an arm key otherwise is a no-op. Arm
    // keys are checked (and consumed) before arrow keys so the same frame's
    // key press can't also be read as a move.
    for (key, skill) in [(KeyCode::KeyQ, SkillCard::RangedAttack), (KeyCode::KeyE, SkillCard::Dash)] {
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
                flash(&mut commands, entity, PLAYER_GLYPH_COLOR);
            }
            if let Ok(entity) = player_hp_fg.single() {
                flash(&mut commands, entity, PLAYER_HP_FG_COLOR);
            }
            spawn_floating_damage_text(
                &mut floating_text,
                tile_translation(next.player.x, next.player.y, &next),
                next.player_damage_taken,
            );
        }

        for (idx, enemy) in next.enemies.iter().enumerate() {
            if enemy.damage_taken <= 0 {
                continue;
            }
            if let Some((_, entity)) = enemy_glyph.iter().find(|(id, _)| id.0 == idx) {
                flash(&mut commands, entity, ENEMY_GLYPH_COLOR);
            }
            if let Some((_, entity)) = enemy_hp_fg.iter().find(|(id, _)| id.0 == idx) {
                flash(&mut commands, entity, ENEMY_HP_FG_COLOR);
            }
            spawn_floating_damage_text(
                &mut floating_text,
                tile_translation(enemy.position.x, enemy.position.y, &next),
                enemy.damage_taken,
            );
        }

        level.state = next;
    }
}

/// Picks reward slot 1/2/3 (number keys) while `Status::ChoosingReward`.
/// A no-op while any other status is active — `step` itself also guards this,
/// but checking here too avoids needlessly re-cloning `GameState` every frame.
#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
fn handle_reward_input(keyboard: Res<ButtonInput<KeyCode>>, mut level: ResMut<Level>) {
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
    }
}

/// Holds flashing entities at `FLASH_COLOR` until their timer elapses, then
/// restores the base colour and drops the component. One query covers both
/// kinds of target: text glyphs carry `TextColor`, HP bars carry `Sprite`.
#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
#[allow(clippy::type_complexity)] // Bevy query filters read clearest inline here
fn tick_damage_flash(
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
fn animate_floating_damage_text(
    time: Res<Time>,
    mut query: Query<(&mut FloatingDamageText, &mut Transform, &mut TextColor, &mut Visibility)>,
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

/// The tile layout never changes within a level — only `layout_generation`
/// ticking (a brand-new dungeon, on startup/restart) should trigger
/// re-stringifying all `GRID_WIDTH * GRID_HEIGHT` tile glyphs, not every
/// turn's `level.is_changed()` (which also fires on player/enemy moves).
#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
fn sync_tile_glyphs(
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
fn sync_player_glyph(level: Res<Level>, mut query: Query<&mut Transform, With<PlayerGlyph>>) {
    if !level.is_changed() {
        return;
    }
    let Ok(mut transform) = query.single_mut() else {
        return;
    };
    transform.translation = tile_translation(level.state.player.x, level.state.player.y, &level.state);
}

#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
fn sync_enemy_glyph(
    level: Res<Level>,
    mut query: Query<(&EnemyId, &mut Transform, &mut Visibility), With<EnemyGlyph>>,
) {
    if !level.is_changed() {
        return;
    }
    for (id, mut transform, mut visibility) in &mut query {
        match level.state.enemies.get(id.0) {
            Some(enemy) if enemy.hp > 0 => {
                transform.translation = tile_translation(enemy.position.x, enemy.position.y, &level.state);
                *visibility = Visibility::Visible;
            }
            _ => *visibility = Visibility::Hidden,
        }
    }
}

/// Shrinks the foreground bar's width to `hp / max_hp`, keeping its left
/// edge aligned with the (fixed-width) background bar behind it.
fn update_hp_bar_fg(sprite: &mut Sprite, transform: &mut Transform, base: Vec3, hp: i32, max_hp: i32) {
    #[allow(clippy::cast_precision_loss)] // hp values are small integers, far below f32's mantissa
    let fraction = (hp.max(0) as f32 / max_hp as f32).clamp(0.0, 1.0);
    let scaled_width = HP_BAR_WIDTH * fraction;
    sprite.custom_size = Some(Vec2::new(scaled_width, HP_BAR_HEIGHT));
    transform.translation = base - Vec3::new((HP_BAR_WIDTH - scaled_width) / 2.0, 0.0, 0.0);
}

#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
#[allow(clippy::type_complexity)] // Bevy query filters read clearest inline here
fn sync_player_hp_bar(
    level: Res<Level>,
    mut bg_query: Query<&mut Transform, (With<PlayerHpBarBg>, Without<PlayerHpBarFg>)>,
    mut fg_query: Query<(&mut Sprite, &mut Transform), (With<PlayerHpBarFg>, Without<PlayerHpBarBg>)>,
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
fn sync_enemy_hp_bar(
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
        transform.translation = hp_bar_translation(enemy.position.x, enemy.position.y, &level.state);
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
fn handle_restart_input(keyboard: Res<ButtonInput<KeyCode>>, mut level: ResMut<Level>) {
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
        Status::Died => generate_level(rand::random()),
        Status::Descended => generate_next_level(
            rand::random(),
            level.state.depth + 1,
            level.state.player_hp,
            level.state.player_max_hp,
            level.state.player_min_damage,
            level.state.player_max_damage,
            level.state.player_hit_chance,
            level.state.owned_skills.clone(),
        ),
        Status::Playing | Status::ChoosingReward => unreachable!("guarded above"),
    };
}

#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
fn sync_restart_screen(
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
fn sync_reward_screen(
    level: Res<Level>,
    mut query: Query<(&RewardCardGlyph, &mut Text2d, &mut TextColor, &mut Visibility)>,
) {
    if !level.is_changed() {
        return;
    }
    for (id, mut text, mut color, mut visibility) in &mut query {
        let Status::ChoosingReward = level.state.status else {
            *visibility = Visibility::Hidden;
            continue;
        };
        let Some(offer) = level.state.reward_offer.and_then(|offer| offer.get(id.0).copied())
        else {
            *visibility = Visibility::Hidden;
            continue;
        };
        text.0 = format!("{}. {} [{}]", id.0 + 1, offer.magnitude_label(), offer.rarity.name());
        color.0 = rarity_color(offer.rarity);
        *visibility = Visibility::Visible;
    }
}
