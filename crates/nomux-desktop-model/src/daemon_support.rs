//! Which daemons the client can work with.

use crate::version::Version;

/// The oldest daemon that has the workspace request, which the client sends
/// first. The release 0.5.0 of nomux added it.
pub const MINIMUM_DAEMON_VERSION: &str = "0.5.0";

/// What the version of the running daemon means for the client.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum DaemonSupport {
    /// The client can work with the daemon, or does not know its version.
    #[default]
    Supported,
    /// The daemon lacks a request that the client needs.
    Outdated {
        /// The version of the running daemon.
        running: String,
    },
}

/// The support of the daemon with the product version `running`. A version
/// that is not `major.minor.patch` (a suffix after `-` or `+` is ignored)
/// is supported: the client does not stop for a version that it cannot
/// read.
#[must_use]
pub fn daemon_support(running: &str) -> DaemonSupport {
    match (
        Version::parse(running),
        Version::parse(MINIMUM_DAEMON_VERSION),
    ) {
        (Some(running_version), Some(minimum)) if running_version < minimum => {
            DaemonSupport::Outdated {
                running: running.trim().trim_start_matches('v').to_owned(),
            }
        }
        _ => DaemonSupport::Supported,
    }
}
