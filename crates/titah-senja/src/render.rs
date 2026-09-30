use bevy::color::Mix;
use bevy::prelude::*;
use bevy::sprite::Anchor;
use bevy::text::TextBounds;

use crate::components::{
    EnemyHpBar, EnemyHpBarFill, EnemyId, EnemyRenderPos, EnemySprite, GateTile, GridTile, Level,
    MeleeImpact, NyawaRakyatBar, NyawaRakyatBarFill, PlayingUi, Projectile, ProjectileSprite,
    ResourceHud, TowerRangeIndicator, TowerSprite, WiraSprite,
};
use crate::game::{
    EARLY_WAVE_BONUS_EMAS, EnemyKind, EnemyUnit, GameState, GridPosition, MAX_TOWER_TIER,
    PROJECTILE_TRAVEL_TICKS_PER_CELL, PlacedTower, TICK_DURATION_SECS, TowerKind, WavePhase,
};

/// Uniform scale-down factor applied to every visual size constant in this
/// crate (world and UI), so the game renders smaller without touching any
/// gameplay-balance values (speed, range-in-tiles, damage, HP, timers).
pub(crate) const SCALE: f32 = 0.85;

pub const TILE_SIZE: f32 = 48.0 * SCALE;

/// Fallback window half-extent (world units == screen pixels — every camera
/// in this crate is a bare `Camera2d` with no custom projection) used when
/// the primary window can't be queried yet, matching `main.rs`'s unset
/// `resolution` default (Bevy's own ~1280x720 default window size).
const DEFAULT_WINDOW_HALF_EXTENT: Vec2 = Vec2::new(1280.0 / 2.0, 720.0 / 2.0);

/// Margin, in world units, kept between the HUD text and the window edge.
const HUD_MARGIN: f32 = 24.0 * SCALE;

/// Half the primary window's size in world units — the single quantity every
/// screen-relative layout in this crate (HUD, dialog, level-select,
/// victory/defeat) derives its positions and wrap widths from.
pub(crate) fn window_half_extent(windows: &Query<&Window>) -> Vec2 {
    windows
        .single()
        .map(|window| Vec2::new(window.width(), window.height()) / 2.0)
        .unwrap_or(DEFAULT_WINDOW_HALF_EXTENT)
}

/// Where the HUD text's anchor point and wrap width should sit for the given
/// window half-extent — shared by `spawn_hud` and `sync::reposition_hud_on_resize`
/// so the two can't drift apart.
pub(crate) fn hud_layout(half: Vec2) -> (Vec3, TextBounds) {
    let position = Vec3::new(0.0, half.y - HUD_MARGIN, 10.0);
    let bounds = TextBounds::new_horizontal((2.0 * (half.x - HUD_MARGIN)).max(160.0));
    (position, bounds)
}

const BUILDABLE_COLOR: Color = Color::srgb(0.25, 0.3, 0.22);
const PATH_COLOR: Color = Color::srgb(0.55, 0.42, 0.24);
const TOMBAK_COLOR: Color = Color::srgb(0.85, 0.35, 0.25);
const PEMANAH_COLOR: Color = Color::srgb(0.35, 0.6, 0.9);
const SUMPITAN_COLOR: Color = Color::srgb(0.45, 0.75, 0.3);
const PERAMPOK_COLOR: Color = Color::srgb(0.7, 0.15, 0.6);
const PEMANAH_ENEMY_COLOR: Color = Color::srgb(0.9, 0.75, 0.2);
const PRAJURIT_RIVAL_COLOR: Color = Color::srgb(0.6, 0.6, 0.65);
const KOMANDAN_BAYANGAN_COLOR: Color = Color::srgb(0.35, 0.02, 0.05);
/// Placeholder Wira art color: gold, visually distinct from every tower and
/// enemy color above.
const WIRA_COLOR: Color = Color::srgb(0.95, 0.85, 0.3);
const CELL_GAP: f32 = 2.0 * SCALE;
/// Enemies draw above the grid cells but below towers, so a tower standing
/// on the same cell an enemy is passing through still reads as "in front."
const ENEMY_Z: f32 = 0.5;
/// Towers draw above the grid cells but below the HUD text.
const TOWER_Z: f32 = 1.0;
/// Attack projectiles draw above towers (so a projectile flying past reads
/// as "in front of" the tower that fired it) but below Wira.
const PROJECTILE_Z: f32 = 1.2;
/// Wira draws above towers — he's the hero unit, so he reads as "on top"
/// even when standing over a tower's cell.
const WIRA_Z: f32 = 1.5;
/// The tower-range indicator draws above grid tiles but below enemies, so it
/// never hides gameplay-relevant sprites while still reading as "on the
/// grid."
const TOWER_RANGE_INDICATOR_Z: f32 = 0.2;

