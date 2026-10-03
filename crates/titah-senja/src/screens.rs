//! Screen flow (#38): level select -> playing -> victory/defeat -> (retry
//! playing | back to level select). Built from the same no-`bevy_ui` idiom
//! as the rest of this crate — colored `Sprite` quads as clickable regions
//! plus `Text2d` labels, hit-tested by hand — rather than pulling in the
//! `bevy_ui`/`bevy_picking`/`bevy_a11y` feature flags this crate's
//! `Cargo.toml` deliberately trims (see its resource-usage comment).

mod build_panel;
mod building_panel;
mod dialog_screen;
mod end_screen;
mod flow;
mod layout;
mod level_select;
mod wira_panel;
pub use build_panel::{
    handle_build_selection_click, sync_build_selection_panel, track_build_option_hover,
};
pub use building_panel::{handle_building_info_click, sync_building_info_panel};
pub use dialog_screen::{
    despawn_dialog_screen, handle_dialog_click, reposition_dialog_on_resize, spawn_dialog_screen,
};
pub use end_screen::{
    despawn_end_screen, handle_end_screen_click, reposition_end_screen_on_resize,
    spawn_defeat_screen, spawn_victory_screen,
};
pub use flow::{check_level_outcome, despawn_playing};
pub use level_select::{
    despawn_level_select, handle_level_select_click, reposition_level_select_on_resize,
    spawn_level_select,
};
pub use wira_panel::{handle_wira_info_click, sync_wira_info_panel};
