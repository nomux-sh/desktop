//! The files of the client in its state directory, read at the start and
//! written after each change: the open tabs and the remote hosts.
//!
//! - macOS: `~/Library/Application Support/sh.nomux.desktop/<name>`
//! - Linux: `$XDG_STATE_HOME/nomux-desktop/<name>`, by default
//!   `~/.local/state/nomux-desktop/<name>`

use std::path::{Path, PathBuf};

use gpui::App;

/// The path of the file `name`, `None` without a home directory.
#[must_use]
pub(crate) fn path(name: &str) -> Option<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let directory = if cfg!(target_os = "macos") {
        home?.join("Library/Application Support/sh.nomux.desktop")
    } else {
        std::env::var_os("XDG_STATE_HOME")
            .map(PathBuf::from)
            .filter(|directory| directory.is_absolute())
            .or_else(|| home.map(|home| home.join(".local/state")))?
            .join("nomux-desktop")
    };
    Some(directory.join(name))
}

/// The text of the file. A missing or unreadable file gives `None`.
#[must_use]
pub(crate) fn load(path: Option<&Path>) -> Option<String> {
    std::fs::read_to_string(path?).ok()
}

/// Writes `text` on a background thread. A failure is printed: the state of
/// this run is not lost, only the next start shows less.
pub(crate) fn save(path: Option<PathBuf>, text: String, cx: &App) {
    let Some(path) = path else {
        return;
    };
    cx.background_executor()
        .spawn(async move {
            let written = path
                .parent()
                .map_or(Ok(()), std::fs::create_dir_all)
                .and_then(|()| std::fs::write(&path, text));
            if let Err(error) = written {
                eprintln!("nomux-desktop: cannot write {}: {error}", path.display());
            }
        })
        .detach();
}