/// Gate-tile color at full Nyawa Rakyat, blended toward
/// [`GATE_CRITICAL_COLOR`] as they're lost. Deliberately distinct from
/// `PATH_COLOR` so the gate reads as "the thing being defended" rather than
/// as one more path cell.
const GATE_FULL_COLOR: Color = Color::srgb(0.35, 0.7, 0.45);
/// Gate-tile color once Nyawa Rakyat hit zero.
const GATE_CRITICAL_COLOR: Color = Color::srgb(0.75, 0.15, 0.15);

/// HP-bar color at full HP, blended toward [`HP_BAR_EMPTY_COLOR`] as an
/// enemy is worn down.
const HP_BAR_FULL_COLOR: Color = Color::srgb(0.25, 0.8, 0.3);
const HP_BAR_EMPTY_COLOR: Color = Color::srgb(0.85, 0.2, 0.2);
/// Backdrop behind every proportional bar (enemy HP, Nyawa Rakyat), so the
/// "missing" part of the bar still reads as part of the bar.
const BAR_BACKGROUND_COLOR: Color = Color::srgb(0.12, 0.12, 0.14);

/// Translucent overlay color for a cell within a tower's range — low alpha
/// so overlapping cells still read as a single highlighted area rather than
/// stacking into an opaque block.
const TOWER_RANGE_INDICATOR_COLOR: Color = Color::srgba(0.95, 0.85, 0.3, 0.25);

/// Size of a projectile's placeholder-art quad, in the same solid-`Sprite`
/// idiom as every other piece of art in this file — deliberately small so it
/// reads as "a shot in flight," not another tower/enemy.
const PROJECTILE_SIZE: Vec2 = Vec2::splat(8.0 * SCALE);
/// Real-time seconds a ranged shot's `game::PendingHit` takes to travel one
/// cell of distance, mirroring `game`'s own tick-based delay math exactly
/// (`Time::<Fixed>` is configured to `TICK_DURATION_SECS` in `main.rs`, so a
/// tick really is that many real seconds).
#[allow(clippy::cast_precision_loss)] // small tick counts (single digits), far under f32's 23-bit mantissa
const PROJECTILE_SECONDS_PER_CELL: f32 =
    PROJECTILE_TRAVEL_TICKS_PER_CELL as f32 * TICK_DURATION_SECS;
