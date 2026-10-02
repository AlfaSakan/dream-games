use bevy::color::Mix;
use bevy::prelude::*;

use super::layout::{CELL_GAP, SCALE, TILE_SIZE};
use crate::game::{EnemyKind, TowerKind};

pub(super) const BUILDABLE_COLOR: Color = Color::srgb(0.25, 0.3, 0.22);

pub(super) const PATH_COLOR: Color = Color::srgb(0.55, 0.42, 0.24);

const TOMBAK_COLOR: Color = Color::srgb(0.85, 0.35, 0.25);

const PEMANAH_COLOR: Color = Color::srgb(0.35, 0.6, 0.9);

const SUMPITAN_COLOR: Color = Color::srgb(0.45, 0.75, 0.3);

const LANTAKA_COLOR: Color = Color::srgb(0.55, 0.35, 0.85);

const PERAMPOK_COLOR: Color = Color::srgb(0.7, 0.15, 0.6);

const PEMANAH_ENEMY_COLOR: Color = Color::srgb(0.9, 0.75, 0.2);

const PRAJURIT_RIVAL_COLOR: Color = Color::srgb(0.6, 0.6, 0.65);

const KOMANDAN_BAYANGAN_COLOR: Color = Color::srgb(0.35, 0.02, 0.05);

/// Placeholder Pengintai Bayangan art color: a pale, washed-out cyan-green
/// that reads as "fast/ephemeral" and stays distinct from every other enemy
/// color above.
const PENGINTAI_COLOR: Color = Color::srgb(0.6, 0.95, 0.85);

/// Placeholder Wira art color: gold, visually distinct from every tower and
/// enemy color above.
pub(super) const WIRA_COLOR: Color = Color::srgb(0.95, 0.85, 0.3);

/// Enemies draw above the grid cells but below towers, so a tower standing
/// on the same cell an enemy is passing through still reads as "in front."
pub(super) const ENEMY_Z: f32 = 0.5;

/// Towers draw above the grid cells but below the HUD text.
pub(super) const TOWER_Z: f32 = 1.0;

/// Attack projectiles draw above towers (so a projectile flying past reads
/// as "in front of" the tower that fired it) but below Wira.
pub(super) const PROJECTILE_Z: f32 = 1.2;

/// Wira draws above towers — he's the hero unit, so he reads as "on top"
/// even when standing over a tower's cell.
pub(super) const WIRA_Z: f32 = 1.5;

/// The tower-range indicator draws above grid tiles but below enemies, so it
/// never hides gameplay-relevant sprites while still reading as "on the
/// grid."
pub(super) const TOWER_RANGE_INDICATOR_Z: f32 = 0.2;

/// Gate-tile color at full Nyawa Rakyat, blended toward
/// [`GATE_CRITICAL_COLOR`] as they're lost. Deliberately distinct from
/// `PATH_COLOR` so the gate reads as "the thing being defended" rather than
/// as one more path cell.
const GATE_FULL_COLOR: Color = Color::srgb(0.35, 0.7, 0.45);

/// Gate-tile color once Nyawa Rakyat hit zero.
const GATE_CRITICAL_COLOR: Color = Color::srgb(0.75, 0.15, 0.15);

/// HP-bar color at full HP, blended toward [`HP_BAR_EMPTY_COLOR`] as an
/// enemy is worn down.
pub(super) const HP_BAR_FULL_COLOR: Color = Color::srgb(0.25, 0.8, 0.3);

pub(super) const HP_BAR_EMPTY_COLOR: Color = Color::srgb(0.85, 0.2, 0.2);

/// Backdrop behind every proportional bar (enemy HP, Nyawa Rakyat), so the
/// "missing" part of the bar still reads as part of the bar.
pub(super) const BAR_BACKGROUND_COLOR: Color = Color::srgb(0.12, 0.12, 0.14);

/// Translucent overlay color for a cell within a tower's range — low alpha
/// so overlapping cells still read as a single highlighted area rather than
/// stacking into an opaque block.
pub(super) const TOWER_RANGE_INDICATOR_COLOR: Color = Color::srgba(0.95, 0.85, 0.3, 0.25);

