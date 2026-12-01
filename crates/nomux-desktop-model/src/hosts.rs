//! The hosts of the client: the local host, and the remote hosts that the
//! user added. Each host has its own state, its own link and its own
//! daemon; a lost host changes nothing in another host.

use nomux_client::Session;

use crate::connection::Link;
use crate::host_state::HostState;

/// The longest SSH destination that the client accepts.
const MAX_DESTINATION: usize = 255;

/// Which host: the local host, or a remote host. The identity of a remote
/// host is the SSH destination as the user typed it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub enum HostId {
    /// The computer of the user, with the daemon of the user.
    #[default]
    Local,
    /// A host that the client reaches through SSH.
    Remote(String),
}

impl HostId {
    /// The remote host for an SSH destination: `[user@]host`,
    /// `ssh://[user@]host[:port]` or a `Host` name of `~/.ssh/config`.
    /// `None` if the text cannot be a destination: empty, too long, with a
    /// white space or a control character, or with a leading `-`.
    #[must_use]
    pub fn remote(destination: &str) -> Option<Self> {
        let destination = destination.trim();
        let valid = !destination.is_empty()
            && destination.len() <= MAX_DESTINATION
            && !destination.starts_with('-')
            && !destination
                .chars()
                .any(|character| character.is_whitespace() || character.is_control());
        valid.then(|| Self::Remote(destination.to_owned()))
    }

    /// `true` for the local host.
    #[must_use]
    pub fn is_local(&self) -> bool {
        matches!(self, Self::Local)
    }

    /// The SSH destination of a remote host.
    #[must_use]
    pub fn destination(&self) -> Option<&str> {
        match self {
            Self::Local => None,
            Self::Remote(destination) => Some(destination),
        }
    }

    /// The name that the window shows for the host.
    #[must_use]
    pub fn name(&self) -> &str {
        match self {
            Self::Local => "This computer",
            Self::Remote(destination) => destination,
        }
    }
}

/// A session of a host: the session identifiers are unique for one host
/// only.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SessionRef {
    /// The host that has the session.
    pub host: HostId,
    /// The session identifier on that host.
    pub id: String,
}

impl SessionRef {
    /// A session of the local host.
    #[must_use]
    pub fn local(id: &str) -> Self {
        Self::on(HostId::Local, id)
    }

    /// A session of `host`.
    #[must_use]
    pub fn on(host: HostId, id: &str) -> Self {
        Self {
            host,
            id: id.to_owned(),
        }
    }

    /// The text of the reference: the identifier for the local host, else
    /// the destination, a tab and the identifier. The state file of the tabs
    /// and the tag of a notification use it.
    #[must_use]
    pub fn to_text(&self) -> String {
        match &self.host {
            HostId::Local => self.id.clone(),
            HostId::Remote(destination) => format!("{destination}\t{}", self.id),
        }
    }

    /// The reference of `text`. `None` for a text that is not one: an
    /// identifier has only letters and digits.
    #[must_use]
    pub fn from_text(text: &str) -> Option<Self> {
        let (host, id) = match text.split_once('\t') {
            Some((destination, id)) => (HostId::remote(destination)?, id),
            None => (HostId::Local, text),
        };
        let valid = !id.is_empty()
            && id
                .chars()
                .all(|character| character.is_ascii_alphanumeric());
        valid.then(|| Self::on(host, id))
    }
}

/// A Project of a host.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ProjectRef {
    /// The host that has the Project.
    pub host: HostId,
    /// The node identifier of the Project.
    pub id: String,
}

/// One host, with what the client knows of it.
#[derive(Debug, Clone)]
pub struct HostEntry {
    /// Which host.
    pub id: HostId,
    /// The workspace tree, the sessions and the Agent runs of the host.
    pub state: HostState,
    /// Whether the connection to the daemon of the host is up.
    pub link: Link,
    /// The version of a running daemon that is too old, until the user
    /// replaces it.
    pub outdated_daemon: Option<String>,
    /// `true` after the first list of the sessions of the host.
    pub loaded: bool,
}

impl HostEntry {
    fn new(id: HostId, link: Link) -> Self {
        Self {
            id,
            state: HostState::default(),
            link,
            outdated_daemon: None,
            loaded: false,
        }
    }
}

/// The hosts of the client. The local host is first and cannot be removed.
#[derive(Debug, Clone)]
pub struct Hosts {
    entries: Vec<HostEntry>,
}

impl Default for Hosts {
    fn default() -> Self {
        Self {
            entries: vec![HostEntry::new(HostId::Local, Link::Up)],
        }
    }
}

impl Hosts {
    /// Adds a remote host, connecting. `false` if the client has the host.
    pub fn add_remote(&mut self, id: HostId) -> bool {
        if id.is_local() || self.get(&id).is_some() {
            return false;
        }
        self.entries.push(HostEntry::new(id, Link::Connecting));
        true
    }

