//! The switch of the update check in the settings file.

use crate::switch_lines::switches;

/// The settings of the update.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UpdateSettings {
    /// `true` if the app checks for a newer version by itself.
    pub check: bool,
}

impl Default for UpdateSettings {
    fn default() -> Self {
        Self { check: true }
    }
}

impl UpdateSettings {
    /// The settings of a text with one `key = value` for each line. The key
    /// is `updates.check`, the values `on` and `off`.
    #[must_use]
    pub fn from_text(text: &str) -> Self {
        let mut settings = Self::default();
        for (key, value) in switches(text) {
            if key == "updates.check" {
                settings.check = value;
            }
        }
        settings
    }
}