/// Base speed a projectile closes on its target at, in world units per
/// second — used as-is by [`TowerKind::MenaraSumpitan`], and scaled per
/// archetype by [`projectile_speed`] (e.g. [`TowerKind::MenaraPemanah`]
/// shoots faster). A ranged tower's damage no longer lands the tick it
/// fires: `game` queues it for `game::PROJECTILE_TRAVEL_TICKS_PER_CELL`
/// ticks per cell of distance, so the shot has to *visibly travel* for the
/// hit to read as "the arrow arrived." Derived as
/// `TILE_SIZE / PROJECTILE_SECONDS_PER_CELL` so a shot at this base speed
/// crosses each cell in exactly the time `game::resolve_pending_hits` takes
/// to apply that cell's worth of delay. An archetype whose
/// [`projectile_speed`] differs from this base value will visually arrive
/// slightly before or after its damage actually lands — accepted as a minor
/// cosmetic trade-off for [`TowerKind::MenaraPemanah`], which is tuned to
/// *feel* fast rather than to stay millisecond-exact with `game`'s hit
/// timing (see [`GameState::resolve_tower_damage`]'s doc comment for why the
/// two are independent knobs).
pub(crate) const PROJECTILE_SPEED: f32 = TILE_SIZE / PROJECTILE_SECONDS_PER_CELL;
/// Multiplier on [`PROJECTILE_SPEED`] for [`TowerKind::MenaraPemanah`]'s
/// shots specifically, so its arrow reads as faster than
/// [`TowerKind::MenaraSumpitan`]'s dart. Placeholder economy value (see
/// `game::TowerKind::place_cost`).
const MENARA_PEMANAH_PROJECTILE_SPEED_MULTIPLIER: f32 = 1.5;
/// How fast a shot fired by a tower of `kind` closes on its target, in world
/// units per second. Stored on the spawned [`Projectile`] itself
/// (`spawn_projectile`) so `sync::update_projectiles` can move each
/// in-flight shot at its own speed rather than one shared global rate.
#[must_use]
pub(crate) fn projectile_speed(kind: TowerKind) -> f32 {
    match kind {
        TowerKind::MenaraPemanah => PROJECTILE_SPEED * MENARA_PEMANAH_PROJECTILE_SPEED_MULTIPLIER,
        // `MenaraTombak` never spawns a `Projectile` (melee hits are
        // instant), so this arm is unreachable in practice — included only
        // so the match stays exhaustive if that ever changes.
        TowerKind::MenaraSumpitan | TowerKind::MenaraTombak => PROJECTILE_SPEED,
    }
}
/// Hard upper bound on a projectile's lifetime, in seconds. Comfortably
/// longer than the worst-case travel time (longest tower range ×
/// `PROJECTILE_SECONDS_PER_CELL`, at the base [`PROJECTILE_SPEED`]) so a
/// max-range shot always visually arrives before this timeout would retire
/// it — this is a safety net for a target that fully outruns its shot, not
/// the normal arrival path.
pub(crate) const PROJECTILE_MAX_LIFETIME_SECS: f32 = PROJECTILE_SECONDS_PER_CELL * 6.0;
/// How close a projectile must get to its target before it counts as having
/// arrived, in world units — half its own quad, so it despawns the frame it
/// visually overlaps the target rather than jittering around it.
pub(crate) const PROJECTILE_ARRIVAL_EPSILON: f32 = PROJECTILE_SIZE.x / 2.0;

/// How long a melee/Wira impact burst lasts, in seconds. Short: it stands
/// in for a hit that already landed this tick, so it should read as a
/// flash, not as something in flight.
pub(crate) const MELEE_IMPACT_MAX_LIFETIME_SECS: f32 = 0.2;
/// The burst's starting quad size, grown toward roughly a full tile over
/// its lifetime by `sync::update_melee_impacts`.
const MELEE_IMPACT_BASE_SIZE: f32 = TILE_SIZE * 0.3;
/// How much bigger the burst gets by the end of its lifetime, as a
/// multiple of [`MELEE_IMPACT_BASE_SIZE`].
pub(crate) const MELEE_IMPACT_MAX_SCALE: f32 = 2.2;
/// The burst's quad size at `elapsed == 0`, so `sync::update_melee_impacts`
/// can scale from the same baseline this spawns with.
pub(crate) const MELEE_IMPACT_SIZE: Vec2 = Vec2::splat(MELEE_IMPACT_BASE_SIZE);
/// Near-white hot flash: deliberately distinct from [`WIRA_COLOR`] (warm
/// yellow) and [`TOMBAK_COLOR`] (orange-red), the two units that produce
/// these bursts, so the impact doesn't read as another copy of the
/// attacker's sprite.
const MELEE_IMPACT_COLOR: Color = Color::srgba(1.0, 0.97, 0.9, 0.9);
/// Impact bursts draw above projectiles, so a burst on an enemy that's also
/// being shot at is never hidden behind an arrow crossing the same cell.
const MELEE_IMPACT_Z: f32 = PROJECTILE_Z + 0.1;

const ENEMY_HP_BAR_SIZE: Vec2 = Vec2::new((TILE_SIZE - CELL_GAP) * 0.7, 5.0 * SCALE);
/// Vertical gap between an enemy's quad and the HP bar floating above it.
const ENEMY_HP_BAR_GAP: f32 = 4.0 * SCALE;
/// HP bars draw just above enemies so an enemy passing under another one's
/// bar can't hide it, but still below towers.
const ENEMY_HP_BAR_Z: f32 = 0.6;

const NYAWA_BAR_SIZE: Vec2 = Vec2::new(220.0 * SCALE, 14.0 * SCALE);
/// Vertical gap between the bottom of the HUD's three text lines and the
/// Nyawa Rakyat bar hanging below them.
const NYAWA_BAR_TOP_GAP: f32 = 96.0 * SCALE;

