//! The terminal tabs of the main area: which sessions are open, in which
//! sequence, and which one is active. Each tab shows one session; a session
//! is in one tab at most. Closing a tab detaches: the session continues.
//!
//! The state of the tabs is saved as text, one session for each line in the
//! sequence of the tabs, the active one with the prefix `* `. A session of a
//! remote host has its destination and a tab before its identifier.

use std::path::Path;

use crate::glyph_state::GlyphState;
use crate::hosts::{HostId, Hosts, SessionRef};

/// The open tabs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tabs {
    sessions: Vec<SessionRef>,
    active: Option<usize>,
}

/// One tab of the tab bar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TabItem {
    /// The session of the tab.
    pub session: SessionRef,
    /// The title: the name that the row of the session shows, and the host
    /// of a remote session.
    pub title: String,
    /// The glyph of the state of the session.
    pub state: GlyphState,
    /// `true` for the active tab.
    pub active: bool,
}

impl TabItem {
    /// `true` if the tab shows the working glyph: the glyph turns.
    #[must_use]
    pub fn animates(&self) -> bool {
        self.state == GlyphState::Working
    }
}

impl Tabs {
    /// The sessions of the tabs, in their sequence.
    #[must_use]
    pub fn sessions(&self) -> &[SessionRef] {
        &self.sessions
    }

    /// The session of the active tab.
    #[must_use]
    pub fn active(&self) -> Option<&SessionRef> {
        self.active.and_then(|index| self.sessions.get(index))
    }

