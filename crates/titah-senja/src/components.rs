use bevy::prelude::*;

use crate::game::{GameState, TowerKind};

/// The Bevy-side wrapper around `GameState` — the single `Resource` the
/// Bevy layer reads/writes through, mirroring `crypt-crawler`'s `Level`.
#[derive(Resource)]
pub struct Level {
    pub state: GameState,
}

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