/// A bar fill's size for a `0.0..=1.0` proportion, shrinking horizontally
/// only. Paired with `Anchor::CenterLeft` so the fill drains toward its
/// background's left edge instead of shrinking around its own center.
pub(crate) fn bar_fill_size(size: Vec2, ratio: f32) -> Vec2 {
    Vec2::new(size.x * ratio.clamp(0.0, 1.0), size.y)
}

/// Where a `Anchor::CenterLeft` fill sits so it starts at the left edge of a
/// background quad centered on `center`.
fn bar_fill_origin(center: Vec2, size: Vec2) -> Vec2 {
    Vec2::new(center.x - size.x / 2.0, center.y)
}

/// Share of Nyawa Rakyat still standing, `0.0..=1.0`. A level authored with
/// zero starting Nyawa Rakyat would be unwinnable, but the division still
/// has to be defined, so it reads as fully drained.
#[allow(clippy::cast_precision_loss)] // Nyawa Rakyat counts are single digits, far below f32's mantissa
pub(crate) fn nyawa_ratio(state: &GameState) -> f32 {
    if state.max_nyawa_rakyat == 0 {
        return 0.0;
    }
    state.nyawa_rakyat as f32 / state.max_nyawa_rakyat as f32
}

/// The gate cell's color for a given remaining-Nyawa-Rakyat proportion.
pub(crate) fn gate_color(ratio: f32) -> Color {
    GATE_CRITICAL_COLOR.mix(&GATE_FULL_COLOR, ratio.clamp(0.0, 1.0))
}

/// The HUD Nyawa Rakyat bar's background center, fill origin, and size for
/// the given window half-extent — shared by `spawn_nyawa_bar`,
/// `sync::sync_nyawa_bar` and `sync::reposition_hud_on_resize` so the three
/// can't drift apart.
pub(crate) fn nyawa_bar_layout(half: Vec2) -> (Vec2, Vec2, Vec2) {
    let center = Vec2::new(
        -half.x + HUD_MARGIN + NYAWA_BAR_SIZE.x / 2.0,
        half.y - HUD_MARGIN - NYAWA_BAR_TOP_GAP,
    );
    (
        center,
        bar_fill_origin(center, NYAWA_BAR_SIZE),
        NYAWA_BAR_SIZE,
    )
}

pub fn spawn_camera(mut commands: Commands) {
    commands.spawn(Camera2d);
}

/// Converts a grid cell to a world position, centering the grid on the
/// origin so `spawn_camera`'s default-positioned `Camera2d` frames it.
#[allow(clippy::cast_precision_loss)] // grid coords are tile counts, far below f32's mantissa
pub(crate) fn cell_to_world(position: GridPosition, grid_width: i32, grid_height: i32) -> Vec3 {
    let origin_x = -(grid_width as f32) * TILE_SIZE / 2.0 + TILE_SIZE / 2.0;
    let origin_y = (grid_height as f32) * TILE_SIZE / 2.0 - TILE_SIZE / 2.0;
    Vec3::new(
        origin_x + position.x as f32 * TILE_SIZE,
        origin_y - position.y as f32 * TILE_SIZE,
        0.0,
    )
}

/// The inverse of [`cell_to_world`]: which grid cell a world-space point
/// falls in, or `None` when it lands off the grid. Used to turn a click into
/// the `GridPosition` handed to `GameState::place_tower`.
#[allow(clippy::cast_precision_loss)] // grid coords are tile counts, far below f32's mantissa
#[allow(clippy::cast_possible_truncation)] // bounds-checked against the grid immediately below
pub fn world_to_cell(world: Vec2, grid_width: i32, grid_height: i32) -> Option<GridPosition> {
    let origin_x = -(grid_width as f32) * TILE_SIZE / 2.0 + TILE_SIZE / 2.0;
    let origin_y = (grid_height as f32) * TILE_SIZE / 2.0 - TILE_SIZE / 2.0;
    let x = ((world.x - origin_x) / TILE_SIZE).round();
    let y = ((origin_y - world.y) / TILE_SIZE).round();
    if x < 0.0 || y < 0.0 || x >= grid_width as f32 || y >= grid_height as f32 {
        return None;
    }
    Some(GridPosition {
        x: x as i32,
        y: y as i32,
    })
}

