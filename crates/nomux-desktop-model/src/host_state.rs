//! The copy of the client of the state of a host.

use std::collections::HashMap;
use std::path::Path;

use nomux_client::{
    AgentRun, AgentTree, Applied, EventBody, HostEvent, NodeKind, ProjectWorktrees, Session,
    SessionState, Workspace, WorkspaceChange, Worktree,
};

use crate::selection::ProjectView;
use crate::tree;

/// What the client must load again from the daemon.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Reload {
    /// The list of the sessions.
    pub sessions: bool,
    /// The workspace tree.
    pub workspace: bool,
    /// The Agent run of each session.
    pub agent_tree: bool,
    /// The worktrees of each Project.
    pub worktrees: bool,
}

impl Reload {
    /// Everything.
    pub const ALL: Self = Self {
        sessions: true,
        workspace: true,
        agent_tree: true,
        worktrees: true,
    };

    /// `true` if nothing must be loaded.
    #[must_use]
    pub fn is_empty(self) -> bool {
        self == Self::default()
    }
}

/// The workspace tree, the sessions and the Agent runs of one host.
#[derive(Debug, Clone, Default)]
pub struct HostState {
    workspace: Workspace,
    sessions: Vec<Session>,
    runs: HashMap<String, AgentRun>,
    worktrees: HashMap<String, Vec<Worktree>>,
}

impl HostState {
    /// Takes the workspace tree that the daemon sent.
    pub fn set_workspace(&mut self, workspace: Workspace) {
        self.workspace = workspace;
    }

    /// Takes the list of the sessions that the daemon sent.
    pub fn set_sessions(&mut self, sessions: Vec<Session>) {
        self.sessions = sessions;
    }

    /// Takes the Agent runs that the daemon sent.
    pub fn set_agent_tree(&mut self, tree: AgentTree) {
        self.runs = tree
            .runs
            .into_iter()
            .map(|run| (run.session_id.clone(), run))
            .collect();
    }

    /// Takes the worktrees that the daemon sent. A Project that has no
    /// worktree list (not a git repository) has no entry. A bare entry and
    /// a worktree in the trash place are not kept: no session runs there
    /// and the sidebar does not show them.
    pub fn set_worktrees(&mut self, projects: Vec<ProjectWorktrees>) {
        self.worktrees = projects
            .into_iter()
            .filter(|project| project.unavailable_reason.is_none())
            .map(|project| {
                let shown = project
                    .worktrees
                    .into_iter()
                    .filter(|worktree| !worktree.is_bare && worktree.trash_id.is_none())
                    .collect();
                (project.project_id, shown)
            })
            .collect();
    }

    /// The worktrees of the Project `project_id`, the main worktree first.
    /// Empty for a Project that is not a git repository.
    #[must_use]
    pub fn worktrees_of(&self, project_id: &str) -> &[Worktree] {
        self.worktrees.get(project_id).map_or(&[], Vec::as_slice)
    }

    /// Applies one event of the host and returns what the client must load
    /// again.
    ///
    /// The event stream has no event for a new or an ended session
    /// (nomux-sh/proto#23). Thus the list of the sessions is loaded again
    /// when an Agent run of an unknown session comes and when an Agent run
    /// goes: a new session gets a run, and an ended session loses it.
    pub fn apply_event(&mut self, event: &HostEvent) -> Reload {
        match &event.body {
            EventBody::AgentRunChanged(run) => {
                let known = self.session(&run.session_id).is_some();
                self.runs.insert(run.session_id.clone(), (**run).clone());
                Reload {
                    sessions: !known,
                    worktrees: !known,
                    ..Reload::default()
                }
            }
            EventBody::AgentRunRemoved { session_id } => {
                self.runs.remove(session_id);
                Reload {
                    sessions: true,
                    worktrees: true,
                    ..Reload::default()
                }
            }
            EventBody::WorkspaceChanged { revision, change } => {
                match self.workspace.apply(*revision, change) {
                    Applied::Changed if matches!(change, WorkspaceChange::Added { .. }) => Reload {
                        worktrees: true,
                        ..Reload::default()
                    },
                    Applied::Changed | Applied::Included => Reload::default(),
                    Applied::Missed => Reload {
                        workspace: true,
                        worktrees: true,
                        ..Reload::default()
                    },
                }
            }
            EventBody::Snapshot => Reload::ALL,
            // The client does not subscribe to these events yet.
            EventBody::ExtensionEvent { .. }
            | EventBody::SessionHibernated(_)
            | EventBody::SessionWoken { .. }
            | EventBody::SessionWakeFailed { .. }
            | EventBody::SessionMemoryLimitReached { .. }
            | EventBody::Unknown => Reload::default(),
        }
    }

