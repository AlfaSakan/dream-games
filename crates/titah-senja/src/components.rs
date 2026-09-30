use bevy::prelude::*;

use crate::game::{GameState, GridPosition, PoisonStatus, TowerKind};
use crate::progress::SaveData;

/// Which screen is active. Drives what's spawned/despawned and which
/// gameplay systems run (`Playing` only) — see `screens.rs` for the
/// `OnEnter`/`OnExit`/click-handling systems per state, and `main.rs` for
/// the `run_if(in_state(...))` wiring.
#[derive(States, Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum AppState {
    #[default]
    LevelSelect,
    Playing,
    /// A narrative dialog is on screen — see `dialog::PendingDialog` for
    /// which one and what happens once it's dismissed.
    Dialog,
    Victory,
    Defeat,
}

/// The Bevy-side wrapper around `GameState` — the single `Resource` the
/// Bevy layer reads/writes through, mirroring `crypt-crawler`'s `Level`.
#[derive(Resource)]
pub struct Level {
    pub state: GameState,
}

/// Which of Babak I's levels (index into `levels::babak_1_levels()`) is
/// currently selected/being played. Set by `screens::handle_level_select_click`,
/// read by `screens::check_level_outcome` (to know which level to mark
/// cleared) and by retry (to rebuild the same level).
#[derive(Resource, Default)]
pub struct CurrentLevel(pub usize);

/// Level unlock/clear state, loaded from local storage at `Startup` and
/// saved back (wasm target only — see `progress.rs`) whenever a level is
/// cleared.
#[derive(Resource, Default)]
pub struct Progress(pub SaveData);

/// Marker on the HUD's Emas/Nyawa Rakyat text so `sync_hud` can find it.
#[derive(Component)]
pub struct ResourceHud;

/// Marker on a sprite standing in for a placed tower, so `sync_towers` can
/// rebuild the whole set whenever `GameState.towers` changes.
#[derive(Component)]
pub struct TowerSprite;

/// Marker on the quad standing in for a live enemy — one entity per
/// `GameState.enemies` entry, kept alive across ticks by
/// `sync::sync_enemy_render_state`'s id-keyed diff. Its HP bar
/// ([`EnemyHpBar`]/[`EnemyHpBarFill`]) is spawned as its children, so both
/// glide with it for free once `sync::interpolate_enemy_transforms`
/// interpolates this entity's `Transform` — only the fill's width/color
/// still needs a per-tick update.
#[derive(Component)]
pub struct EnemySprite;

/// The [`game::EnemyUnit::id`] an [`EnemySprite`] (or its HP-bar-fill child)
/// stands for. What makes an enemy's `Entity` addressable across ticks:
/// `sync::sync_enemy_render_state` matches it against `GameState.enemies` to
/// decide move/spawn/despawn and to find the fill quad to update, and
/// `sync::spawn_attack_projectiles` resolves an attack's target id to the
/// `Entity` its projectile then homes toward.
#[derive(Component)]
pub struct EnemyId(pub u32);

/// Snapshot of an [`EnemySprite`]'s world position at the start and end of
/// the fixed tick that just ran. `sync::interpolate_enemy_transforms` blends
/// between `prev` and `curr` every render frame using
/// `Time::<Fixed>::overstep_fraction()`, so the sprite glides smoothly at
/// 60fps instead of snapping once per 0.5s tick. `prev == curr` on spawn so
/// a freshly spawned enemy doesn't interpolate from a stale position.
#[derive(Component)]
pub struct EnemyRenderPos {
    pub prev: Vec3,
    pub curr: Vec3,
}

/// Marker on the static background quad of an enemy's floating HP bar,
/// spawned once as a child of its [`EnemySprite`] and never updated again —
/// only the fill quad ([`EnemyHpBarFill`]) changes after that.
#[derive(Component)]
pub struct EnemyHpBar;

