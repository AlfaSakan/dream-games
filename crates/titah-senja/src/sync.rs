use bevy::prelude::*;

use crate::components::{Level, ResourceHud};
use crate::render::hud_text;

/// Keeps the Emas/Nyawa Rakyat HUD text in sync with `GameState`. A no-op
/// today (nothing mutates `Level` yet), but needed once later tickets
/// (#34, #36) change Emas/Nyawa Rakyat during play.
#[allow(clippy::needless_pass_by_value)] // Bevy systems require Res<T> by value, not &Res<T>
pub fn sync_hud(level: Res<Level>, mut query: Query<&mut Text2d, With<ResourceHud>>) {
    if !level.is_changed() {
        return;
    }
    let Ok(mut text) = query.single_mut() else {
        return;
    };
    text.0 = hud_text(level.state.emas, level.state.nyawa_rakyat);
}