/// `pub(crate)` so `sync::spawn_attack_projectiles` can color a projectile by
/// its firing tower's archetype, the same colors the tower sprite itself
/// uses.
pub(crate) fn tower_color(kind: TowerKind) -> Color {
    match kind {
        TowerKind::MenaraTombak => TOMBAK_COLOR,
        TowerKind::MenaraPemanah => PEMANAH_COLOR,
        TowerKind::MenaraSumpitan => SUMPITAN_COLOR,
    }
}

fn enemy_color(kind: EnemyKind) -> Color {
    match kind {
        EnemyKind::PerampokBayangan => PERAMPOK_COLOR,
        EnemyKind::PemanahBayangan => PEMANAH_ENEMY_COLOR,
        EnemyKind::PrajuritRival => PRAJURIT_RIVAL_COLOR,
        EnemyKind::KomandanBayangan => KOMANDAN_BAYANGAN_COLOR,
    }
}

/// Placeholder tower art: a colored quad per archetype that grows with the
/// tower's tier, in the same solid-`Sprite` idiom as the grid cells.
pub(crate) fn spawn_tower_sprite(
    commands: &mut Commands,
    tower: &PlacedTower,
    state_size: (i32, i32),
) {
    let (grid_width, grid_height) = state_size;
    let tier_scale = 0.4 + 0.2 * f32::from(tower.tier.min(MAX_TOWER_TIER));
    let mut translation = cell_to_world(tower.position, grid_width, grid_height);
    translation.z = TOWER_Z;
    commands.spawn((
        Sprite {
            color: tower_color(tower.kind),
            custom_size: Some(Vec2::splat((TILE_SIZE - CELL_GAP) * tier_scale)),
            ..default()
        },
        Transform::from_translation(translation),
        TowerSprite,
        PlayingUi,
    ));
}

/// Highlights every cell within `range` (Chebyshev distance) of `center`
/// with a translucent overlay, so a focused or previewed tower's reach reads
/// directly off the grid instead of the player having to count cells
/// themselves. `range`/distance semantics match
/// `game::resolve_tower_damage`'s exactly (both walk the same Chebyshev
/// definition), so the highlighted cells are always the ones that actually
/// take damage.
pub(crate) fn spawn_tower_range_indicator(
    commands: &mut Commands,
    center: GridPosition,
    range: u32,
    grid_width: i32,
    grid_height: i32,
) {
    let range = i32::try_from(range).unwrap_or(i32::MAX);
    for dy in -range..=range {
        for dx in -range..=range {
            if dx.abs().max(dy.abs()) > range {
                continue;
            }
            let position = GridPosition {
                x: center.x + dx,
                y: center.y + dy,
            };
            if position.x < 0
                || position.y < 0
                || position.x >= grid_width
                || position.y >= grid_height
            {
                continue;
            }
            let mut translation = cell_to_world(position, grid_width, grid_height);
            translation.z = TOWER_RANGE_INDICATOR_Z;
            commands.spawn((
                Sprite {
                    color: TOWER_RANGE_INDICATOR_COLOR,
                    custom_size: Some(Vec2::splat(TILE_SIZE - CELL_GAP)),
                    ..default()
                },
                Transform::from_translation(translation),
                TowerRangeIndicator,
                PlayingUi,
            ));
        }
    }
}

/// Spawns one short-lived visual projectile at `origin`, homing toward
/// `target_enemy` (falling back to `last_known_target` once that entity is
/// gone) — a cosmetic overlay on top of `game::resolve_tower_damage`'s
/// instant hitscan, not a timing change: the damage it represents already
/// applied the moment the tick ran, this only gives the player something to
/// see. `kind` (the archetype that fired it) picks both its color (see
/// [`tower_color`]) and its speed (see [`projectile_speed`]), fixed for this
/// shot's whole flight.
pub(crate) fn spawn_projectile(
    commands: &mut Commands,
    origin: Vec3,
    last_known_target: Vec3,
    target_enemy: Option<Entity>,
    kind: TowerKind,
) {
    let mut spawn_translation = origin;
    spawn_translation.z = PROJECTILE_Z;
    commands.spawn((
        Sprite {
            color: tower_color(kind),
            custom_size: Some(PROJECTILE_SIZE),
            ..default()
        },
        Transform::from_translation(spawn_translation),
        Projectile {
            target_enemy,
            last_known_target,
            elapsed: 0.0,
            max_lifetime: PROJECTILE_MAX_LIFETIME_SECS,
            speed: projectile_speed(kind),
        },
        ProjectileSprite,
        PlayingUi,
    ));
}

