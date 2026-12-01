//! The settings file of the client: one `key = value` for each line.
//!
//! - macOS: `~/Library/Application Support/sh.nomux.desktop/settings`
//! - Linux: `$XDG_CONFIG_HOME/nomux-desktop/settings`, by default
//!   `~/.config/nomux-desktop/settings`
//!
//! The keys are `notify.needs-you`, `notify.done` and `updates.check`; the
//! values are `on` (the default) and `off`. `updates.check = off` stops the
//! check for a newer version: the app then makes no request for it. The key
//! `appearance` has `system` (the default), `light` or `dark`.
//!
//! The settings window writes the file with [`set`]: it changes one line
//! and keeps every other line.

use std::io;
use std::path::PathBuf;

use nomux_desktop_model::appearance::Appearance;
use nomux_desktop_model::notification::NotificationSettings;
use nomux_desktop_model::settings_file::with_entry;
use nomux_desktop_model::update::UpdateSettings;

fn path() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let directory = if cfg!(target_os = "macos") {
        home?.join("Library/Application Support/sh.nomux.desktop")
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|directory| directory.is_absolute())
            .or_else(|| home.map(|home| home.join(".config")))?
            .join("nomux-desktop")
    };
    Some(directory.join("settings"))
}

fn text() -> Option<String> {
    std::fs::read_to_string(path()?).ok()
}

/// The notification settings. A missing or unreadable file gives the
/// defaults: all kinds on.
pub(crate) fn notifications() -> NotificationSettings {
    text().map_or_else(NotificationSettings::default, |text| {
        NotificationSettings::from_text(&text)
    })
}

/// The update settings. A missing or unreadable file gives the defaults:
/// the check is on.
pub(crate) fn updates() -> UpdateSettings {
    text().map_or_else(UpdateSettings::default, |text| {
        UpdateSettings::from_text(&text)
    })
}

/// The appearance that the user chose. A missing or unreadable file gives
/// the system appearance.
pub(crate) fn appearance() -> Appearance {
    text().map_or_else(Appearance::default, |text| Appearance::from_text(&text))
}

/// Writes `value` for `key`. The file and its folder are made if they are
/// missing. The new text goes to a temporary file first, thus a failure
/// does not cut the old file.
pub(crate) fn set(key: &str, value: &str) -> io::Result<()> {
    let path = path().ok_or_else(|| io::Error::other("no home folder for the settings file"))?;
    let old = match std::fs::read_to_string(&path) {
        Ok(old) => old,
        Err(error) if error.kind() == io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(error),
    };
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let temporary = path.with_extension("tmp");
    std::fs::write(&temporary, with_entry(&old, key, value))?;
    std::fs::rename(temporary, path)
}
