//! What the probe of a remote host found, and the words that say what Apply
//! does. The probe writes nothing on the host: the user reads this first.

use nomux_client::{HostProbe, NomuxOnHost};

use crate::Version;
use crate::update::session_effect;

/// Where Apply puts the programs on the host.
pub const INSTALL_PLACE: &str = "~/.nomux/bin";

/// The approximate size of the programs that Apply copies.
pub const INSTALL_SIZE: &str = "about 5 MB";

/// What a host has of nomux, and what this app has.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostFinding {
    /// The nomux programs and the daemon of the host.
    pub nomux: NomuxOnHost,
    /// The version of the programs of this app: the name of their folder.
    pub app_label: String,
}

impl HostFinding {
    /// The finding of `probe` for an app with the programs `app_label`.
    #[must_use]
    pub fn new(probe: HostProbe, app_label: String) -> Self {
        Self {
            nomux: probe.nomux,
            app_label,
        }
    }

    /// `true` if the host has no nomux programs at all.
    #[must_use]
    pub fn is_absent(&self) -> bool {
        matches!(self.nomux, NomuxOnHost::Absent)
    }

    /// The version of nomux on the host: the running daemon if there is
    /// one, else the newest folder of programs. `None` for no nomux.
    #[must_use]
    pub fn installed_version(&self) -> Option<String> {
        match &self.nomux {
            NomuxOnHost::Absent => None,
            NomuxOnHost::Installed {
                daemon_version: Some(running),
                ..
            } => Some(running.clone()),
            NomuxOnHost::Installed { labels, .. } => labels
                .iter()
                .max_by_key(|label| Version::parse(label))
                .cloned(),
        }
    }

    /// The headline of the card.
    #[must_use]
    pub fn headline(&self) -> String {
        match self.installed_version() {
            None => "nomux is not on this host".to_owned(),
            Some(found) => format!(
                "nomux {found} is on this host, this app has {}",
                self.app_label
            ),
        }
    }

    /// The label of the button that does the change.
    #[must_use]
    pub fn action_label(&self) -> &'static str {
        if self.is_absent() {
            "Install nomux on this host"
        } else {
            "Update this host"
        }
    }

    /// What Apply does, and what it does to the sessions. `sessions` is the
    /// number of sessions that run on the host, `None` if it is not known.
    #[must_use]
    pub fn detail(&self, sessions: Option<usize>) -> String {
        let effect = session_effect(if self.is_absent() { Some(0) } else { sessions });
        let what = if self.is_absent() {
            format!(
                "The button copies the programs of nomux {} ({INSTALL_SIZE}) to \
                 {INSTALL_PLACE} on the host and starts the daemon there.",
                self.app_label
            )
        } else {
            format!(
                "The button copies the programs of nomux {} ({INSTALL_SIZE}) to \
                 {INSTALL_PLACE} on the host. The programs that are there stay in their own \
                 folder.",
                self.app_label
            )
        };
        format!("{what} Nothing is written on the host before you press it. {effect}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn finding(nomux: NomuxOnHost) -> HostFinding {
        HostFinding {
            nomux,
            app_label: "0.7.0".to_owned(),
        }
    }

    fn installed(labels: &[&str], daemon: Option<&str>) -> HostFinding {
        finding(NomuxOnHost::Installed {
            labels: labels.iter().map(|label| (*label).to_owned()).collect(),
            daemon_version: daemon.map(str::to_owned),
        })
    }

    #[test]
    fn a_host_without_nomux_says_so_and_offers_the_install() {
        let found = finding(NomuxOnHost::Absent);

        assert_eq!(found.headline(), "nomux is not on this host");
        assert_eq!(found.action_label(), "Install nomux on this host");
        let detail = found.detail(None);
        assert!(detail.contains("~/.nomux/bin") && detail.contains("about 5 MB"));
        assert!(detail.contains("Nothing is written on the host before you press it"));
        assert!(detail.contains("No session is running."));
    }

    #[test]
    fn an_older_host_names_both_versions_and_offers_the_update() {
        let found = installed(&["0.6.0"], None);

        assert_eq!(
            found.headline(),
            "nomux 0.6.0 is on this host, this app has 0.7.0"
        );
        assert_eq!(found.action_label(), "Update this host");
        assert!(
            found
                .detail(Some(3))
                .contains("All 3 sessions keep running.")
        );
        assert!(found.detail(None).contains("Your sessions keep running."));
    }

    #[test]
    fn the_running_daemon_names_the_version_before_the_folders() {
        assert_eq!(
            installed(&["0.5.0", "0.6.0"], Some("0.5.0")).installed_version(),
            Some("0.5.0".to_owned())
        );
        assert_eq!(
            installed(&["0.6.0", "0.10.0-abc", "0.9.0"], None).installed_version(),
            Some("0.10.0-abc".to_owned()),
            "by version, not by text"
        );
    }
}