/// Spawns the non-moving impact burst for an instant melee-range hit
/// (Menara Tombak, or Wira's automatic attack) at `target`, the hit enemy's
/// current world position. Unlike [`spawn_projectile`] there's no target to
/// chase: `sync::update_melee_impacts` just grows and fades it in place,
/// then despawns it.
pub(crate) fn spawn_melee_impact(commands: &mut Commands, target: Vec3) {
    let mut spawn_translation = target;
    spawn_translation.z = MELEE_IMPACT_Z;
    commands.spawn((
        Sprite {
            color: MELEE_IMPACT_COLOR,
            custom_size: Some(MELEE_IMPACT_SIZE),
            ..default()
        },
        Transform::from_translation(spawn_translation),
        MeleeImpact {
            elapsed: 0.0,
            max_lifetime: MELEE_IMPACT_MAX_LIFETIME_SECS,
        },
        PlayingUi,
    ));
}

/// Size of an enemy's placeholder quad.
const ENEMY_SIZE: Vec2 = Vec2::splat((TILE_SIZE - CELL_GAP) * 0.5);

/// Where an enemy currently draws: the world position of the path cell it
/// last reached, lerped toward the next one by its cosmetic `progress`.
/// Shared by [`spawn_enemy_sprite`], [`spawn_enemy_hp_bar`] and
/// `sync::sync_enemies` (which moves an already-spawned quad in place), so
/// the three can't drift apart.
pub(crate) fn enemy_world_position(
    enemy: &EnemyUnit,
    path: &[GridPosition],
    state_size: (i32, i32),
) -> Vec3 {
    let (grid_width, grid_height) = state_size;
    let from = cell_to_world(enemy.position, grid_width, grid_height);
    let next_cell = path
        .get(enemy.path_index + 1)
        .copied()
        .unwrap_or(enemy.position);
    let to = cell_to_world(next_cell, grid_width, grid_height);
    let mut translation = from.lerp(to, enemy.progress.clamp(0.0, 1.0));
    translation.z = ENEMY_Z;
    translation
}

/// Placeholder enemy art: a small colored quad per archetype, tagged with
/// the enemy's [`EnemyId`] so `sync::sync_enemy_render_state` can keep this
/// exact entity alive (and projectiles keep chasing it) for as long as the
/// enemy lives — the same solid-`Sprite` idiom as [`spawn_tower_sprite`].
/// Its floating HP bar (background + fill) is spawned as its children, in
/// bar-local space centered on `Vec2::ZERO`, so `Transform` propagation
/// carries the parent's interpolated position to the bar for free — no
/// `PlayingUi` marker on the children, since despawning this parent entity
/// (in `sync::sync_enemy_render_state` or `screens::despawn_playing`)
/// recursively despawns them along with it.
pub(crate) fn spawn_enemy_sprite(
    commands: &mut Commands,
    enemy: &EnemyUnit,
    path: &[GridPosition],
    state_size: (i32, i32),
) {
    let pos = enemy_world_position(enemy, path, state_size);
    let bar_center = Vec2::new(
        0.0,
        ENEMY_SIZE.y / 2.0 + ENEMY_HP_BAR_GAP + ENEMY_HP_BAR_SIZE.y / 2.0,
    );
    let ratio = enemy_hp_ratio(enemy);
    commands
        .spawn((
            Sprite {
                color: enemy_color(enemy.kind),
                custom_size: Some(ENEMY_SIZE),
                ..default()
            },
            Transform::from_translation(pos),
            EnemySprite,
            EnemyId(enemy.id),
            EnemyRenderPos {
                prev: pos,
                curr: pos,
            },
            PlayingUi,
        ))
        .with_children(|parent| {
            parent.spawn((
                Sprite {
                    color: BAR_BACKGROUND_COLOR,
                    custom_size: Some(ENEMY_HP_BAR_SIZE),
                    ..default()
                },
                Transform::from_translation(bar_center.extend(ENEMY_HP_BAR_Z - ENEMY_Z)),
                EnemyHpBar,
            ));
            parent.spawn((
                Sprite {
                    color: HP_BAR_EMPTY_COLOR.mix(&HP_BAR_FULL_COLOR, ratio),
                    custom_size: Some(bar_fill_size(ENEMY_HP_BAR_SIZE, ratio)),
                    anchor: Anchor::CenterLeft,
                    ..default()
                },
                Transform::from_translation(
                    bar_fill_origin(bar_center, ENEMY_HP_BAR_SIZE)
                        .extend(ENEMY_HP_BAR_Z + 0.01 - ENEMY_Z),
                ),
                EnemyHpBarFill,
                EnemyId(enemy.id),
            ));
        });
}

