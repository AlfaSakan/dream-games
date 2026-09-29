//! Narrative dialog (#43): a small ordered script of speaker/text lines,
//! advanced one at a time by click. Kept free of any `bevy` dependency, like
//! `game.rs`'s core, so the advance logic is unit-testable without spinning
//! up an `App`. `screens.rs` owns the Bevy-side spawn/despawn/click systems
//! that render whichever `Dialog` is currently pending.

use bevy::prelude::Resource;

/// One line of dialog: who's speaking, what they say, and the placeholder
/// portrait color to show alongside it (converted to a `bevy::Color` only at
/// render time, in `screens.rs`, so this module stays Bevy-free).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DialogLine {
    pub speaker: &'static str,
    pub text: &'static str,
    pub portrait_color: (u8, u8, u8),
}

/// A fixed script of lines, advanced one at a time. `advance()` past the
/// last line is a no-op that leaves `is_finished()` true and
/// `current_line()` returning `None` — callers check `is_finished()` after
/// advancing to decide whether to dismiss the dialog.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dialog {
    lines: Vec<DialogLine>,
    current: usize,
}

impl Dialog {
    pub fn new(lines: Vec<DialogLine>) -> Self {
        Self { lines, current: 0 }
    }

    pub fn current_line(&self) -> Option<&DialogLine> {
        self.lines.get(self.current)
    }

    pub fn advance(&mut self) {
        if self.current < self.lines.len() {
            self.current += 1;
        }
    }

    pub fn is_finished(&self) -> bool {
        self.current >= self.lines.len()
    }
}

/// What to do once the pending dialog is dismissed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DialogOutcome {
    /// Recruitment dialog dismissed: proceed into gameplay.
    EnterPlaying,
    /// Resolution dialog dismissed: proceed to the victory screen.
    EnterVictory,
}

/// Inserted immediately before transitioning into `AppState::Dialog` and
/// removed once dismissed — never given an `init_resource` default, so it
/// can't leak stale content into an unrelated screen.
#[derive(Resource)]
pub struct PendingDialog {
    pub dialog: Dialog,
    pub outcome: DialogOutcome,
}

/// Placeholder portrait color for Baskara: a steady blue, distinct from
/// every gameplay sprite color in `render.rs`.
const BASKARA_COLOR: (u8, u8, u8) = (60, 90, 150);
/// Placeholder portrait color for Wira, matching `render::WIRA_COLOR`'s gold
/// so the same character reads consistently between dialog and gameplay.
const WIRA_PORTRAIT_COLOR: (u8, u8, u8) = (242, 217, 77);

/// Shown before Babak I level 1 starts: Baskara recruits Wira. Placeholder
/// copy only — final script is out of scope for #43.
pub fn recruitment_dialog() -> Dialog {
    Dialog::new(vec![
        DialogLine {
            speaker: "Baskara",
            text: "[Placeholder] Wira, kerajaan butuh bantuanmu. Musuh mendekat dari utara.",
            portrait_color: BASKARA_COLOR,
        },
        DialogLine {
            speaker: "Wira",
            text: "[Placeholder] Aku siap, Panglima. Akan kupertahankan tanah ini.",
            portrait_color: WIRA_PORTRAIT_COLOR,
        },
    ])
}

/// Shown after Babak I level 3 is won: chapter resolution. Placeholder copy
/// only — final script is out of scope for #43.
pub fn resolution_dialog() -> Dialog {
    Dialog::new(vec![DialogLine {
        speaker: "Baskara",
        text: "[Placeholder] Babak pertama usai. Namun ancaman yang lebih besar masih menanti.",
        portrait_color: BASKARA_COLOR,
    }])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(speaker: &'static str) -> DialogLine {
        DialogLine {
            speaker,
            text: "text",
            portrait_color: (0, 0, 0),
        }
    }

    #[test]
    fn new_dialog_starts_at_first_line() {
        let dialog = Dialog::new(vec![line("A"), line("B")]);
        assert_eq!(dialog.current_line().unwrap().speaker, "A");
        assert!(!dialog.is_finished());
    }

    #[test]
    fn advance_moves_to_next_line() {
        let mut dialog = Dialog::new(vec![line("A"), line("B")]);
        dialog.advance();
        assert_eq!(dialog.current_line().unwrap().speaker, "B");
        assert!(!dialog.is_finished());
    }

    #[test]
    fn advance_past_last_line_marks_finished() {
        let mut dialog = Dialog::new(vec![line("A"), line("B")]);
        dialog.advance();
        dialog.advance();
        assert!(dialog.is_finished());
        assert!(dialog.current_line().is_none());
    }

    #[test]
    fn advance_when_already_finished_is_a_noop() {
        let mut dialog = Dialog::new(vec![line("A")]);
        dialog.advance();
        assert!(dialog.is_finished());
        dialog.advance();
        assert!(dialog.is_finished());
        assert!(dialog.current_line().is_none());
    }

    #[test]
    fn single_line_dialog_finishes_after_one_advance() {
        let mut dialog = Dialog::new(vec![line("A")]);
        assert!(!dialog.is_finished());
        dialog.advance();
        assert!(dialog.is_finished());
    }

    #[test]
    fn empty_dialog_is_finished_immediately() {
        let dialog = Dialog::new(vec![]);
        assert!(dialog.is_finished());
        assert!(dialog.current_line().is_none());
    }

    #[test]
    fn recruitment_and_resolution_dialogs_are_non_empty() {
        assert!(recruitment_dialog().current_line().is_some());
        assert!(resolution_dialog().current_line().is_some());
    }
}
