//! The content of the sidebar: the header, the worktree rows and one row
//! for each session of the shown Project.
//!
//! A Project with two worktrees or more shows a row for each worktree, and
//! the sessions of an open worktree below it (level 1). A Project with one
//! worktree, or none, shows its sessions at level 1 without a worktree row.

use std::path::Path;

use nomux_client::{
    AgentRun, AgentState, Session, SessionState, Sourced, StatusSource, Worktree, WorktreeFlag,
};

use crate::age::format_age;
use crate::attention::attention;
use crate::glyph_state::GlyphState;
use crate::host_state::HostState;
use crate::hosts::{HostId, Hosts, SessionRef};
use crate::notification::needs_you_text;
use crate::onboarding::agent_tool;
use crate::selection::{ProjectView, Selection};
use crate::tabs::Tabs;
use crate::tree;

/// The header and the rows of the sidebar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SidebarContent {
    /// The name of the Project, or the name of the sessions without one. The
    /// name of a remote host is before it: `build-box / api`.
    pub title: String,
    /// The number of rows that need the user.
    pub needs_you: usize,
    /// The worktree rows, in the sequence of the daemon. Empty if the
    /// Project has less than two worktrees.
    pub worktrees: Vec<WorktreeRow>,
    /// The session rows that show: the sessions that are in no worktree
    /// first, then the sessions of each open worktree, in the sequence of
    /// `worktrees`. In a worktree, the sessions that need the user come
    /// first.
    pub rows: Vec<SessionRow>,
    /// The attention list: the sessions of all Projects that need the user,
    /// are done and not seen, or work. Empty hides the section.
    pub attention: Vec<SessionRow>,
}

/// What runs in a session: the row has a different name font.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionKind {
    /// An agent tool reports its status.
    Agent,
    /// A shell or a program without a status report.
    Shell,
}

/// One worktree row: two lines, the name and the branch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorktreeRow {
    /// The host of the worktree.
    pub host: HostId,
    /// The path of the worktree: its identity.
    pub path: String,
    /// The name: the last component of the path.
    pub name: String,
    /// The branch, `None` for a detached `HEAD`.
    pub branch: Option<String>,
    /// What the row says of the changes that are not committed: "3
    /// changes", "1 change", or "changes" if the daemon gives no count.
    /// `None` if the worktree has none.
    pub changes: Option<String>,
    /// `true` if the sessions of the worktree show below the row.
    pub open: bool,
    /// The most urgent state of the sessions and their number, for the slot
    /// and the tail of a closed worktree. `None` if it is open or has no
    /// session.
    pub closed: Option<(GlyphState, usize)>,
}

impl WorktreeRow {
    /// `true` if the row shows the working glyph: the glyph turns.
    #[must_use]
    pub fn animates(&self) -> bool {
        self.closed
            .is_some_and(|(state, _)| state == GlyphState::Working)
    }
}

/// One Session row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionRow {
    /// The host of the session.
    pub host: HostId,
    /// The session identifier.
    pub session_id: String,
    /// The tree level of the row: 0 for a session that is in no worktree
    /// when worktree rows show, else 1.
    pub level: u8,
    /// The path of the worktree that holds the session.
    pub worktree: Option<String>,
    /// What runs in the session.
    pub kind: SessionKind,
    /// The glyph in the slot.
    pub state: GlyphState,
    /// The name.
    pub name: String,
    /// The secondary text, after the name.
    pub secondary: Option<String>,
    /// The most urgent state of the Child work and its number, for the tail
    /// of a row whose children are closed.
    pub children: Option<(GlyphState, usize)>,
    /// The age, at the end of the tail.
    pub age: Option<String>,
    /// `true` for the selected row.
    pub selected: bool,
    /// `true` if the session has an open tab.
    pub has_tab: bool,
    /// The program of an agent tool that runs in the session without a
    /// status report, and whose status is not set up: the row shows a
    /// hint.
    pub status_off: Option<&'static str>,
}

impl SessionRow {
    /// The session of the row, with its host.
    #[must_use]
    pub fn session_ref(&self) -> SessionRef {
        SessionRef::on(self.host.clone(), &self.session_id)
    }

