//! The file with the open tabs, read at the start and written after each
//! change, so that the next start of the client opens the same tabs. The
//! file is `tabs` in the state directory of [`crate::state_file`].

use std::path::{Path, PathBuf};

use gpui::App;
use nomux_desktop_model::Tabs;

use crate::state_file;

/// The path of the file, `None` without a home directory.
#[must_use]
pub(crate) fn path() -> Option<PathBuf> {
    state_file::path("tabs")
}

/// The saved tabs. A missing or unreadable file gives no tabs.
#[must_use]
pub(crate) fn load(path: Option<&Path>) -> Tabs {
    state_file::load(path).map_or_else(Tabs::default, |text| Tabs::from_text(&text))
}

/// Writes the tabs on a background thread.
pub(crate) fn save(path: Option<PathBuf>, tabs: &Tabs, cx: &App) {
    state_file::save(path, tabs.to_text(), cx);
}