/// Resizes/recolors an already-spawned HP-bar fill quad for an enemy's
/// current HP, without touching its (parent-relative, constant) position.
/// Called every tick by `sync::sync_enemy_render_state` on the
/// [`EnemyHpBarFill`] child of a still-alive [`EnemySprite`], replacing the
/// old despawn-and-respawn-the-whole-bar idiom now that the bar rides along
/// with its parent's interpolated `Transform` automatically.
pub(crate) fn update_enemy_hp_bar_fill(sprite: &mut Sprite, enemy: &EnemyUnit) {
    let ratio = enemy_hp_ratio(enemy);
    sprite.custom_size = Some(bar_fill_size(ENEMY_HP_BAR_SIZE, ratio));
    sprite.color = HP_BAR_EMPTY_COLOR.mix(&HP_BAR_FULL_COLOR, ratio);
}

/// Share of an enemy's max HP still standing, `0.0..=1.0`.
#[allow(clippy::cast_precision_loss)] // HP values are low hundreds, far below f32's mantissa
fn enemy_hp_ratio(enemy: &EnemyUnit) -> f32 {
    let max_hp = enemy.kind.max_hp();
    if max_hp <= 0 {
        return 0.0;
    }
    (enemy.hp.max(0) as f32 / max_hp as f32).clamp(0.0, 1.0)
}

/// Placeholder Wira art: a distinct gold quad, in the same solid-`Sprite`
/// idiom as [`spawn_tower_sprite`]/[`spawn_enemy_sprite`]. Returns the
/// spawned entity so `sync_wira` can reposition this single, always-present
/// sprite in place rather than despawning/respawning it.
pub(crate) fn spawn_wira_sprite(
    commands: &mut Commands,
    position: GridPosition,
    state_size: (i32, i32),
) -> Entity {
    let (grid_width, grid_height) = state_size;
    let mut translation = cell_to_world(position, grid_width, grid_height);
    translation.z = WIRA_Z;
    commands
        .spawn((
            Sprite {
                color: WIRA_COLOR,
                custom_size: Some(Vec2::splat(TILE_SIZE - CELL_GAP)),
                ..default()
            },
            Transform::from_translation(translation),
            WiraSprite,
            PlayingUi,
        ))
        .id()
}

/// Spawns Wira's placeholder sprite at his starting position, reading
/// `GameState.wira.position` from `level` the same way [`spawn_level`] reads
/// `GameState` for the grid.
#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
pub fn spawn_wira(mut commands: Commands, level: Res<Level>) {
    let state = &level.state;
    spawn_wira_sprite(
        &mut commands,
        state.wira.position,
        (state.grid_width, state.grid_height),
    );
}

/// Renders every grid cell as a placeholder colored `Sprite` quad — path
/// cells one color, buildable ground another — per the ticket's
/// no-ASCII-glyphs decision. Towers are drawn on top by `sync_towers`;
/// enemies are drawn on top by `sync_enemies`.
#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
pub fn spawn_level(mut commands: Commands, level: Res<Level>) {
    let state = &level.state;
    let gate = state.path.last().copied();
    let nyawa = nyawa_ratio(state);
    for y in 0..state.grid_height {
        for x in 0..state.grid_width {
            let position = GridPosition { x, y };
            let is_gate = gate == Some(position);
            let color = if is_gate {
                gate_color(nyawa)
            } else if state.is_path_cell(position) {
                PATH_COLOR
            } else {
                BUILDABLE_COLOR
            };
            let transform = Transform::from_translation(cell_to_world(
                position,
                state.grid_width,
                state.grid_height,
            ));
            let sprite = Sprite {
                color,
                custom_size: Some(Vec2::splat(TILE_SIZE - CELL_GAP)),
                ..default()
            };
            if is_gate {
                commands.spawn((sprite, transform, GateTile, PlayingUi));
            } else {
                commands.spawn((sprite, transform, GridTile, PlayingUi));
            }
        }
    }
}

