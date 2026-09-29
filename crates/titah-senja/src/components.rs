use bevy::prelude::*;

use crate::game::{GameState, GridPosition, TowerKind};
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

/// Which Tower Archetype the next placement click uses. A minimal stand-in
/// for the tower panel UI: the number keys set it (see `input.rs`).
#[derive(Resource)]
pub struct SelectedTowerKind {
    pub kind: TowerKind,
}

impl Default for SelectedTowerKind {
    fn default() -> Self {
        Self {
            kind: TowerKind::MenaraTombak,
        }
    }
}

/// Marker on a sprite standing in for a placed tower, so `sync_towers` can
/// rebuild the whole set whenever `GameState.towers` changes.
#[derive(Component)]
pub struct TowerSprite;

/// Marker on a sprite standing in for a live enemy, so `sync_enemies` can
/// rebuild the whole set whenever `GameState.enemies` changes.
#[derive(Component)]
pub struct EnemySprite;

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

/// Marker on the building info panel's "Tutup" button quad.
#[derive(Component)]
pub struct BuildingCloseButton;
