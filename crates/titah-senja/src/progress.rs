//! Level unlock/clear state (#38) and its persistence to browser local
//! storage on the wasm target. [`SaveData`]'s unlock/clear logic is pure and
//! target-independent — tested natively — while [`load`]/[`save`] are the
//! only wasm-gated part, so the storage backend can't be exercised by
//! `cargo test` on a native target.

use serde::{Deserialize, Serialize};

use crate::levels::BABAK_I_LEVEL_COUNT;

/// Which Babak I levels have been cleared. A level's unlock state is
/// derived from this rather than stored separately (level 0 is always
/// unlocked; level N+1 unlocks once level N is cleared), so there is one
/// source of truth and no way for unlock/clear to disagree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SaveData {
    pub cleared: [bool; BABAK_I_LEVEL_COUNT],
}

impl SaveData {
    /// Whether `level_index` can be selected: level 0 always can; any other
    /// level requires the previous one to be cleared.
    #[must_use]
    pub fn is_unlocked(self, level_index: usize) -> bool {
        level_index == 0 || self.cleared.get(level_index - 1).copied().unwrap_or(false)
    }

    /// Marks `level_index` cleared. Out-of-range indices are silently
    /// ignored — `BABAK_I_LEVEL_COUNT` bounds every caller in this crate.
    pub fn mark_cleared(&mut self, level_index: usize) {
        if let Some(slot) = self.cleared.get_mut(level_index) {
            *slot = true;
        }
    }
}

/// The `localStorage` key Babak I progress is saved under.
#[cfg(target_arch = "wasm32")]
const STORAGE_KEY: &str = "titah-senja.babak-1.save";

/// Loads saved progress from `localStorage`, or `SaveData::default()`
/// (nothing cleared) when there is none, storage is unavailable, or the
/// stored value fails to parse. Persistence is player convenience, not
/// gameplay-critical data, so every failure mode degrades to "start fresh"
/// rather than panicking.
#[cfg(target_arch = "wasm32")]
#[must_use]
pub fn load() -> SaveData {
    local_storage()
        .and_then(|storage| storage.get_item(STORAGE_KEY).ok().flatten())
        .and_then(|json| serde_json::from_str(&json).ok())
        .unwrap_or_default()
}

/// Saves `data` to `localStorage`. Silently does nothing if storage is
/// unavailable (private browsing, quota, etc.) — see [`load`].
#[cfg(target_arch = "wasm32")]
pub fn save(data: SaveData) {
    let Ok(json) = serde_json::to_string(&data) else {
        return;
    };
    if let Some(storage) = local_storage() {
        let _ = storage.set_item(STORAGE_KEY, &json);
    }
}

#[cfg(target_arch = "wasm32")]
fn local_storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}

/// Native builds (desktop dev/testing) have no browser to persist to, so
/// progress simply doesn't survive a restart there.
#[cfg(not(target_arch = "wasm32"))]
#[must_use]
pub fn load() -> SaveData {
    SaveData::default()
}

#[cfg(not(target_arch = "wasm32"))]
pub fn save(_data: SaveData) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fresh_save_only_unlocks_level_one() {
        let save = SaveData::default();
        assert!(save.is_unlocked(0));
        assert!(!save.is_unlocked(1));
        assert!(!save.is_unlocked(2));
    }

    #[test]
    fn clearing_a_level_unlocks_the_next_one_only() {
        let mut save = SaveData::default();
        save.mark_cleared(0);
        assert!(save.is_unlocked(1));
        assert!(!save.is_unlocked(2));
    }

    #[test]
    fn clearing_two_levels_unlocks_the_third() {
        let mut save = SaveData::default();
        save.mark_cleared(0);
        save.mark_cleared(1);
        assert!(save.is_unlocked(2));
    }

    #[test]
    fn a_cleared_level_stays_unlocked_and_thus_replayable() {
        let mut save = SaveData::default();
        save.mark_cleared(0);
        assert!(save.is_unlocked(0));
    }

    #[test]
    fn mark_cleared_ignores_an_out_of_range_index() {
        let mut save = SaveData::default();
        save.mark_cleared(BABAK_I_LEVEL_COUNT);
        assert_eq!(save, SaveData::default());
    }

    #[test]
    fn save_data_round_trips_through_json() {
        let mut save = SaveData::default();
        save.mark_cleared(0);

        let json = serde_json::to_string(&save).expect("serialize");
        let restored: SaveData = serde_json::from_str(&json).expect("deserialize");

        assert_eq!(restored, save);
    }
}