/// Marker on the fill quad of an enemy's floating HP bar — a child of an
/// [`EnemySprite`], also carrying that same enemy's [`EnemyId`] so
/// `sync::sync_enemy_render_state` can find and resize/recolor it by HP
/// every tick without touching its (parent-relative, constant) position.
#[derive(Component)]
pub struct EnemyHpBarFill;

/// Marker on the gate cell's sprite — the last cell of `GameState.path`,
/// the one enemies reach to cost Nyawa Rakyat. Carried *instead of*
/// `GridTile` so `sync_gate_tile` can recolor exactly that one cell by
/// remaining Nyawa Rakyat without walking the whole grid.
#[derive(Component)]
pub struct GateTile;

/// Marker on a grid-cell sprite, so it can be despawned on `OnExit(Playing)`
/// (grid cells previously lived for the whole app lifetime; now a level
/// select screen exists in between plays).
#[derive(Component)]
pub struct GridTile;

/// Marker on every entity belonging to the `Playing` screen — grid tiles,
/// tower/enemy sprites, Wira's sprite, and the HUD — in addition to their
/// more specific markers, so `screens::despawn_playing` can clear the whole
/// screen in one query rather than one per entity kind.
#[derive(Component)]
pub struct PlayingUi;

/// Marker on every entity belonging to the level-select screen, for
/// `screens::despawn_level_select`.
#[derive(Component)]
pub struct LevelSelectUi;

/// Marker on every entity belonging to the victory/defeat screen, for
/// `screens::despawn_end_screen`.
#[derive(Component)]
pub struct EndScreenUi;

/// Marker on every entity belonging to the dialog screen, for
/// `screens::despawn_dialog_screen`.
#[derive(Component)]
pub struct DialogUi;

/// Marker on the dialog screen's portrait sprite, so `screens::handle_dialog_click`
/// can recolor it in place as the dialog advances, instead of despawn/respawn.
#[derive(Component)]
pub struct DialogPortrait;

/// Marker on the dialog screen's speaker-name text, updated in place as the
/// dialog advances.
#[derive(Component)]
pub struct DialogSpeakerText;

/// Marker on the dialog screen's line text, updated in place as the dialog
/// advances.
#[derive(Component)]
pub struct DialogLineText;

/// Marker on the dialog panel's border sprite (the larger of the two quads
/// behind the portrait/text content — see `screens::spawn_dialog_screen`).
#[derive(Component)]
pub struct DialogPanelBorder;

/// Marker on the dialog panel's fill sprite (drawn on top of
/// `DialogPanelBorder`, inset by the border width).
#[derive(Component)]
pub struct DialogPanelFill;

/// Marker on the speaker nameplate's border sprite, behind `DialogSpeakerText`.
#[derive(Component)]
pub struct DialogNameplateBorder;

/// Marker on the speaker nameplate's fill sprite, inset inside
/// `DialogNameplateBorder`.
#[derive(Component)]
pub struct DialogNameplateFill;

/// Marker on the dialog screen's "(klik untuk lanjut)" prompt text, so
/// `screens::reposition_dialog_on_resize` can keep it anchored inside the
/// panel as the window resizes.
#[derive(Component)]
pub struct DialogPromptText;

/// The actual on-screen size a level-select card or victory/defeat button
/// was spawned at, since both scale down from `screens::BUTTON_SIZE` to fit
/// small windows — `screens::rect_contains` hit-tests against this instead
/// of the constant, so clicks stay accurate after scaling.
#[derive(Component, Clone, Copy)]
pub struct ClickableSize(pub Vec2);

/// Marker on the sprite standing in for Wira, so `sync_wira` can find and
/// reposition it.
#[derive(Component)]
pub struct WiraSprite;

/// Whether Wira is currently selected for a move: set by pressing `W` or by
/// clicking Wira's own cell, cleared after the next click resolves (success
/// or rejection). A minimal stand-in for a "selected unit" highlight UI,
/// mirroring `SelectedTowerKind`'s mode-selection-via-keypress precedent.
/// Reset on every `OnEnter(AppState::Playing)` (see
/// `input::reset_wira_selection`) so it can't leak across a retry/level
/// transition.
#[derive(Resource, Default)]
pub struct WiraSelected(pub bool);