/// Spawns the HUD's Nyawa Rakyat bar — a dark backdrop plus a proportional
/// fill — under the HUD text. `sync::sync_nyawa_bar` resizes the fill as
/// Nyawa Rakyat are lost; `sync::reposition_hud_on_resize` keeps both quads
/// pinned to the window's top-left corner.
#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
pub fn spawn_nyawa_bar(mut commands: Commands, level: Res<Level>, windows: Query<&Window>) {
    let (center, fill_origin, size) = nyawa_bar_layout(window_half_extent(&windows));
    let ratio = nyawa_ratio(&level.state);
    commands.spawn((
        Sprite {
            color: BAR_BACKGROUND_COLOR,
            custom_size: Some(size),
            ..default()
        },
        Transform::from_translation(center.extend(10.0)),
        NyawaRakyatBar,
        PlayingUi,
    ));
    commands.spawn((
        Sprite {
            color: gate_color(ratio),
            custom_size: Some(bar_fill_size(size, ratio)),
            anchor: Anchor::CenterLeft,
            ..default()
        },
        Transform::from_translation(fill_origin.extend(10.1)),
        NyawaRakyatBarFill,
        PlayingUi,
    ));
}

/// Spawns the HUD's Emas/Nyawa Rakyat text pinned to the top of the current
/// window, sourced from `GameState` (`sync_hud` keeps its text in sync once
/// those values change; `sync::reposition_hud_on_resize` keeps its position
/// and wrap width in sync with the window's actual size).
#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
pub fn spawn_hud(mut commands: Commands, level: Res<Level>, windows: Query<&Window>) {
    let state = &level.state;
    let (position, bounds) = hud_layout(window_half_extent(&windows));
    commands.spawn((
        Text2d::new(hud_text(state)),
        TextFont {
            font_size: TILE_SIZE * 0.5,
            ..default()
        },
        TextColor(Color::WHITE),
        Anchor::TopCenter,
        bounds,
        Transform::from_translation(position),
        ResourceHud,
        PlayingUi,
    ));
}

pub(crate) fn hud_text(state: &GameState) -> String {
    let wave_line = wave_status_text(state);
    let wira_line = wira_status_text(state);
    let emas = state.emas;
    let nyawa_rakyat = state.nyawa_rakyat;
    format!(
        "Emas: {emas}   Nyawa Rakyat: {nyawa_rakyat}\n\
         {wave_line}   [Space] trigger wave early (+{EARLY_WAVE_BONUS_EMAS} Emas)\n\
         {wira_line} "
    )
}

/// Describes Wira's automatic attack readiness for the HUD's status line.
fn wira_status_text(state: &GameState) -> String {
    if state.wira.skill_cooldown > 0 {
        format!("Wira: cooldown {} ticks", state.wira.skill_cooldown)
    } else {
        "Wira: ready to attack".to_string()
    }
}

/// Describes `state.wave_phase` for the HUD's wave-status line.
fn wave_status_text(state: &GameState) -> String {
    match state.wave_phase {
        WavePhase::Countdown => format!(
            "Wave {}/{} in {:.1}s",
            state.wave_index + 1,
            state.waves.len(),
            state.wave_timer.max(0.0)
        ),
        WavePhase::Spawning { .. } => {
            format!(
                "Wave {}/{} spawning",
                state.wave_index + 1,
                state.waves.len()
            )
        }
        WavePhase::Finished => "All waves cleared".to_string(),
    }
}

pub(crate) fn tower_kind_label(kind: TowerKind) -> &'static str {
    match kind {
        TowerKind::MenaraTombak => "Menara Tombak",
        TowerKind::MenaraPemanah => "Menara Pemanah",
        TowerKind::MenaraSumpitan => "Menara Sumpitan",
    }
}
