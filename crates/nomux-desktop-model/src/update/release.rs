//! The releases of the application and the choice of the newer one.

use crate::version::Version;

/// A file of a release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asset {
    /// The name of the file, for example `SHA256SUMS`.
    pub name: String,
    /// The address to download the file from.
    pub url: String,
}

/// A published release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    /// The version of the release.
    pub version: Version,
    /// The address of the release notes.
    pub notes_url: String,
    /// `true` for a pre-release.
    pub prerelease: bool,
    /// The files of the release.
    pub assets: Vec<Asset>,
}

impl Release {
    /// The file with `name`.
    #[must_use]
    pub fn asset(&self, name: &str) -> Option<&Asset> {
        self.assets.iter().find(|asset| asset.name == name)
    }
}

/// The name of the disk image of `version` for `architecture` (`arm64` or
/// `x86_64`), as the packaging script writes it.
#[must_use]
pub fn image_name(version: Version, architecture: &str) -> String {
    format!("nomux-{version}-macos-{architecture}.dmg")
}

/// The newest release that is newer than `running`. A pre-release counts
/// only while the major version of the running app is 0: the project has no
/// other release yet, and a pre-release is what a user of it wants.
#[must_use]
pub fn newest(releases: &[Release], running: Version) -> Option<&Release> {
    releases
        .iter()
        .filter(|release| release.version > running)
        .filter(|release| !release.prerelease || running.is_initial_development())
        .max_by_key(|release| release.version)
}