/// Marker on the HUD's Nyawa Rakyat bar background quad, so
/// `sync::reposition_hud_on_resize` can keep it pinned under the HUD text.
#[derive(Component)]
pub struct NyawaRakyatBar;

/// Marker on the HUD's Nyawa Rakyat bar fill quad, drawn on top of
/// `NyawaRakyatBar` and resized in place by `sync::sync_nyawa_bar`.
#[derive(Component)]
pub struct NyawaRakyatBarFill;

/// Which tower cell the building info panel is currently describing, or
/// `None` when no panel is open. An overlay on top of `AppState::Playing`
/// rather than a state of its own — the simulation keeps ticking behind it —
/// mirroring [`WiraSelected`]'s "selection mode as a resource" precedent.
/// Reset on every `OnEnter(AppState::Playing)` (see
/// `input::reset_building_info_panel`) so a panel can't survive a retry.
/// Mutually exclusive with [`BuildingSelectionPanel`] — both panels share
/// the same bottom band, so `input::handle_grid_click`'s panel guard never
/// lets both be open at once.
#[derive(Resource, Default)]
pub struct BuildingInfoPanel(pub Option<GridPosition>);

/// Marker on every entity making up the building info panel, so
/// `screens::sync_building_info_panel` can tear the whole panel down in one
/// query before rebuilding it — the same despawn-everything-and-respawn
/// idiom `sync::sync_towers` uses.
#[derive(Component)]
pub struct BuildingInfoUi;

/// Marker on the building info panel's "Upgrade" button quad.
#[derive(Component)]
pub struct BuildingUpgradeButton;

/// Marker on the building info panel's "Jual" (sell) button quad.
#[derive(Component)]
pub struct BuildingSellButton;

/// Whether the Wira info panel is open — set by clicking Wira's cell
/// (`input::handle_grid_click`), mirroring [`BuildingInfoPanel`] but with no
/// cell payload since there's only ever one Wira. Mutually exclusive with
/// [`BuildingInfoPanel`]/[`BuildingSelectionPanel`] (see their shared panel
/// guard in `input::handle_grid_click`). Reset on every
/// `OnEnter(AppState::Playing)` (see `input::reset_wira_info_panel`) so a
/// panel can't survive a retry.
#[derive(Resource, Default)]
pub struct WiraInfoPanel(pub bool);

/// Marker on every entity making up the Wira info panel, so
/// `screens::sync_wira_info_panel` can tear the whole panel down in one
/// query before rebuilding it, mirroring [`BuildingInfoUi`].
#[derive(Component)]
pub struct WiraInfoUi;

/// Marker on the Wira info panel's "Pindahkan" (move) button.
#[derive(Component)]
pub struct WiraMoveButton;

/// Which empty cell the build-selection panel is currently offering
/// archetypes for, or `None` when no panel is open. Opened by
/// `input::handle_grid_click` in place of the old auto-build-on-click
/// behavior; a successful pick in `screens::handle_build_selection_click`
/// closes this and opens [`BuildingInfoPanel`] on the same cell, auto-
/// focusing the tower just placed. Reset on every
/// `OnEnter(AppState::Playing)` (see `input::reset_build_selection_panel`),
/// mirroring [`BuildingInfoPanel`]'s reasoning.
#[derive(Resource, Default)]
pub struct BuildingSelectionPanel(pub Option<GridPosition>);

/// Marker on every entity making up the build-selection panel, so
/// `screens::sync_build_selection_panel` can tear the whole panel down in
/// one query before rebuilding it, mirroring [`BuildingInfoUi`].
#[derive(Component)]
pub struct BuildSelectionUi;

/// Marker + payload on one of the build-selection panel's archetype
/// buttons, so `screens::handle_build_selection_click` knows which
/// `TowerKind` a click landed on.
#[derive(Component, Clone, Copy)]
pub struct BuildOptionButton(pub TowerKind);

