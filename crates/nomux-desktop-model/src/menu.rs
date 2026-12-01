//! The choices of the context menus (right click) and of the list of
//! Projects, as plain data for a view. Each choice names what the window
//! does; the window does it.

use crate::hosts::{HostId, Hosts, ProjectRef, SessionRef};

/// What a context menu belongs to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MenuTarget {
    /// A Session row of the sidebar.
    Session {
        /// The session.
        session: SessionRef,
        /// `true` if the session has an open tab.
        has_tab: bool,
    },
    /// A tab of the tab bar.
    Tab {
        /// The session of the tab.
        session: SessionRef,
        /// The number of open tabs.
        tab_count: usize,
    },
    /// A worktree row of the sidebar.
    Worktree {
        /// The host of the worktree.
        host: HostId,
        /// The path of the worktree.
        path: String,
    },
    /// The tile of a Project in the rail.
    Project(ProjectRef),
    /// The label of a remote host in the rail.
    Host(HostId),
}

/// What a choice of a menu does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MenuCommand {
    /// Opens the session in a tab.
    OpenInTab(SessionRef),
    /// Asks for a new name of the session.
    RenameSession(SessionRef),
    /// Closes the tab of the session. The session continues.
    CloseTab(SessionRef),
    /// Closes each tab except the tab of the session.
    CloseOtherTabs(SessionRef),
    /// Asks, then ends the session.
    KillSession(SessionRef),
    /// Starts a session in the directory of a worktree.
    NewSessionInWorktree {
        /// The host of the worktree.
        host: HostId,
        /// The path of the worktree on the host.
        path: String,
    },
    /// Starts a session in the directory of the Project.
    NewSessionInProject(ProjectRef),
    /// Removes the Project from the workspace tree. No file and no session
    /// changes.
    RemoveProject(ProjectRef),
    /// Asks for a new name of the remote host.
    RenameHost(HostId),
    /// Asks, then removes the remote host from the client. No session ends:
    /// the daemon of the host keeps them.
    RemoveHost(HostId),
}

/// One choice of a menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuEntry {
    /// The text of the choice.
    pub label: String,
    /// What the choice does.
    pub command: MenuCommand,
    /// `true` for a choice that ends something that the user cannot start
    /// again: the view shows it in the colour of an error.
    pub destructive: bool,
}

impl MenuEntry {
    fn new(label: &str, command: MenuCommand) -> Self {
        Self {
            label: label.to_owned(),
            command,
            destructive: false,
        }
    }

    fn destructive(label: &str, command: MenuCommand) -> Self {
        Self {
            destructive: true,
            ..Self::new(label, command)
        }
    }
}

/// The choices of the context menu of `target`.
#[must_use]
pub fn entries(target: &MenuTarget) -> Vec<MenuEntry> {
    match target {
        MenuTarget::Session { session, has_tab } => {
            let mut entries = vec![
                MenuEntry::new("Open in tab", MenuCommand::OpenInTab(session.clone())),
                MenuEntry::new("Rename...", MenuCommand::RenameSession(session.clone())),
            ];
            if *has_tab {
                entries.push(MenuEntry::new(
                    "Close tab",
                    MenuCommand::CloseTab(session.clone()),
                ));
            }
            entries.push(MenuEntry::destructive(
                "Kill session...",
                MenuCommand::KillSession(session.clone()),
            ));
            entries
        }
        MenuTarget::Tab { session, tab_count } => {
            let mut entries = vec![MenuEntry::new(
                "Close",
                MenuCommand::CloseTab(session.clone()),
            )];
            if *tab_count > 1 {
                entries.push(MenuEntry::new(
                    "Close others",
                    MenuCommand::CloseOtherTabs(session.clone()),
                ));
            }
            entries
        }
        MenuTarget::Worktree { host, path } => vec![MenuEntry::new(
            "New session",
            MenuCommand::NewSessionInWorktree {
                host: host.clone(),
                path: path.clone(),
            },
        )],
        MenuTarget::Project(project) => vec![
            MenuEntry::new(
                "New session",
                MenuCommand::NewSessionInProject(project.clone()),
            ),
            MenuEntry::new(
                "Remove from sidebar",
                MenuCommand::RemoveProject(project.clone()),
            ),
        ],
        MenuTarget::Host(host) => vec![
            MenuEntry::new("Rename host...", MenuCommand::RenameHost(host.clone())),
            MenuEntry::destructive("Remove host...", MenuCommand::RemoveHost(host.clone())),
        ],
    }
}

/// One choice for each Project of the workspace tree of each host, in the
/// sequence of the trees: the list of "New Session in Project...". The
/// choice of a remote Project names its host.
#[must_use]
pub fn project_entries(hosts: &Hosts) -> Vec<MenuEntry> {
    hosts
        .iter()
        .flat_map(|entry| {
            entry
                .state
                .workspace()
                .tree
                .nodes()
                .into_iter()
                .filter(|node| !node.is_group())
                .map(|node| {
                    let label = match &entry.id {
                        HostId::Local => node.name.clone(),
                        host => format!("{} · {}", node.name, hosts.short_name(host)),
                    };
                    let project = ProjectRef {
                        host: entry.id.clone(),
                        id: node.id.clone(),
                    };
                    MenuEntry::new(&label, MenuCommand::NewSessionInProject(project))
                })
        })
        .collect()
}

/// The question before a session ends: it names the session.
#[must_use]
pub fn kill_question(name: &str) -> String {
    format!("Kill session \"{name}\"?")
}

/// What the answer to [`kill_question`] explains.
pub const KILL_DETAIL: &str = "Its program ends. This cannot be undone.";

/// The question before a remote host is removed.
#[must_use]
pub fn remove_host_question(name: &str) -> String {
    format!("Remove the host \"{name}\"?")
}

/// What the answer to [`remove_host_question`] explains.
pub const REMOVE_HOST_DETAIL: &str = "The sessions of the host keep running. nomux only forgets \
     the host. Add it again to work with its sessions.";

/// The question before the app trusts the key of a host. It repeats the
/// fingerprint: the user compares it with the key of the host.
#[must_use]
pub fn trust_key_question(name: &str, fingerprint: &str) -> String {
    format!("Trust this key for \"{name}\"?\n{fingerprint}")
}

/// What the answer to [`trust_key_question`] explains.
pub const TRUST_KEY_DETAIL: &str = "nomux adds one line with this key to your file of known \
     hosts. It changes no other line. Only trust the key if the fingerprint is the one of the host.";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_host_menu_renames_the_host_and_removes_it_after_a_question() {
        let host = HostId::remote("ada@vps").unwrap();

        let entries = entries(&MenuTarget::Host(host.clone()));

        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].command, MenuCommand::RenameHost(host.clone()));
        assert!(!entries[0].destructive);
        assert_eq!(entries[1].command, MenuCommand::RemoveHost(host));
        assert!(entries[1].destructive);
        assert!(remove_host_question("ada@vps").contains("ada@vps"));
    }

    #[test]
    fn the_question_before_a_trust_repeats_the_fingerprint() {
        let question = trust_key_question("ada@vps", "SHA256:abc/def");

        assert!(question.contains("ada@vps") && question.contains("SHA256:abc/def"));
    }
}
