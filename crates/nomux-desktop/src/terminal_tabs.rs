//! The terminal tabs of the window: the [`Tabs`] of the model, one
//! [`TerminalTab`] for each open session, the tab bar, and the state file.
//!
//! Only the active tab is visible. A hidden tab keeps its attach: the
//! connection thread feeds its terminal, and the tab asks for no frame.
//! Closing a tab drops its [`TerminalTab`], which detaches; the session
//! continues.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use gpui::{App, AppContext, Context, Entity, Focusable, Window};
use nomux_desktop_model::connection::Link;
use nomux_desktop_model::{HostId, Hosts, SessionRef, Tabs};
use nomux_desktop_theme::DesktopTheme;
use nomux_sidebar::ContextHandler;

use crate::connections::Connections;
use crate::host_connection::HostConnection;
use crate::measure::Measurement;
use crate::tab_bar::{TabBarView, TabHandler};
use crate::tab_state;
use crate::terminal_tab::TerminalTab;
use crate::workbench::Workbench;

pub(crate) struct TerminalTabs {
    tabs: Tabs,
    /// The tabs of the state file, until the first list of the sessions.
    restored: Option<Tabs>,
    /// The tabs at the last save of the state file.
    saved: Tabs,
    terminals: HashMap<SessionRef, Entity<TerminalTab>>,
    bar: Entity<TabBarView>,
    state_path: Option<PathBuf>,
    measurement: Option<Measurement>,
    /// The session that had the focus after the last sync.
    focused: Option<SessionRef>,
}

impl TerminalTabs {
    pub(crate) fn new(
        theme: DesktopTheme,
        measurement: Option<Measurement>,
        handlers: (TabHandler, TabHandler, ContextHandler),
        cx: &mut Context<Workbench>,
    ) -> Self {
        let state_path = tab_state::path();
        let restored = tab_state::load(state_path.as_deref());
        Self {
            tabs: Tabs::default(),
            saved: restored.clone(),
            restored: Some(restored),
            terminals: HashMap::new(),
            bar: cx.new(|_| TabBarView::new(theme, handlers)),
            state_path,
            measurement,
            focused: None,
        }
    }

    pub(crate) fn tabs(&self) -> &Tabs {
        &self.tabs
    }

    pub(crate) fn tabs_mut(&mut self) -> &mut Tabs {
        &mut self.tabs
    }

    pub(crate) fn bar(&self) -> &Entity<TabBarView> {
        &self.bar
    }

    /// The terminal of the active tab.
    pub(crate) fn active_terminal(&self) -> Option<&Entity<TerminalTab>> {
        self.terminals.get(self.tabs.active()?)
    }

    /// Opens the tabs of the state file whose sessions the host has, one
    /// time, at the first list of the sessions. Returns `false` if there was
    /// nothing to open.
    pub(crate) fn restore(&mut self, hosts: &Hosts) -> bool {
        let Some(mut restored) = self.restored.take() else {
            return !self.tabs.is_empty();
        };
        restored.retain_existing(hosts);
        self.tabs = restored;
        !self.tabs.is_empty()
    }

    /// Makes the terminals, the tab bar and the state file agree with the
    /// tabs, and gives the focus to a newly active tab.
    pub(crate) fn sync(
        &mut self,
        hosts: &Hosts,
        connections: &Connections,
        home: Option<&Path>,
        theme: DesktopTheme,
        window: &mut Window,
        cx: &mut Context<Workbench>,
    ) {
        if self.restored.is_none() {
            self.tabs.retain_existing(hosts);
        }
        let open = self.tabs.sessions().to_vec();
        self.terminals.retain(|session, _| open.contains(session));
        for session in &open {
            if self.terminals.contains_key(session) {
                continue;
            }
            let Some(connection) = connections.get(&session.host) else {
                continue;
            };
            let terminal = self.new_terminal(session, connection, theme, window, cx);
            if let Some(entry) = hosts.get(&session.host) {
                terminal.update(cx, |terminal, cx| terminal.set_link(&entry.link, cx));
            }
            self.terminals.insert(session.clone(), terminal);
        }
        let active = self.tabs.active().cloned();
        let size = self
            .active_terminal()
            .and_then(|terminal| terminal.read(cx).grid_size());
        for (session, terminal) in &self.terminals {
            let visible = active.as_ref() == Some(session);
            terminal.update(cx, |terminal, cx| {
                terminal.set_visible(visible, window, cx);
                if let (false, Some(size)) = (visible, size) {
                    terminal.ensure_attached(size, cx);
                }
            });
        }
        if active != self.focused {
            if let Some(terminal) = self.active_terminal() {
                window.focus(&terminal.focus_handle(cx), cx);
            }
            self.focused = active;
        }
        let items = self.tabs.items(hosts, home);
        self.bar.update(cx, |bar, cx| bar.set_items(items, cx));
        if self.restored.is_none() && self.tabs != self.saved {
            self.saved = self.tabs.clone();
            tab_state::save(self.state_path.clone(), &self.tabs, cx);
        }
    }

    fn new_terminal(
        &self,
        session: &SessionRef,
        connection: &HostConnection,
        theme: DesktopTheme,
        window: &mut Window,
        cx: &mut Context<Workbench>,
    ) -> Entity<TerminalTab> {
        let connection = connection.clone();
        let measurement = self.measurement.clone();
        let id = session.id.clone();
        cx.new(|cx| TerminalTab::new(id, connection, &theme, measurement, window, cx))
    }

    pub(crate) fn set_theme(&self, theme: DesktopTheme, cx: &mut App) {
        self.bar.update(cx, |bar, cx| bar.set_theme(theme, cx));
        for terminal in self.terminals.values() {
            terminal.update(cx, |terminal, cx| terminal.set_theme(&theme, cx));
        }
    }

    /// Tells each terminal of `host` whether the connection to its daemon
    /// is up. The terminals of other hosts keep their attach.
    pub(crate) fn set_link(&self, host: &HostId, link: &Link, cx: &mut App) {
        for (session, terminal) in &self.terminals {
            if &session.host == host {
                terminal.update(cx, |terminal, cx| terminal.set_link(link, cx));
            }
        }
    }

    pub(crate) fn motion_changed(&self, window: &mut Window, cx: &mut App) {
        for terminal in self.terminals.values() {
            terminal.update(cx, |terminal, cx| terminal.motion_changed(window, cx));
        }
    }
}