    /// Removes a remote host. `false` for the local host and for a host
    /// that the client does not have.
    pub fn remove(&mut self, id: &HostId) -> bool {
        if id.is_local() {
            return false;
        }
        let before = self.entries.len();
        self.entries.retain(|entry| &entry.id != id);
        self.entries.len() != before
    }

    /// The host `id`.
    #[must_use]
    pub fn get(&self, id: &HostId) -> Option<&HostEntry> {
        self.entries.iter().find(|entry| &entry.id == id)
    }

    /// The host `id`, to change it.
    pub fn get_mut(&mut self, id: &HostId) -> Option<&mut HostEntry> {
        self.entries.iter_mut().find(|entry| &entry.id == id)
    }

    /// The state of the host `id`.
    #[must_use]
    pub fn state(&self, id: &HostId) -> Option<&HostState> {
        self.get(id).map(|entry| &entry.state)
    }

    /// The local host.
    #[must_use]
    pub fn local(&self) -> &HostEntry {
        &self.entries[0]
    }

    /// Each host: the local host first, then the remote hosts in the
    /// sequence in which the user added them.
    pub fn iter(&self) -> impl Iterator<Item = &HostEntry> {
        self.entries.iter()
    }

    /// `true` if the user added a remote host: the window then names the
    /// host of each Project.
    #[must_use]
    pub fn has_remote(&self) -> bool {
        self.entries.len() > 1
    }

    /// The remote hosts as the text of the state file: one destination for
    /// each line, in the sequence in which the user added them. No secret is
    /// in it.
    #[must_use]
    pub fn to_text(&self) -> String {
        self.iter()
            .filter_map(|entry| entry.id.destination())
            .map(|destination| format!("{destination}\n"))
            .collect()
    }

    /// The remote hosts of the text of the state file, without a line that
    /// is not a destination and without a host that is there twice.
    #[must_use]
    pub fn from_text(text: &str) -> Vec<HostId> {
        let mut hosts: Vec<HostId> = Vec::new();
        for id in text.lines().filter_map(HostId::remote) {
            if !hosts.contains(&id) {
                hosts.push(id);
            }
        }
        hosts
    }

    /// The session that `reference` names, if the client shows it.
    #[must_use]
    pub fn session(&self, reference: &SessionRef) -> Option<&Session> {
        self.state(&reference.host)?.session(&reference.id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn remote(destination: &str) -> HostId {
        HostId::remote(destination).expect("a valid destination")
    }

    #[test]
    fn a_destination_is_what_ssh_takes_without_a_space_or_an_option() {
        assert_eq!(
            remote(" deploy@vps:22 ").destination(),
            Some("deploy@vps:22")
        );
        assert!(HostId::remote("ssh://ada@host:2222").is_some());

        for text in [
            "",
            "  ",
            "two words",
            "-oProxyCommand=x",
            "a\tb",
            "line\nbreak",
        ] {
            assert_eq!(HostId::remote(text), None, "{text:?}");
        }
    }

    #[test]
    fn a_reference_keeps_its_host_through_its_text() {
        let local = SessionRef::local("ab12");
        let remote = SessionRef::on(remote("ada@vps"), "cd34");

        assert_eq!(local.to_text(), "ab12");
        assert_eq!(SessionRef::from_text(&local.to_text()), Some(local));
        assert_eq!(SessionRef::from_text(&remote.to_text()), Some(remote));
        assert_eq!(SessionRef::from_text("not valid!"), None);
        assert_eq!(SessionRef::from_text("a b\tcd34"), None);
    }

    #[test]
    fn the_saved_hosts_are_the_destinations_and_nothing_else() {
        let mut hosts = Hosts::default();
        hosts.add_remote(remote("ada@vps"));
        hosts.add_remote(remote("ssh://build:2222"));

        let text = hosts.to_text();

        assert_eq!(text, "ada@vps\nssh://build:2222\n");
        assert_eq!(
            Hosts::from_text(&format!("{text}ada@vps\n-bad\n\n")),
            [remote("ada@vps"), remote("ssh://build:2222")]
        );
    }

    #[test]
    fn the_local_host_is_first_and_stays() {
        let mut hosts = Hosts::default();
        assert!(!hosts.has_remote());

        assert!(hosts.add_remote(remote("ada@vps")));
        assert!(!hosts.add_remote(remote("ada@vps")));
        assert!(!hosts.add_remote(HostId::Local));
        assert!(hosts.has_remote());
        assert!(hosts.local().id.is_local());

        assert!(!hosts.remove(&HostId::Local));
        assert!(hosts.remove(&remote("ada@vps")));
        assert!(!hosts.has_remote());
    }
}