/// Size of a projectile's placeholder-art quad, in the same solid-`Sprite`
/// idiom as every other piece of art in this file — deliberately small so it
/// reads as "a shot in flight," not another tower/enemy.
pub(super) const PROJECTILE_SIZE: Vec2 = Vec2::splat(8.0 * SCALE);

/// Real-time seconds a ranged shot's [`crate::components::Projectile`]
/// takes to travel one cell of distance at the base [`PROJECTILE_SPEED`] —
/// a purely cosmetic tuning knob now that a shot's damage lands exactly
/// when its projectile visually reaches the target
/// (`GameState::apply_ranged_hit`, called from `sync::update_projectiles`)
/// rather than on a fixed tick-count delay. Lower this to make every
/// ranged tower's shots close on their target faster.
const PROJECTILE_SECONDS_PER_CELL: f32 = 0.25;

/// Base speed a projectile closes on its target at, in world units per
/// second — used as-is by [`TowerKind::MenaraSumpitan`], and scaled per
/// archetype by [`projectile_speed`] (e.g. [`TowerKind::MenaraPemanah`]
/// shoots faster). Derived as `TILE_SIZE / PROJECTILE_SECONDS_PER_CELL`.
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
        TowerKind::MenaraSumpitan | TowerKind::MenaraTombak | TowerKind::MenaraLantaka => {
            PROJECTILE_SPEED
        }
    }
}

/// Hard upper bound on a projectile's lifetime, in seconds. Comfortably
/// longer than the worst-case travel time (longest tower range ×
/// `PROJECTILE_SECONDS_PER_CELL`, at the base [`PROJECTILE_SPEED`]) so a
/// max-range shot always visually arrives before this timeout would retire
/// it — this is a safety net for a target that fully outruns its shot, not
/// the normal arrival path.
pub(crate) const PROJECTILE_MAX_LIFETIME_SECS: f32 = PROJECTILE_SECONDS_PER_CELL * 6.0;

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
pub(super) const MELEE_IMPACT_COLOR: Color = Color::srgba(1.0, 0.97, 0.9, 0.9);

/// Impact bursts draw above projectiles, so a burst on an enemy that's also
/// being shot at is never hidden behind an arrow crossing the same cell.
pub(super) const MELEE_IMPACT_Z: f32 = PROJECTILE_Z + 0.1;

pub(super) const ENEMY_HP_BAR_SIZE: Vec2 = Vec2::new((TILE_SIZE - CELL_GAP) * 0.7, 5.0 * SCALE);

/// Vertical gap between an enemy's quad and the HP bar floating above it.
pub(super) const ENEMY_HP_BAR_GAP: f32 = 4.0 * SCALE;

/// HP bars draw just above enemies so an enemy passing under another one's
/// bar can't hide it, but still below towers.
pub(super) const ENEMY_HP_BAR_Z: f32 = 0.6;

/// The gate cell's color for a given remaining-Nyawa-Rakyat proportion.
pub(crate) fn gate_color(ratio: f32) -> Color {
    GATE_CRITICAL_COLOR.mix(&GATE_FULL_COLOR, ratio.clamp(0.0, 1.0))
}

/// `pub(crate)` so `sync::spawn_attack_projectiles` can color a projectile by
/// its firing tower's archetype, the same colors the tower sprite itself
/// uses.
pub(crate) fn tower_color(kind: TowerKind) -> Color {
    match kind {
        TowerKind::MenaraTombak => TOMBAK_COLOR,
        TowerKind::MenaraPemanah => PEMANAH_COLOR,
        TowerKind::MenaraSumpitan => SUMPITAN_COLOR,
        TowerKind::MenaraLantaka => LANTAKA_COLOR,
    }
}

pub(super) fn enemy_color(kind: EnemyKind) -> Color {
    match kind {
        EnemyKind::PerampokBayangan => PERAMPOK_COLOR,
        EnemyKind::PemanahBayangan => PEMANAH_ENEMY_COLOR,
        EnemyKind::PrajuritRival => PRAJURIT_RIVAL_COLOR,
        EnemyKind::KomandanBayangan => KOMANDAN_BAYANGAN_COLOR,
        EnemyKind::PengintaiBayangan => PENGINTAI_COLOR,
    }
}

/// Size of an enemy's placeholder quad.
pub(super) const ENEMY_SIZE: Vec2 = Vec2::splat((TILE_SIZE - CELL_GAP) * 0.5);