    /// The workspace tree.
    #[must_use]
    pub fn workspace(&self) -> &Workspace {
        &self.workspace
    }

    /// The session `id` if the client shows it: a session whose command
    /// ended or that the daemon cannot read is not shown.
    #[must_use]
    pub fn session(&self, id: &str) -> Option<&Session> {
        self.sessions
            .iter()
            .find(|session| session.id == id && is_shown(session))
    }

    /// The Agent run of the session `id`.
    #[must_use]
    pub fn run(&self, session_id: &str) -> Option<&AgentRun> {
        self.runs.get(session_id)
    }

    /// Each shown session, in the sequence of the daemon.
    pub fn shown_sessions(&self) -> impl Iterator<Item = &Session> {
        self.sessions.iter().filter(|session| is_shown(session))
    }

    /// The shown sessions of a Project, or of no Project, in the sequence of
    /// the daemon.
    pub fn sessions_of<'a>(&'a self, view: &'a ProjectView) -> impl Iterator<Item = &'a Session> {
        self.sessions.iter().filter(move |session| {
            is_shown(session) && self.project_of(session) == view.project_id()
        })
    }

    /// The node identifier of the Project that has `directory`.
    #[must_use]
    pub fn project_with_directory(&self, directory: &Path) -> Option<&str> {
        self.workspace
            .tree
            .nodes()
            .into_iter()
            .find(|node| node.directory() == Some(directory))
            .map(|node| node.id.as_str())
    }

    /// The directory of the Project `id`.
    #[must_use]
    pub fn project_directory(&self, id: &str) -> Option<&Path> {
        match &self.workspace.tree.get(id)?.kind {
            NodeKind::Project { directory } => Some(directory.as_path()),
            NodeKind::Group => None,
        }
    }

    /// The identifier of the Project of a session: the Project whose
    /// directory has the working directory, else the Project that has a
    /// worktree with it. A linked worktree can be outside the directory of
    /// its Project.
    #[must_use]
    pub fn project_of(&self, session: &Session) -> Option<&str> {
        session
            .project(&self.workspace.tree)
            .map(|node| node.id.as_str())
            .or_else(|| self.project_with_worktree_of(session))
    }

    fn project_with_worktree_of(&self, session: &Session) -> Option<&str> {
        self.worktrees
            .iter()
            .find(|(_, worktrees)| tree::owner_of_session(worktrees, session).is_some())
            .map(|(project_id, _)| project_id.as_str())
    }

    /// `true` if a shown session has no Project.
    #[must_use]
    pub fn has_unassigned_sessions(&self) -> bool {
        self.sessions_of(&ProjectView::Unassigned).next().is_some()
    }
}

/// The number of sessions in `sessions` that the client shows.
#[must_use]
pub fn shown_count(sessions: &[Session]) -> usize {
    sessions.iter().filter(|session| is_shown(session)).count()
}

fn is_shown(session: &Session) -> bool {
    !matches!(session.state, SessionState::Ended | SessionState::Damaged)
}

/// The name of a new Project for `directory`: the name of the directory.
#[must_use]
pub fn project_name(directory: &Path) -> String {
    directory.file_name().map_or_else(
        || directory.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}