    /// `true` if the row shows the working glyph: the glyph turns.
    #[must_use]
    pub fn animates(&self) -> bool {
        self.state == GlyphState::Working
            || self
                .children
                .is_some_and(|(state, _)| state == GlyphState::Working)
    }
}

/// The title of the sidebar when it shows the sessions without a Project.
pub const UNASSIGNED_TITLE: &str = "No project";

/// The sidebar of the selected Project. `None` if nothing is selected.
/// `now_ms` is the current time, for the ages, and `home` the home directory
/// of the user, which a row shows as `~`. `tabs` tells which rows have an
/// open tab.
#[must_use]
pub fn sidebar(
    hosts: &Hosts,
    selection: &Selection,
    tabs: &Tabs,
    now_ms: u64,
    home: Option<&Path>,
) -> Option<SidebarContent> {
    sidebar_with_unset_tools(hosts, selection, tabs, now_ms, home, &[])
}

/// Like [`sidebar`]. A row of a session that runs one of the programs
/// `unset_tools` without a status report has the hint `status_off`.
#[must_use]
pub fn sidebar_with_unset_tools(
    hosts: &Hosts,
    selection: &Selection,
    tabs: &Tabs,
    now_ms: u64,
    home: Option<&Path>,
    unset_tools: &[&str],
) -> Option<SidebarContent> {
    let host_id = selection.host();
    let host = hosts.state(host_id)?;
    let view = selection.project()?;
    let project = match view {
        ProjectView::Project(id) => host.workspace().tree.get(id)?.name.clone(),
        ProjectView::Unassigned => UNASSIGNED_TITLE.to_owned(),
    };
    let title = if host_id.is_local() {
        project
    } else {
        format!("{} / {project}", hosts.short_name(host_id))
    };
    let context = RowContext {
        host: host_id,
        now_ms,
        home: home.filter(|_| host_id.is_local()),
        selection,
        tabs,
        unset_tools,
    };
    let sessions = ordered_sessions(host, view);
    let needs_you = sessions
        .iter()
        .filter(|session| {
            GlyphState::of_session(session, host.run(&session.id)) == GlyphState::NeedsYou
        })
        .count();
    let worktrees = view
        .project_id()
        .map(|id| host.worktrees_of(id))
        .filter(|worktrees| worktrees.len() >= 2);
    let (worktree_rows, rows) = match worktrees {
        Some(worktrees) => tree_rows(host, worktrees, sessions, &context),
        None => (Vec::new(), flat_rows(host, &sessions, &context)),
    };
    Some(SidebarContent {
        title,
        needs_you,
        worktrees: worktree_rows,
        rows,
        attention: attention_rows(hosts, now_ms, home, tabs, unset_tools),
    })
}

fn flat_rows(host: &HostState, sessions: &[&Session], context: &RowContext<'_>) -> Vec<SessionRow> {
    sessions
        .iter()
        .map(|session| session_row(session, host.run(&session.id), context))
        .collect()
}

/// The worktree rows and the session rows of a Project with worktree rows.
fn tree_rows(
    host: &HostState,
    worktrees: &[Worktree],
    sessions: Vec<&Session>,
    context: &RowContext<'_>,
) -> (Vec<WorktreeRow>, Vec<SessionRow>) {
    let placement = tree::place(worktrees, sessions);
    let mut rows: Vec<SessionRow> = flat_rows(host, &placement.loose, context)
        .into_iter()
        .map(|row| SessionRow { level: 0, ..row })
        .collect();
    let mut worktree_rows = Vec::with_capacity(worktrees.len());
    for (worktree, held) in worktrees.iter().zip(&placement.held) {
        let open = context
            .selection
            .is_worktree_open(context.host, &worktree.path);
        let held_rows = flat_rows(host, held, context);
        worktree_rows.push(worktree_row(context.host, worktree, open, &held_rows));
        if open {
            rows.extend(held_rows.into_iter().map(|row| SessionRow {
                worktree: Some(worktree.path.clone()),
                ..row
            }));
        }
    }
    (worktree_rows, rows)
}

