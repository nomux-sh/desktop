//! The choices of the user that the client saves between two runs: one
//! key for each line of the saved text.

use std::collections::BTreeSet;

/// The keys of the choices. A key is a tool name, or a name for a setup
/// with a prefix of the kind of the choice.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Choices(BTreeSet<String>);

impl Choices {
    /// The choices of a saved text. An empty line is dropped.
    #[must_use]
    pub fn from_text(text: &str) -> Self {
        Self(
            text.lines()
                .map(str::trim)
                .filter(|line| !line.is_empty())
                .map(str::to_owned)
                .collect(),
        )
    }

    /// The text to save.
    #[must_use]
    pub fn to_text(&self) -> String {
        self.0.iter().map(|key| format!("{key}\n")).collect()
    }

    pub(super) fn contains(&self, key: &str) -> bool {
        self.0.contains(key)
    }

    /// `true` if the key was not there.
    pub(super) fn insert(&mut self, key: String) -> bool {
        self.0.insert(key)
    }

    /// `true` if the key was there.
    pub(super) fn remove(&mut self, key: &str) -> bool {
        self.0.remove(key)
    }

    pub(super) fn set(&mut self, key: &str, chosen: bool) {
        if chosen {
            self.0.insert(key.to_owned());
        } else {
            self.0.remove(key);
        }
    }
}
