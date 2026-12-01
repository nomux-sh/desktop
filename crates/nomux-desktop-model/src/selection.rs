//! What the user selected.

use std::collections::HashSet;

use nomux_client::NodeKind;

use crate::host_state::HostState;
use crate::hosts::{HostId, Hosts};

/// What the sidebar shows: the sessions of one Project, or the sessions that
/// have no Project.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ProjectView {
    /// The Project with this node identifier.
    Project(String),
    /// The sessions whose working directory is in no Project.
    Unassigned,
}

impl ProjectView {
    /// The node identifier of the Project, `None` for [`ProjectView::Unassigned`].
    #[must_use]
    pub fn project_id(&self) -> Option<&str> {
        match self {
            Self::Project(id) => Some(id),
            Self::Unassigned => None,
        }
    }
}

/// The selected host, its selected Project, the selected session, the open
/// Groups of the rail and the closed worktrees of the sidebar.
#[derive(Debug, Clone, Default)]
pub struct Selection {
    host: HostId,
    project: Option<ProjectView>,
    session: Option<String>,
    open_groups: HashSet<(HostId, String)>,
    closed_worktrees: HashSet<(HostId, String)>,
}

impl Selection {
    /// The host whose Project the sidebar shows.
    #[must_use]
    pub fn host(&self) -> &HostId {
        &self.host
    }

    /// The Project that the sidebar shows.
    #[must_use]
    pub fn project(&self) -> Option<&ProjectView> {
        self.project.as_ref()
    }

    /// The session of the selected host that the terminal tab shows.
    #[must_use]
    pub fn session(&self) -> Option<&str> {
        self.session.as_deref()
    }

    /// `true` if the Project `view` of `host` is the selected one.
    #[must_use]
    pub fn is_project_selected(&self, host: &HostId, view: &ProjectView) -> bool {
        &self.host == host && self.project.as_ref() == Some(view)
    }

    /// `true` if the Group `group_id` of `host` is open in the rail.
    #[must_use]
    pub fn is_open(&self, host: &HostId, group_id: &str) -> bool {
        self.open_groups
            .contains(&(host.clone(), group_id.to_owned()))
    }

    /// Opens a closed Group and closes an open Group. The Groups in it keep
    /// their state.
    pub fn toggle_group(&mut self, host: &HostId, group_id: &str) {
        toggle(&mut self.open_groups, host, group_id);
    }

    /// `true` unless the user closed the worktree with this path.
    #[must_use]
    pub fn is_worktree_open(&self, host: &HostId, path: &str) -> bool {
        !self
            .closed_worktrees
            .contains(&(host.clone(), path.to_owned()))
    }

    /// Closes an open worktree and opens a closed one.
    pub fn toggle_worktree(&mut self, host: &HostId, path: &str) {
        toggle(&mut self.closed_worktrees, host, path);
    }

    /// Shows a Project in the sidebar and selects its first session.
    pub fn select_project(&mut self, host: HostId, view: ProjectView, hosts: &Hosts) {
        if self.is_project_selected(&host, &view) {
            return;
        }
        self.session = None;
        self.host = host;
        self.project = Some(view);
        self.reconcile(hosts);
    }

    /// Shows a host: its first Project with sessions, if it has one.
    pub fn select_host(&mut self, host: HostId, hosts: &Hosts) {
        self.host = host;
        self.project = None;
        self.session = None;
        self.reconcile(hosts);
    }

    /// Selects a session of the shown Project.
    pub fn select_session(&mut self, session_id: &str) {
        self.session = Some(session_id.to_owned());
    }

    /// Selects no session: the shown Project has no session in a tab.
    pub fn clear_session(&mut self) {
        self.session = None;
    }

    /// Makes the selection agree with the state of the hosts: a removed
    /// host, Project or session is not selected, and when nothing is
    /// selected, the first Project with sessions and its first session are.
    pub fn reconcile(&mut self, hosts: &Hosts) {
        let Some(state) = hosts.state(&self.host) else {
            self.host = HostId::Local;
            self.project = None;
            self.session = None;
            return self.reconcile(hosts);
        };
        if self
            .project
            .as_ref()
            .is_some_and(|view| !exists(view, state))
        {
            self.project = None;
        }
        if self.project.is_none() {
            self.project = default_project(state);
        }
        let Some(view) = &self.project else {
            self.session = None;
            return;
        };
        let session_is_shown = self.session.as_deref().is_some_and(|id| {
            state
                .session(id)
                .is_some_and(|session| state.project_of(session) == view.project_id())
        });
        if !session_is_shown {
            self.session = crate::sidebar::ordered_sessions(state, view)
                .first()
                .map(|session| session.id.clone());
        }
    }
}

fn toggle(set: &mut HashSet<(HostId, String)>, host: &HostId, name: &str) {
    let key = (host.clone(), name.to_owned());
    if !set.remove(&key) {
        set.insert(key);
    }
}

fn exists(view: &ProjectView, host: &HostState) -> bool {
    match view {
        ProjectView::Project(id) => host.workspace().tree.get(id).is_some(),
        ProjectView::Unassigned => host.has_unassigned_sessions(),
    }
}

/// The first Project that has a session, else the sessions without a
/// Project if there are some, else the first Project.
fn default_project(host: &HostState) -> Option<ProjectView> {
    let projects: Vec<ProjectView> = host
        .workspace()
        .tree
        .nodes()
        .into_iter()
        .filter(|node| matches!(node.kind, NodeKind::Project { .. }))
        .map(|node| ProjectView::Project(node.id.clone()))
        .collect();
    projects
        .iter()
        .find(|view| host.sessions_of(view).next().is_some())
        .cloned()
        .or_else(|| {
            host.has_unassigned_sessions()
                .then_some(ProjectView::Unassigned)
        })
        .or_else(|| projects.first().cloned())
}