fn worktree_row(
    host: &HostId,
    worktree: &Worktree,
    open: bool,
    held: &[SessionRow],
) -> WorktreeRow {
    let closed = if open {
        None
    } else {
        GlyphState::most_urgent(held.iter().map(|row| row.state)).map(|state| (state, held.len()))
    };
    WorktreeRow {
        host: host.clone(),
        path: worktree.path.clone(),
        name: Path::new(&worktree.path).file_name().map_or_else(
            || worktree.path.clone(),
            |name| name.to_string_lossy().into_owned(),
        ),
        branch: worktree.branch.clone(),
        changes: changes_text(worktree),
        open,
        closed,
    }
}

/// The words for the changes of `worktree`. The count of the daemon wins:
/// 0 says nothing. Without a count, the flag of a dirty worktree says
/// "changes".
fn changes_text(worktree: &Worktree) -> Option<String> {
    match worktree.changed_files {
        Some(0) => None,
        Some(1) => Some("1 change".to_owned()),
        Some(count) => Some(format!("{count} changes")),
        None => worktree
            .flags
            .contains(&WorktreeFlag::Dirty)
            .then(|| "changes".to_owned()),
    }
}

/// The rows of the attention list, in its order. A row has the anatomy of a
/// Session row: the specification has no Project name in a row. No row is
/// selected: the selection is in the tree below.
fn attention_rows(
    hosts: &Hosts,
    now_ms: u64,
    home: Option<&Path>,
    tabs: &Tabs,
    unset_tools: &[&str],
) -> Vec<SessionRow> {
    let no_selection = Selection::default();
    attention(hosts)
        .iter()
        .filter_map(|item| {
            let host_id = &item.session.host;
            let host = hosts.state(host_id)?;
            let session = host.session(&item.session.id)?;
            let context = RowContext {
                host: host_id,
                now_ms,
                home: home.filter(|_| host_id.is_local()),
                selection: &no_selection,
                tabs,
                unset_tools,
            };
            let mut row = session_row(session, host.run(&session.id), &context);
            if !host_id.is_local() {
                row.name = format!("{} · {}", row.name, hosts.short_name(host_id));
            }
            Some(row)
        })
        .collect()
}

/// The sessions of `view` in the sequence of the rows: the sessions that
/// need the user first, the others in their sequence of creation. The
/// daemon lists the sessions by identifier, thus the start time gives the
/// sequence; a session without a start time comes last.
#[must_use]
pub fn ordered_sessions<'a>(host: &'a HostState, view: &'a ProjectView) -> Vec<&'a Session> {
    let mut sessions: Vec<&Session> = host.sessions_of(view).collect();
    sessions.sort_by_key(|session| {
        let needs_you =
            GlyphState::of_session(session, host.run(&session.id)) == GlyphState::NeedsYou;
        (!needs_you, session.started_at.unwrap_or(u64::MAX))
    });
    sessions
}

struct RowContext<'a> {
    host: &'a HostId,
    now_ms: u64,
    home: Option<&'a Path>,
    selection: &'a Selection,
    tabs: &'a Tabs,
    unset_tools: &'a [&'a str],
}

fn session_row(session: &Session, run: Option<&AgentRun>, context: &RowContext<'_>) -> SessionRow {
    let kind = if run.is_some_and(is_agent) {
        SessionKind::Agent
    } else {
        SessionKind::Shell
    };
    let reported = |field: fn(&AgentRun) -> Option<&Sourced<String>>| {
        run.and_then(field).map(|sourced| sourced.value.clone())
    };
    let name = display_name(session, run, context.home);
    let secondary = if session.state == SessionState::Dormant {
        Some("dormant · restores on open".to_owned())
    } else {
        run.and_then(needs_you_words)
            .or_else(|| {
                run.and_then(|run| {
                    run.status
                        .message
                        .as_ref()
                        .map(|message| message.value.clone())
                })
            })
            .or_else(|| match kind {
                SessionKind::Shell => Some(
                    reported(|run| run.status.tool.as_ref())
                        .unwrap_or_else(|| program_name(session)),
                ),
                SessionKind::Agent => None,
            })
    };
    let children = run.filter(|run| !run.children.is_empty()).map(|run| {
        let states = run
            .children
            .iter()
            .map(|child| GlyphState::of_status(&child.aggregate));
        let most_urgent = GlyphState::most_urgent(states).unwrap_or(GlyphState::Idle);
        (most_urgent, run.children.len())
    });
    SessionRow {
        host: context.host.clone(),
        session_id: session.id.clone(),
        level: 1,
        worktree: None,
        kind,
        state: GlyphState::of_session(session, run),
        name,
        secondary,
        children,
        age: session
            .started_at
            .map(|started_at| format_age(started_at.saturating_mul(1000), context.now_ms)),
        selected: context.selection.host() == context.host
            && context.selection.session() == Some(session.id.as_str()),
        has_tab: context
            .tabs
            .sessions()
            .contains(&SessionRef::on(context.host.clone(), &session.id)),
        status_off: match kind {
            SessionKind::Shell => unset_tool_of(session, run, context.unset_tools),
            SessionKind::Agent => None,
        },
    }
}

