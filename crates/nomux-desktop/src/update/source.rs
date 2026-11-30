//! Where the app looks for releases, and what it says its version is.
//!
//! Three environment variables exist for a test of the update. They are
//! not set in a normal run:
//!
//! - `NOMUX_UPDATE_RUNNING_VERSION`: the version that the app compares with
//!   the releases.
//! - `NOMUX_UPDATE_RELEASES_URL`: the address of a list of releases in the
//!   format of the GitHub API. It can be `http://` or `file://`; without
//!   this variable each address must be HTTPS.

use nomux_desktop_model::Version;

/// The releases of the repository of the client, with the pre-releases.
const RELEASES_URL: &str = "https://api.github.com/repos/nomux-sh/desktop/releases?per_page=20";

/// The start of each address that a release file can have.
const DOWNLOAD_PREFIX: &str = "https://github.com/nomux-sh/desktop/releases/download/";

/// The source of the releases for one run of the app.
#[derive(Debug, Clone)]
pub(super) struct Source {
    pub(super) running: Version,
    pub(super) releases_url: String,
    /// `true` unless a test chose the address of the releases.
    pub(super) https_only: bool,
}

impl Source {
    /// The source of this run, or the reason that the version of the app
    /// cannot be read.
    pub(super) fn from_environment() -> Result<Self, String> {
        let version = std::env::var("NOMUX_UPDATE_RUNNING_VERSION")
            .unwrap_or_else(|_| env!("CARGO_PKG_VERSION").to_owned());
        let running = Version::parse(&version)
            .ok_or_else(|| format!("The version of this app is not readable: {version}"))?;
        let test_url = std::env::var("NOMUX_UPDATE_RELEASES_URL").ok();
        Ok(Self {
            running,
            https_only: test_url.is_none(),
            releases_url: test_url.unwrap_or_else(|| RELEASES_URL.to_owned()),
        })
    }

    /// `true` if the app may download from `url`: a file of a release of
    /// the repository, or any address in a test.
    pub(super) fn allows_download(&self, url: &str) -> bool {
        !self.https_only || url.starts_with(DOWNLOAD_PREFIX)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source(https_only: bool) -> Source {
        Source {
            running: Version::parse("0.1.0").expect("a version"),
            releases_url: RELEASES_URL.to_owned(),
            https_only,
        }
    }

    #[test]
    fn a_normal_run_downloads_only_files_of_the_releases_of_the_client() {
        let source = source(true);
        assert!(source.allows_download(
            "https://github.com/nomux-sh/desktop/releases/download/v0.1.1/SHA256SUMS"
        ));
        assert!(!source.allows_download("https://example.test/nomux.dmg"));
        assert!(!source.allows_download(
            "https://github.com/nomux-sh/other/releases/download/v0.1.1/SHA256SUMS"
        ));
    }

    #[test]
    fn a_test_run_downloads_from_the_address_that_it_chose() {
        assert!(source(false).allows_download("file:///tmp/nomux.dmg"));
    }
}
