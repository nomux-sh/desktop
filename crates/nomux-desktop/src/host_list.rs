//! The file with the remote hosts that the user added: the SSH destination
//! and the name of the host, one host for each line. It has no password, no
//! key and no other secret. The
//! file is `hosts` in the state directory of [`crate::state_file`].

use std::path::PathBuf;

use gpui::App;
use nomux_desktop_model::{Hosts, SavedHost};

use crate::state_file;

/// The path of the file, `None` without a home directory.
#[must_use]
pub(crate) fn path() -> Option<PathBuf> {
    state_file::path("hosts")
}

/// The saved remote hosts. A missing or unreadable file gives none.
#[must_use]
pub(crate) fn load() -> Vec<SavedHost> {
    state_file::load(path().as_deref()).map_or_else(Vec::new, |text| Hosts::from_text(&text))
}

/// Writes the remote hosts of `hosts` on a background thread.
pub(crate) fn save(hosts: &Hosts, cx: &App) {
    state_file::save(path(), hosts.to_text(), cx);
}
