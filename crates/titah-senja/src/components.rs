use bevy::prelude::*;

use crate::game::GameState;

/// The Bevy-side wrapper around `GameState` — the single `Resource` the
/// Bevy layer reads/writes through, mirroring `crypt-crawler`'s `Level`.
#[derive(Resource)]
pub struct Level {
    pub state: GameState,
}

/// Marker on the HUD's Emas/Nyawa Rakyat text so `sync_hud` can find it.
#[derive(Component)]
pub struct ResourceHud;