/// Which archetype's button the cursor is currently over on the
/// build-selection panel, with no click required — read by
/// `sync::sync_tower_range_indicator` to preview that archetype's range
/// before the player commits to building it. Set by
/// `screens::track_build_option_hover`; `None` whenever the panel is closed
/// or the cursor isn't over either button.
#[derive(Resource, Default)]
pub struct HoveredBuildOption(pub Option<TowerKind>);

/// Marker on one overlay quad of the tower-range indicator: highlights a
/// single cell within a focused/previewed tower's range. A whole set of
/// these is despawned and respawned together by
/// `sync::sync_tower_range_indicator`, the same idiom as [`BuildingInfoUi`].
#[derive(Component)]
pub struct TowerRangeIndicator;

/// A short-lived projectile homing toward the enemy it was fired at,
/// spawned by `sync::spawn_attack_projectiles` once per ranged tower shot
/// that tick. Unlike a melee/Wira [`MeleeImpact`], this is *not* purely
/// cosmetic: it carries the shot's damage/poison payload, and
/// `sync::update_projectiles` calls back into `Level` to apply it
/// (`GameState::apply_ranged_hit`) the moment the projectile actually
/// reaches the target — so the hit lands in step with what the player
/// sees rather than on a tick-count guess. Steers toward the target's
/// *live* position every frame rather than a position snapped at spawn, so
/// a projectile visibly follows an enemy that keeps walking while it's in
/// flight.
#[derive(Component)]
pub struct Projectile {
    /// The enemy this projectile chases, or `None` once it was never
    /// resolvable. Despawned enemies (killed, or through the gate) make the
    /// lookup miss, at which point `last_known_target` takes over.
    pub target_enemy: Option<Entity>,
    /// [`crate::game::EnemyUnit::id`] of the enemy this shot damages on
    /// arrival, independent of whether `target_enemy`'s Bevy `Entity` is
    /// still alive — `GameState::apply_ranged_hit` looks the target up by
    /// this id and is a no-op if it's already gone.
    pub target_id: u32,
    /// This shot's damage, applied via `GameState::apply_ranged_hit` on
    /// arrival.
    pub damage: i32,
    /// This shot's poison payload, if any, applied alongside `damage` on
    /// arrival.
    pub poison: Option<PoisonStatus>,
    /// Where `target_enemy` was the last frame it still existed — the
    /// position the projectile finishes its arc toward once the enemy is
    /// gone, so a kill doesn't leave the shot hanging in mid-air.
    pub last_known_target: Vec3,
    /// Seconds in flight, checked against `max_lifetime`.
    pub elapsed: f32,
    /// Hard despawn deadline. Arrival normally retires a projectile long
    /// before this; it only catches the pathological case of a target that
    /// somehow never converges — the damage/poison payload still applies
    /// when this fires, same as a normal arrival.
    pub max_lifetime: f32,
    /// World units per second this shot travels, fixed at spawn time from
    /// the firing tower's kind (`render::projectile_speed`) — lets
    /// different tower archetypes' shots move at different visual speeds.
    pub speed: f32,
}

/// A brief, non-moving impact-burst visual for an instant melee-range hit
/// (`TowerKind::MenaraTombak` or Wira's automatic attack) — these have no
/// meaningful travel distance, so unlike [`Projectile`] they don't chase a
/// target; they just play a short grow-and-fade burst at the hit enemy's
/// position. Spawned by `sync::spawn_attack_projectiles`, animated and
/// retired by `sync::update_melee_impacts`.
#[derive(Component, Debug)]
pub struct MeleeImpact {
    /// Seconds since the burst started, checked against `max_lifetime`.
    pub elapsed: f32,
    /// How long the whole burst lasts, in seconds.
    pub max_lifetime: f32,
}

/// Marker on a projectile's sprite, so `sync::update_projectiles` can query
/// every in-flight projectile without also matching unrelated `Transform`s.
#[derive(Component)]
pub struct ProjectileSprite;
