//! The choice of the theme: the system, light or dark.

use crate::settings_file::entries;

/// The appearance of the window: from the system, or fixed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Appearance {
    /// Follow the system.
    #[default]
    System,
    /// Always dark.
    Dark,
    /// Always light.
    Light,
}

impl Appearance {
    /// The key in the settings file.
    pub const KEY: &'static str = "appearance";

    /// The appearance of the settings text: the last `appearance` line with
    /// `system`, `light` or `dark`. A missing key and another value give
    /// [`Appearance::System`].
    #[must_use]
    pub fn from_text(text: &str) -> Self {
        entries(text)
            .filter(|(key, _)| *key == Self::KEY)
            .filter_map(|(_, value)| Self::from_value(value))
            .last()
            .unwrap_or_default()
    }

    /// The appearance that a value of the file names.
    #[must_use]
    pub fn from_value(value: &str) -> Option<Self> {
        match value {
            "system" => Some(Self::System),
            "dark" => Some(Self::Dark),
            "light" => Some(Self::Light),
            _ => None,
        }
    }

    /// The value in the settings file.
    #[must_use]
    pub fn value(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Dark => "dark",
            Self::Light => "light",
        }
    }

    /// The appearance of a run: a fixed `self` (the option `--appearance`)
    /// wins over the `chosen` one of the settings file.
    #[must_use]
    pub fn or_chosen(self, chosen: Self) -> Self {
        if self == Self::System { chosen } else { self }
    }
}