    /// `true` if no tab is open.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.sessions.is_empty()
    }

    fn position(&self, session: &SessionRef) -> Option<usize> {
        self.sessions.iter().position(|open| open == session)
    }

    /// Shows a session, as a click on its row does: activates its tab if it
    /// has one, else the active tab shows it. Returns the session that the
    /// active tab showed before and does not show any more (a detach).
    pub fn show(&mut self, session: &SessionRef) -> Option<SessionRef> {
        if let Some(index) = self.position(session) {
            self.active = Some(index);
            return None;
        }
        match self.active {
            Some(index) => Some(std::mem::replace(
                &mut self.sessions[index],
                session.clone(),
            )),
            None => {
                self.open(session);
                None
            }
        }
    }

    /// Opens a session in a new tab after the active one and activates it.
    /// A session that has a tab is activated.
    pub fn open(&mut self, session: &SessionRef) {
        if let Some(index) = self.position(session) {
            self.active = Some(index);
            return;
        }
        let index = self.active.map_or(self.sessions.len(), |active| active + 1);
        self.sessions.insert(index, session.clone());
        self.active = Some(index);
    }

    /// Closes the active tab. The tab at its right becomes active, else the
    /// one at its left. Returns the session of the closed tab.
    pub fn close_active(&mut self) -> Option<SessionRef> {
        let index = self.active?;
        let closed = self.sessions.remove(index);
        self.active = if self.sessions.is_empty() {
            None
        } else {
            Some(index.min(self.sessions.len() - 1))
        };
        Some(closed)
    }

    /// Closes the tab of `session_id`. If it was the active tab, its right
    /// neighbour becomes active, else its left one; another active tab stays
    /// active. Returns `false` if the session has no tab.
    pub fn close(&mut self, session: &SessionRef) -> bool {
        let Some(index) = self.position(session) else {
            return false;
        };
        let active = self.active().cloned();
        if active.as_ref() == Some(session) {
            self.close_active();
            return true;
        }
        self.sessions.remove(index);
        self.active = active.and_then(|open| self.position(&open));
        true
    }

    /// Closes each tab of the host `host`. The active tab stays active if
    /// it stays open, else its next neighbour becomes active.
    pub fn close_host(&mut self, host: &HostId) {
        let active = self.active().cloned();
        let before = self.active.unwrap_or(0);
        self.sessions.retain(|session| &session.host != host);
        self.refocus(active, before);
    }

    /// Closes each tab except the one of `session_id`, which becomes
    /// active. Returns the sessions of the closed tabs, or `None` if the
    /// session has no tab.
    pub fn close_others(&mut self, session: &SessionRef) -> Option<Vec<SessionRef>> {
        self.position(session)?;
        let closed = self
            .sessions
            .iter()
            .filter(|open| *open != session)
            .cloned()
            .collect();
        self.sessions = vec![session.clone()];
        self.active = Some(0);
        Some(closed)
    }

    /// Activates the tab at `index` (0 is the first). An index after the
    /// last tab does nothing.
    pub fn activate(&mut self, index: usize) {
        if index < self.sessions.len() {
            self.active = Some(index);
        }
    }

    /// Activates the last tab.
    pub fn activate_last(&mut self) {
        self.active = self.sessions.len().checked_sub(1);
    }

    /// Activates the next tab (`step` 1) or the previous tab (`step` -1).
    /// The sequence wraps around.
    pub fn activate_next(&mut self, step: isize) {
        let (Some(active), Ok(count)) = (self.active, isize::try_from(self.sessions.len())) else {
            return;
        };
        let active = isize::try_from(active).unwrap_or(0);
        self.active = usize::try_from((active + step).rem_euclid(count)).ok();
    }

    /// Moves the active tab one place to the right (`step` 1) or to the
    /// left (`step` -1). The first and the last tab stay at the edge.
    pub fn move_active(&mut self, step: isize) {
        let Some(active) = self.active else {
            return;
        };
        let Some(target) = active
            .checked_add_signed(step)
            .filter(|target| *target < self.sessions.len())
        else {
            return;
        };
        self.sessions.swap(active, target);
        self.active = Some(target);
    }

    /// Closes the tabs of the sessions that their host does not have any
    /// more, and the tabs of a host that the client does not have. A host
    /// that sent no list of its sessions yet keeps its tabs. The active tab
    /// stays active if it stays open, else its next neighbour becomes
    /// active.
    pub fn retain_existing(&mut self, hosts: &Hosts) {
        let active = self.active().cloned();
        let before = self.active.unwrap_or(0);
        self.sessions.retain(|session| {
            hosts
                .get(&session.host)
                .is_some_and(|entry| !entry.loaded || entry.state.session(&session.id).is_some())
        });
        self.refocus(active, before);
    }

    /// Keeps `active` active if it is open, else activates the tab that is
    /// now at the place `before`, or the last one.
    fn refocus(&mut self, active: Option<SessionRef>, before: usize) {
        self.active = match active.and_then(|open| self.position(&open)) {
            Some(index) => Some(index),
            None if self.sessions.is_empty() => None,
            None => Some(before.min(self.sessions.len() - 1)),
        };
    }

    /// The items of the tab bar.
    #[must_use]
    pub fn items(&self, hosts: &Hosts, home: Option<&Path>) -> Vec<TabItem> {
        self.sessions
            .iter()
            .enumerate()
            .map(|(index, reference)| {
                let state = hosts.state(&reference.host);
                let id = &reference.id;
                let home = home.filter(|_| reference.host.is_local());
                let name = state
                    .and_then(|state| crate::sidebar::session_label(state, id, home))
                    .unwrap_or_else(|| id.clone());
                TabItem {
                    session: reference.clone(),
                    title: match &reference.host {
                        HostId::Local => name,
                        HostId::Remote(destination) => format!("{name} · {destination}"),
                    },
                    state: hosts
                        .session(reference)
                        .map_or(GlyphState::NoProcess, |session| {
                            GlyphState::of_session(session, state.and_then(|state| state.run(id)))
                        }),
                    active: self.active == Some(index),
                }
            })
            .collect()
    }

    /// The saved state: one session for each line, the active one with the
    /// prefix `* `.
    #[must_use]
    pub fn to_text(&self) -> String {
        self.sessions
            .iter()
            .enumerate()
            .map(|(index, session)| {
                if self.active == Some(index) {
                    format!("* {}\n", session.to_text())
                } else {
                    format!("{}\n", session.to_text())
                }
            })
            .collect()
    }

    /// The tabs of a saved state. A line that is not a session is ignored. A
    /// line without a destination is a session of the local host: the state
    /// files of a client without remote hosts stay valid.
    #[must_use]
    pub fn from_text(text: &str) -> Self {
        let mut tabs = Self::default();
        for line in text.lines() {
            let (active, text) = match line.strip_prefix("* ") {
                Some(text) => (true, text),
                None => (false, line),
            };
            let Some(session) = SessionRef::from_text(text.trim_matches([' ', '\r'])) else {
                continue;
            };
            if tabs.position(&session).is_some() {
                continue;
            }
            tabs.sessions.push(session);
            if active {
                tabs.active = Some(tabs.sessions.len() - 1);
            }
        }
        if tabs.active.is_none() && !tabs.sessions.is_empty() {
            tabs.active = Some(0);
        }
        tabs
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn remote(id: &str) -> SessionRef {
        SessionRef::on(HostId::remote("ada@vps").unwrap(), id)
    }

    #[test]
    fn a_state_file_without_a_host_is_a_list_of_local_sessions() {
        let tabs = Tabs::from_text("ab12\n* cd34\n");

        assert_eq!(
            tabs.sessions(),
            [SessionRef::local("ab12"), SessionRef::local("cd34")]
        );
        assert_eq!(tabs.active(), Some(&SessionRef::local("cd34")));
        assert_eq!(tabs.to_text(), "ab12\n* cd34\n");
    }

    #[test]
    fn the_same_identifier_on_two_hosts_is_two_tabs() {
        let mut tabs = Tabs::default();
        tabs.open(&SessionRef::local("ab12"));
        tabs.open(&remote("ab12"));

        assert_eq!(tabs.sessions().len(), 2);
        assert_eq!(Tabs::from_text(&tabs.to_text()), tabs);
    }

    #[test]
    fn closing_a_host_closes_only_its_tabs() {
        let mut tabs = Tabs::default();
        tabs.open(&SessionRef::local("ab12"));
        tabs.open(&remote("cd34"));
        tabs.open(&SessionRef::local("ef56"));
        tabs.activate(1);

        tabs.close_host(&HostId::remote("ada@vps").unwrap());

        assert_eq!(
            tabs.sessions(),
            [SessionRef::local("ab12"), SessionRef::local("ef56")]
        );
        assert!(tabs.active().is_some());
    }

    #[test]
    fn a_host_that_is_not_loaded_keeps_its_tabs() {
        let mut hosts = Hosts::default();
        hosts.add_remote(HostId::remote("ada@vps").unwrap());
        let mut tabs = Tabs::default();
        tabs.open(&remote("cd34"));
        tabs.open(&SessionRef::on(HostId::remote("gone@vps").unwrap(), "ef56"));

        tabs.retain_existing(&hosts);

        assert_eq!(tabs.sessions(), [remote("cd34")]);
    }
}