/// The words of a session that waits for the user, when its message is no
/// sentence: a program that reports its raw state (`waiting-for-you`) gets
/// the words of the notification, as a local session does.
fn needs_you_words(run: &AgentRun) -> Option<String> {
    let AgentState::NeedsYou(wait) = run.status.state else {
        return None;
    };
    let raw = run.status.message.as_ref().is_none_or(|message| {
        let text = message.value.as_str();
        text.chars()
            .all(|c| c.is_ascii_lowercase() || c == '-' || c == '_')
            && text.contains(['-', '_'])
    });
    raw.then(|| needs_you_text(wait).to_owned())
}

/// The program of the tool that a session without a status report runs: the
/// tool that the daemon guessed, else the program of the session. Only a
/// tool of `unset_tools` counts.
fn unset_tool_of(
    session: &Session,
    run: Option<&AgentRun>,
    unset_tools: &[&str],
) -> Option<&'static str> {
    let guessed = run.and_then(|run| run.status.tool.as_ref());
    let program = guessed.map_or_else(|| program_name(session), |tool| tool.value.clone());
    let tool = agent_tool(&program)?;
    unset_tools.contains(&tool.program).then_some(tool.program)
}

/// The name that a row shows: the title of an agent, else the name of the
/// session, else the name of its working directory, else its program.
fn display_name(session: &Session, run: Option<&AgentRun>, home: Option<&Path>) -> String {
    let title = run
        .filter(|run| is_agent(run))
        .and_then(|run| run.status.title.as_ref().or(run.status.tool.as_ref()))
        .map(|sourced| sourced.value.clone());
    title.unwrap_or_else(|| session_name(session, home))
}

/// The name that the row of the session `id` shows, for a question about
/// the session.
#[must_use]
pub fn session_label(host: &HostState, id: &str, home: Option<&Path>) -> Option<String> {
    let session = host.session(id)?;
    Some(display_name(session, host.run(id), home))
}

/// An agent reports its status. A guess from the shell or a session
/// without a source is a shell.
fn is_agent(run: &AgentRun) -> bool {
    run.details.is_some()
        || matches!(
            run.status.source,
            StatusSource::Adapter | StatusSource::ProgramStatus | StatusSource::SelfReport
        )
}

/// The name of the session, else the name of its working directory (`~` for
/// the home directory), else the file name of its program.
pub fn session_name(session: &Session, home: Option<&Path>) -> String {
    session
        .name
        .clone()
        .or_else(|| directory_name(session, home))
        .unwrap_or_else(|| program_name(session))
}

/// The last component of the working directory: `~` for the home directory
/// and `/` for the root.
fn directory_name(session: &Session, home: Option<&Path>) -> Option<String> {
    let directory = session
        .resolved_working_directory
        .as_deref()
        .or(session.working_directory.as_deref())?;
    if home == Some(directory) {
        return Some("~".to_owned());
    }
    Some(directory.file_name().map_or_else(
        || directory.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    ))
}

/// The file name of the program of the session.
fn program_name(session: &Session) -> String {
    session
        .command
        .first()
        .and_then(|program| Path::new(program).file_name())
        .map_or_else(
            || "shell".to_owned(),
            |name| name.to_string_lossy().into_owned(),
        )
}
