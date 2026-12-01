//! The tree Project > worktree > session: which worktree holds a session.
//!
//! The daemon gives the worktrees of a Project. A session belongs to the
//! worktree whose directory contains the working directory of the session.
//! When two worktrees contain it (a worktree inside another one), the
//! deeper worktree holds the session. A session in no worktree stays
//! directly under the Project.

use std::path::Path;

use nomux_client::{Session, Worktree};

/// The sessions of a Project, placed in its worktrees.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placement<'a> {
    /// The sessions that are in no worktree.
    pub loose: Vec<&'a Session>,
    /// The sessions of each worktree, in the sequence of the worktrees.
    pub held: Vec<Vec<&'a Session>>,
}

/// The index of the worktree that holds `directory`: the worktree with the
/// longest path that contains it. `None` if no worktree contains it.
#[must_use]
pub fn owner(worktrees: &[Worktree], directory: &Path) -> Option<usize> {
    worktrees
        .iter()
        .enumerate()
        .filter(|(_, worktree)| directory.starts_with(&worktree.path))
        .max_by_key(|(_, worktree)| Path::new(&worktree.path).components().count())
        .map(|(index, _)| index)
}

/// The index of the worktree that holds `session`. The resolved working
/// directory comes first: it is the directory that the daemon knows after
/// it followed the links.
#[must_use]
pub fn owner_of_session(worktrees: &[Worktree], session: &Session) -> Option<usize> {
    [
        session.resolved_working_directory.as_deref(),
        session.working_directory.as_deref(),
    ]
    .into_iter()
    .flatten()
    .find_map(|directory| owner(worktrees, directory))
}

/// Places `sessions` in `worktrees`. Each list keeps the sequence of
/// `sessions`.
#[must_use]
pub fn place<'a>(worktrees: &[Worktree], sessions: Vec<&'a Session>) -> Placement<'a> {
    let mut placement = Placement {
        loose: Vec::new(),
        held: vec![Vec::new(); worktrees.len()],
    };
    for session in sessions {
        match owner_of_session(worktrees, session) {
            Some(index) => placement.held[index].push(session),
            None => placement.loose.push(session),
        }
    }
    placement
}
