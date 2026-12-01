//! The root view of the window: the rail, the sidebar and the main area.
//! It routes the updates of the host to the model and the clicks to the
//! selection, and gives each view its new content. The model, the views
//! and the terminal have their own types. `commands` has what the context
//! menus, the menu bar and the dialogs ask for.

mod commands;
mod settings_window;

use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, AnyView, AppContext, Context, Div, Entity, FocusHandle, Focusable,
    InteractiveElement, IntoElement, ParentElement, Pixels, Point, Render,
    StatefulInteractiveElement, StyleRefinement, Styled, Subscription, SystemNotification, Task,
    Window, WindowAppearance, div,
};
use nomux_client::{EventBody, HostEvent};
use nomux_desktop_model::appearance::Appearance;
use nomux_desktop_model::attention::{attention, next_needing_you};
use nomux_desktop_model::connection::Link;
use nomux_desktop_model::menu::{MenuCommand, MenuEntry, MenuTarget};
use nomux_desktop_model::motion::{MotionContext, working_step};
use nomux_desktop_model::notification::{Notifier, Viewing};
use nomux_desktop_model::rail::TileTarget;
use nomux_desktop_model::sidebar::sidebar_with_unset_tools;
use nomux_desktop_model::{
    HostEntry, HostId, HostKeyProblem, Hosts, ProjectView, Reload, Selection, SessionRef, rail,
};
use nomux_desktop_theme::{ColorToken, DesktopTheme, DurationToken, LengthToken, TextStyle};
use nomux_sidebar::{ClickHandler, ContextHandler, RailHandlers, RailView, SidebarView};
use tokio::sync::mpsc::UnboundedReceiver;

use crate::add_host_dialog::AddHostDialog;
use crate::card;
use crate::connections::Connections;
use crate::host_connection::{HostConnection, HostRequest, HostUpdate};
use crate::host_key_card;
use crate::host_list;
use crate::measure::Measurement;
use crate::onboarding::{Changed as OnboardingChanged, Setup};
use crate::rename_dialog::RenameDialog;
use crate::tab_bar::TabHandler;
use crate::terminal_tab::TerminalTab;
use crate::terminal_tabs::TerminalTabs;
use crate::update::UpdateNotice;
use crate::{
    About, ActivateLastTab, ActivateTab1, ActivateTab2, ActivateTab3, ActivateTab4, ActivateTab5,
    ActivateTab6, ActivateTab7, ActivateTab8, AddHost, AddProject, CheckForUpdates, CloseTab,
    JumpToAttention, Minimize, MoveTabLeft, MoveTabRight, NewSession, NewSessionInProject, NextTab,
    OpenSettings, PreviousTab, SetUpAgentStatus, ToggleSidebar, Zoom, about,
};
use crate::{settings, title_bar};

/// The key context of the window, for the key bindings of the tabs.
pub(crate) const KEY_CONTEXT: &str = "Workbench";

/// The interval of the check of the ages in the sidebar: the shortest age
/// step is one minute.
const AGE_INTERVAL: Duration = Duration::from_secs(60);

/// What the main area shows: the root view renders again only when it
/// changes.
#[derive(Debug, Clone, PartialEq, Eq)]
struct MainArea {
    tab: Option<SessionRef>,
    message: String,
    /// The host that cannot show its sessions, if there is one.
    problem: Option<HostProblem>,
}

/// Why a host cannot show its sessions: its daemon is too old, or its link
/// is not up.
#[derive(Debug, Clone, PartialEq, Eq)]
struct HostProblem {
    host: HostId,
    /// The version of a running daemon that is too old.
    outdated_daemon: Option<String>,
    link: Link,
}

impl HostProblem {
    fn of(entry: &HostEntry) -> Option<Self> {
        (entry.link != Link::Up || entry.outdated_daemon.is_some()).then(|| Self {
            host: entry.id.clone(),
            outdated_daemon: entry.outdated_daemon.clone(),
            link: entry.link.clone(),
        })
    }
}

/// A context menu that the window shows.
struct OpenMenu {
    /// The place of its top left corner, in the window.
    position: Point<Pixels>,
    entries: Vec<MenuEntry>,
}

/// The root view.
pub struct Workbench {
    theme: DesktopTheme,
    /// The appearance of this run: the option `--appearance`, or else the
    /// choice in the settings file.
    appearance: Appearance,
    /// The option `--appearance`; [`Appearance::System`] if it is not set.
    fixed_appearance: Appearance,
    hosts: Hosts,
    selection: Selection,
    connections: Connections,
    /// The task that reads the updates of each remote host.
    host_tasks: HashMap<HostId, Task<()>>,
    notifiers: HashMap<HostId, Notifier>,
    rail: Entity<RailView>,
    sidebar: Entity<SidebarView>,
    onboarding: Entity<Setup>,
    tabs: TerminalTabs,
    /// `true` while the window shows the title bar line of a transparent
    /// title bar.
    title_bar_shown: bool,
    /// `true` after the first list of the sessions.
    loaded: bool,
    main_area: Option<MainArea>,
    /// The clock of the working glyphs: runs only while one is visible.
    clock: Option<Task<()>>,
    /// The session that the user created; it opens in a new tab when the
    /// list of the sessions has it.
    created_session: Option<SessionRef>,
    failure: Option<String>,
    home: Option<PathBuf>,
    sidebar_visible: bool,
    /// The focus of the window when no terminal has it: the menu bar and
    /// the key bindings need a focused element that handles their actions.
    focus: FocusHandle,
    context_menu: Option<OpenMenu>,
    on_choose: ClickHandler<MenuCommand>,
    on_dismiss: ClickHandler<()>,
    rename: Option<Entity<RenameDialog>>,
    add_host: Option<Entity<AddHostDialog>>,
    update_notice: Entity<UpdateNotice>,
    settings_window: Option<settings_window::OpenSettingsWindow>,
    measurement: Option<Measurement>,
    _tasks: Vec<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl Workbench {
    /// The root view, with a connection that started.
    pub fn new(
        connection: HostConnection,
        mut updates: UnboundedReceiver<HostUpdate>,
        appearance: Appearance,
        measurement: Option<Measurement>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let fixed_appearance = appearance;
        let appearance = fixed_appearance.or_chosen(settings::appearance());
        let updates_task = cx.spawn_in(window, async move |workbench, cx| {
            while let Some(update) = updates.recv().await {
                let applied = workbench.update_in(cx, |workbench, window, cx| {
                    workbench.apply(&HostId::Local, update, window, cx);
                });
                if applied.is_err() {
                    return;
                }
            }
        });
        let ages_task = cx.spawn_in(window, async move |workbench, cx| {
            loop {
                cx.background_executor().timer(AGE_INTERVAL).await;
                if workbench
                    .update_in(cx, |workbench, window, cx| workbench.refresh(window, cx))
                    .is_err()
                {
                    return;
                }
            }
        });
        let onboarding = cx.new(|cx| Setup::new(theme_of(appearance, window), cx));
        let subscriptions = vec![
            cx.subscribe_in(
                &onboarding,
                window,
                |workbench, _, event: &OnboardingChanged, window, cx| {
                    workbench.onboarding_changed(event, window, cx);
                },
            ),
            cx.observe_window_appearance(window, |workbench, window, cx| {
                workbench.follow_appearance(window, cx);
            }),
            cx.observe_window_visibility(window, |workbench, _, window, cx| {
                workbench.sync_clock(window, cx);
            }),
            cx.observe_window_bounds(window, |workbench, window, cx| {
                workbench.follow_title_bar(window, cx);
            }),
        ];
        Self::open_session_on_notification_click(window, cx);
        let theme = DesktopTheme::for_appearance(is_dark(appearance, window.appearance()));
        let on_tile: ClickHandler<TileTarget> = Self::handler(cx, Self::click_tile);
        let on_row: ClickHandler<SessionRef> =
            Self::handler(cx, |workbench, session: &SessionRef, window, cx| {
                workbench.click_session(session, window, cx);
            });
        let on_worktree: ClickHandler<String> =
            Self::handler(cx, |workbench, path: &String, window, cx| {
                let host = workbench.selection.host().clone();
                workbench.selection.toggle_worktree(&host, path);
                workbench.refresh(window, cx);
            });
        let on_new: ClickHandler<()> =
            Self::handler(cx, |workbench, (): &(), _, _| workbench.new_session());
        let on_context: ContextHandler = Self::handler(
            cx,
            |workbench, (target, position): &(MenuTarget, Point<Pixels>), _, cx| {
                workbench.open_context_menu(target, *position, cx);
            },
        );
        let on_add: ClickHandler<()> = Self::handler(cx, |workbench, (): &(), window, cx| {
            workbench.choose_project_folder(window, cx);
        });
        let on_status_off: ClickHandler<String> =
            Self::handler(cx, |workbench, program: &String, window, cx| {
                workbench
                    .onboarding
                    .update(cx, |onboarding, cx| onboarding.open(program, window, cx));
            });
        let on_choose: ClickHandler<MenuCommand> =
            Self::handler(cx, |workbench, command: &MenuCommand, window, cx| {
                workbench.run_command(command.clone(), window, cx);
            });
        let on_dismiss: ClickHandler<()> = Self::handler(cx, |workbench, (): &(), _, cx| {
            workbench.close_context_menu(cx)
        });
        let on_activate: TabHandler = Self::tab_handler(cx, |workbench, session, window, cx| {
            workbench.tabs.tabs_mut().show(session);
            workbench.follow_active_tab(window, cx);
        });
        let on_close: TabHandler = Self::tab_handler(cx, |workbench, session, window, cx| {
            workbench.tabs.tabs_mut().close(session);
            workbench.follow_active_tab(window, cx);
        });
        let tabs = TerminalTabs::new(
            theme,
            measurement.clone(),
            (on_activate, on_close, on_context.clone()),
            cx,
        );
        let title_bar_shown = title_bar::shown(window);
        let header_start = title_bar_shown.then(|| title_bar::header_start(&theme));
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let update_notice = cx.new(|cx| UpdateNotice::new(theme, connection.clone(), cx));
        let mut connections = Connections::default();
        connections.insert(HostId::Local, connection);
        let mut workbench = Self {
            theme,
            appearance,
            fixed_appearance,
            hosts: Hosts::default(),
            selection: Selection::default(),
            connections,
            host_tasks: HashMap::new(),
            notifiers: HashMap::new(),
            rail: cx.new(|_| {
                let handlers = RailHandlers {
                    on_click: on_tile,
                    on_add,
                    on_context: on_context.clone(),
                };
                RailView::new(theme, handlers)
            }),
            sidebar: cx.new(|cx| {
                let mut sidebar = SidebarView::new(theme, on_row, on_new, on_context)
                    .with_status_off(on_status_off)
                    .on_worktree(on_worktree);
                sidebar.set_header_start(header_start, cx);
                sidebar
            }),
            onboarding,
            tabs,
            title_bar_shown,
            loaded: false,
            main_area: None,
            clock: None,
            created_session: None,
            failure: None,
            home: std::env::var_os("HOME").map(PathBuf::from),
            sidebar_visible: true,
            focus,
            context_menu: None,
            on_choose,
            on_dismiss,
            rename: None,
            add_host: None,
            update_notice,
            settings_window: None,
            measurement,
            _tasks: vec![updates_task, ages_task],
            _subscriptions: subscriptions,
        };
        for saved in host_list::load() {
            let name = saved.name.unwrap_or_default();
            if workbench.start_remote(saved.id.clone(), window, cx) {
                workbench.hosts.rename(&saved.id, &name);
            }
        }
        workbench
    }

    /// Adds a remote host that the client has not, and starts its
    /// connection. Returns `false` if the client has it already.
    fn start_remote(&mut self, host: HostId, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(destination) = host.destination().map(str::to_owned) else {
            return false;
        };
        if !self.hosts.add_remote(host.clone()) {
            return false;
        }
        let (connection, mut updates) = match HostConnection::start_remote(&destination) {
            Ok(started) => started,
            Err(error) => {
                self.hosts.remove(&host);
                self.report_failure(format!("{destination}: {error}"), window, cx);
                return false;
            }
        };
        let id = host.clone();
        let task = cx.spawn_in(window, async move |workbench, cx| {
            while let Some(update) = updates.recv().await {
                let applied = workbench.update_in(cx, |workbench, window, cx| {
                    workbench.apply(&id, update, window, cx);
                });
                if applied.is_err() {
                    return;
                }
            }
        });
        self.connections.insert(host.clone(), connection);
        self.host_tasks.insert(host, task);
        true
    }

    /// Forgets a remote host: its tabs close, its connection ends and the
    /// list of hosts changes. No session ends: the daemon of the host keeps
    /// them.
    pub(super) fn remove_host(
        &mut self,
        host: &HostId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.hosts.remove(host) {
            return;
        }
        self.tabs.tabs_mut().close_host(host);
        self.connections.remove(host);
        self.host_tasks.remove(host);
        self.notifiers.remove(host);
        host_list::save(&self.hosts, cx);
        self.selection.reconcile(&self.hosts);
        self.follow_active_tab(window, cx);
    }

    /// The setup of an agent tool changed: the rows show their hints again,
    /// and a closed dialog gives the focus back.
    fn onboarding_changed(
        &mut self,
        event: &OnboardingChanged,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.refresh(window, cx);
        if event.worktrees_changed {
            self.connections.send(
                &HostId::Local,
                HostRequest::Load(Reload {
                    worktrees: true,
                    ..Reload::default()
                }),
            );
        }
        if event.dialog_closed {
            let focus = self
                .tabs
                .active_terminal()
                .map_or_else(|| self.focus.clone(), |terminal| terminal.focus_handle(cx));
            window.focus(&focus, cx);
        }
    }

    /// The menu item: opens the setup of the first tool whose status is not
    /// set up.
    fn set_up_agent_status(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let first = self.onboarding.read(cx).unset_programs().first().copied();
        if let Some(program) = first {
            self.onboarding
                .update(cx, |onboarding, cx| onboarding.open(program, window, cx));
        }
    }

    /// Shows or hides the title bar line: full screen hides the window
    /// buttons.
    fn follow_title_bar(&mut self, window: &Window, cx: &mut Context<Self>) {
        let shown = title_bar::shown(window);
        if shown == self.title_bar_shown {
            return;
        }
        self.title_bar_shown = shown;
        let start = shown.then(|| title_bar::header_start(&self.theme));
        self.sidebar
            .update(cx, |sidebar, cx| sidebar.set_header_start(start, cx));
        cx.notify();
    }

    /// The sidebar view.
    #[must_use]
    pub fn sidebar(&self) -> &Entity<SidebarView> {
        &self.sidebar
    }

    /// The system setting of reduced motion changed.
    pub fn motion_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sync_clock(window, cx);
        self.tabs.motion_changed(window, cx);
    }

    /// The saved list of hosts changed: write it.
    pub(super) fn save_hosts(&self, cx: &mut Context<Self>) {
        host_list::save(&self.hosts, cx);
    }

    /// The number of open tabs.
    #[must_use]
    pub fn tab_count(&self) -> usize {
        self.tabs.tabs().sessions().len()
    }

    /// Activates the tab at `index` (0 is the first).
    pub fn activate_tab(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.tabs.tabs_mut().activate(index);
        self.follow_active_tab(window, cx);
    }

    /// The sidebar shows the Project of the active tab and selects its row.
    fn follow_active_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(session) = self.tabs.tabs().active().cloned() {
            self.select_session_of_host(&session);
        }
        self.refresh(window, cx);
    }

    /// Selects the row of the active tab if the sidebar shows its Project.
    fn sync_selection(&mut self) {
        let active = self.tabs.tabs().active().filter(|session| {
            session.host == *self.selection.host()
                && self.hosts.state(&session.host).is_some_and(|state| {
                    state.session(&session.id).is_some_and(|found| {
                        self.selection.project().map(ProjectView::project_id)
                            == Some(state.project_of(found))
                    })
                })
        });
        match active {
            Some(session) => self.selection.select_session(&session.id),
            None => self.selection.clear_session(),
        }
    }

    /// Gives the rail and the sidebar their content, the main area its
    /// session, and starts or stops the clock. Each view renders again only
    /// if its content changed.
    fn refresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.tabs.sync(
            &self.hosts,
            &self.connections,
            self.home.as_deref(),
            self.theme,
            window,
            cx,
        );
        if self.tabs.active_terminal().is_none()
            && self.rename.is_none()
            && !self.onboarding.read(cx).dialog_is_open()
        {
            window.focus(&self.focus, cx);
        }
        self.sync_selection();
        let tiles = rail::rail(&self.hosts, &self.selection);
        let unset_tools = self.onboarding.read(cx).unset_programs();
        let content = sidebar_with_unset_tools(
            &self.hosts,
            &self.selection,
            self.tabs.tabs(),
            now_ms(),
            self.home.as_deref(),
            &unset_tools,
        );
        self.rail.update(cx, |rail, cx| rail.set_tiles(tiles, cx));
        self.sidebar
            .update(cx, |sidebar, cx| sidebar.set_content(content.as_ref(), cx));
        self.sync_clock(window, cx);
        let main_area = Some(self.main_area_content());
        if main_area != self.main_area {
            self.main_area = main_area;
            cx.notify();
        }
    }

    /// Runs the clock of the working glyphs while one is visible and motion
    /// is allowed; stops it otherwise.
    fn sync_clock(&mut self, window: &Window, cx: &mut Context<Self>) {
        let motion = MotionContext {
            window_visible: window.is_visible(),
            reduce_motion: cx.reduce_motion(),
        };
        let animates = self.rail.read(cx).animates()
            || self.sidebar.read(cx).animates(cx)
            || self.tabs.bar().read(cx).animates();
        if !(animates && motion.allows_motion()) {
            self.clock = None;
            return;
        }
        if self.clock.is_some() {
            return;
        }
        let step = working_step(self.theme.duration(DurationToken::MotionIndicator));
        self.clock = Some(cx.spawn(async move |workbench, cx| {
            loop {
                cx.background_executor().timer(step).await;
                let ticked = workbench.update(cx, |workbench, cx| {
                    workbench.rail.update(cx, |rail, cx| rail.tick(cx));
                    workbench.sidebar.update(cx, |sidebar, cx| sidebar.tick(cx));
                    workbench.tabs.bar().update(cx, |bar, cx| bar.tick(cx));
                });
                if ticked.is_err() {
                    return;
                }
            }
        }));
    }

    /// The terminal of the active tab.
    #[must_use]
    pub fn tab(&self) -> Option<&Entity<TerminalTab>> {
        self.tabs.active_terminal()
    }

    fn follow_appearance(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.theme = DesktopTheme::for_appearance(is_dark(self.appearance, window.appearance()));
        let theme = self.theme;
        self.rail.update(cx, |rail, cx| rail.set_theme(theme, cx));
        self.sidebar
            .update(cx, |sidebar, cx| sidebar.set_theme(theme, cx));
        self.tabs.set_theme(theme, cx);
        self.update_notice
            .update(cx, |notice, cx| notice.set_theme(theme, cx));
        self.onboarding
            .update(cx, |onboarding, cx| onboarding.set_theme(theme, cx));
        self.share_theme(cx);
        cx.notify();
    }

    fn apply(
        &mut self,
        host: &HostId,
        update: HostUpdate,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(entry) = self.hosts.get_mut(host) else {
            return;
        };
        match update {
            HostUpdate::Workspace(workspace) => {
                entry.state.set_workspace(workspace);
                if host.is_local() {
                    self.onboarding.read(cx).check_again();
                }
            }
            HostUpdate::Sessions(sessions) => {
                entry.state.set_sessions(sessions);
                entry.loaded = true;
                if host.is_local() && !self.loaded {
                    self.loaded = true;
                    self.open_first_tabs();
                    self.onboarding
                        .update(cx, |onboarding, cx| onboarding.start(window, cx));
                }
                self.open_created_session();
            }
            HostUpdate::AgentTree(tree) => entry.state.set_agent_tree(tree),
            HostUpdate::Worktrees(worktrees) => entry.state.set_worktrees(worktrees),
            HostUpdate::Event(event) => {
                let reload = entry.state.apply_event(&event);
                if host.is_local() && matches!(event.body, EventBody::WorkspaceChanged { .. }) {
                    self.onboarding.read(cx).check_again();
                }
                self.notify(host, &event, window, cx);
                if !reload.is_empty() {
                    self.connections.send(host, HostRequest::Load(reload));
                }
            }
            HostUpdate::SessionCreated(session) => {
                self.created_session = Some(SessionRef::on(host.clone(), &session.id));
            }
            HostUpdate::ProjectAdded(id) => {
                self.selection
                    .select_project(host.clone(), ProjectView::Project(id), &self.hosts);
            }
            HostUpdate::DaemonOutdated { running } => entry.outdated_daemon = Some(running),
            HostUpdate::ConnectionLost(reason) => self.set_link(host, Link::Down { reason }, cx),
            HostUpdate::Connected => self.set_link(host, Link::Up, cx),
            HostUpdate::Blocked(reason) => self.set_link(host, Link::Blocked { reason }, cx),
            HostUpdate::KeyProblem(problem) => {
                self.set_link(host, Link::KeyProblem(problem), cx);
            }
            HostUpdate::NeedsInstall(finding) => {
                self.set_link(host, Link::NeedsInstall(finding), cx);
            }
            HostUpdate::Failed(message) => {
                let message = match host {
                    HostId::Local => message,
                    HostId::Remote(_) => format!("{}: {message}", self.hosts.display_name(host)),
                };
                self.report_failure(message, window, cx);
            }
        }
        self.selection.reconcile(&self.hosts);
        self.refresh(window, cx);
    }

    /// Opens the session that the user created, when the list of the
    /// sessions has it.
    fn open_created_session(&mut self) {
        let Some(session) = self.created_session.take() else {
            return;
        };
        if self.hosts.session(&session).is_some() {
            self.tabs.tabs_mut().open(&session);
            self.select_session_of_host(&session);
        } else {
            self.created_session = Some(session);
        }
    }

    /// Shows the connection of `host` as up or down, and tells its
    /// terminals. The terminals of other hosts are not told.
    fn set_link(&mut self, host: &HostId, link: Link, cx: &mut Context<Self>) {
        if let Some(entry) = self.hosts.get_mut(host) {
            entry.link = link;
            self.tabs.set_link(host, &entry.link, cx);
        }
    }

    /// At the first list of the sessions: the tabs of the last run, else
    /// the first session of the first Project.
    fn open_first_tabs(&mut self) {
        if self.tabs.restore(&self.hosts) {
            if let Some(session) = self.tabs.tabs().active().cloned() {
                self.select_session_of_host(&session);
            }
            return;
        }
        self.selection.reconcile(&self.hosts);
        if let Some(id) = self.selection.session() {
            let session = SessionRef::on(self.selection.host().clone(), id);
            self.tabs.tabs_mut().show(&session);
        }
    }

    /// Shows the Project of a session and selects the session.
    fn select_session_of_host(&mut self, session: &SessionRef) {
        let Some(state) = self.hosts.state(&session.host) else {
            return;
        };
        let Some(found) = state.session(&session.id) else {
            return;
        };
        let view = state
            .project_of(found)
            .map_or(ProjectView::Unassigned, |project| {
                ProjectView::Project(project.to_owned())
            });
        self.selection
            .select_project(session.host.clone(), view, &self.hosts);
        self.selection.select_session(&session.id);
    }

    fn click_tile(&mut self, target: &TileTarget, window: &mut Window, cx: &mut Context<Self>) {
        match target {
            TileTarget::Project(host, view) => {
                self.selection
                    .select_project(host.clone(), view.clone(), &self.hosts);
                self.activate_tab_of_project(host, view);
            }
            TileTarget::Group(host, id) => self.selection.toggle_group(host, id),
            TileTarget::Host(host) => self.selection.select_host(host.clone(), &self.hosts),
        }
        self.refresh(window, cx);
    }

    /// Activates the first tab of a session of the Project `view` of
    /// `host`, if one is open. The other tabs stay as they are.
    fn activate_tab_of_project(&mut self, host: &HostId, view: &ProjectView) {
        let Some(state) = self.hosts.state(host) else {
            return;
        };
        let tab = self.tabs.tabs().sessions().iter().position(|session| {
            &session.host == host
                && state
                    .session(&session.id)
                    .is_some_and(|found| state.project_of(found) == view.project_id())
        });
        if let Some(index) = tab {
            self.tabs.tabs_mut().activate(index);
        }
    }

    /// A click on a row shows the session in the active tab; with the
    /// platform modifier (Cmd on macOS, Ctrl on Linux) it opens a new tab.
    fn click_session(&mut self, session: &SessionRef, window: &mut Window, cx: &mut Context<Self>) {
        if window.modifiers().secondary(cx) {
            self.tabs.tabs_mut().open(session);
        } else {
            self.tabs.tabs_mut().show(session);
        }
        self.follow_active_tab(window, cx);
        if let Some(terminal) = self.tabs.active_terminal() {
            window.focus(&terminal.focus_handle(cx), cx);
        }
    }

    /// Opens the tab of the next session that needs the user, in any
    /// Project of any host, and gives it the focus. Does nothing if no
    /// session needs the user.
    pub fn jump_to_attention(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let list = attention(&self.hosts);
        let Some(session) = next_needing_you(&list, self.tabs.tabs().active()).cloned() else {
            return;
        };
        self.open_session(&session, window, cx);
    }

    /// Opens the tab of a session and gives it the focus.
    fn open_session(&mut self, session: &SessionRef, window: &mut Window, cx: &mut Context<Self>) {
        if self.hosts.session(session).is_none() {
            return;
        }
        self.tabs.tabs_mut().open(session);
        self.follow_active_tab(window, cx);
        if let Some(terminal) = self.tabs.active_terminal() {
            window.focus(&terminal.focus_handle(cx), cx);
        }
    }

    /// Shows a system notification if the rules of the model say so for the
    /// event of the host.
    fn notify(
        &mut self,
        host: &HostId,
        event: &HostEvent,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let Some(state) = self.hosts.state(host) else {
            return;
        };
        let active = self
            .tabs
            .tabs()
            .active()
            .filter(|session| &session.host == host);
        let viewing = Viewing {
            window_active: window.is_window_active(),
            session: active.map(|session| session.id.as_str()),
        };
        let notifier = self
            .notifiers
            .entry(host.clone())
            .or_insert_with(|| Notifier::new(now_ms(), settings::notifications()));
        let Some(notice) = notifier.on_event(event, state, &viewing) else {
            return;
        };
        let title = match host {
            HostId::Local => notice.title,
            HostId::Remote(_) => format!("{} · {}", notice.title, self.hosts.short_name(host)),
        };
        cx.show_system_notification(SystemNotification {
            tag: SessionRef::on(host.clone(), &notice.session_id)
                .to_text()
                .into(),
            title: title.into(),
            body: notice.body.into(),
            actions: Vec::new(),
        });
    }

    /// A click on a notification brings the window to the front and opens
    /// the session of the notification.
    fn open_session_on_notification_click(window: &Window, cx: &mut Context<Self>) {
        let workbench = cx.entity().downgrade();
        let window = window.window_handle();
        cx.on_system_notification_response(move |response, cx| {
            let Some(session) = SessionRef::from_text(&response.tag) else {
                return;
            };
            let workbench = workbench.clone();
            let _ = window.update(cx, move |_, window, cx| {
                window.activate_window();
                let _ = workbench.update(cx, |workbench, cx| {
                    workbench.open_session(&session, window, cx);
                });
            });
        });
    }

    /// Starts a session with the shell of the user in the directory of the
    /// shown Project, or in the home directory. It opens in a new tab. The
    /// session is on the host of the shown Project.
    pub fn new_session(&mut self) {
        let host = self.selection.host().clone();
        let directory = self
            .selection
            .project()
            .and_then(ProjectView::project_id)
            .and_then(|id| self.hosts.state(&host)?.project_directory(id))
            .map(PathBuf::from);
        self.connections
            .send(&host, HostRequest::CreateSession { directory });
    }

    fn tab_handler(
        cx: &mut Context<Self>,
        action: impl Fn(&mut Self, &SessionRef, &mut Window, &mut Context<Self>) + 'static,
    ) -> TabHandler {
        let workbench = cx.entity().downgrade();
        let action = Rc::new(action);
        Rc::new(move |session: &SessionRef, window, cx| {
            let action = action.clone();
            let _ = workbench.update(cx, |workbench, cx| action(workbench, session, window, cx));
        })
    }

    fn handler<T: 'static>(
        cx: &mut Context<Self>,
        action: impl Fn(&mut Self, &T, &mut Window, &mut Context<Self>) + 'static,
    ) -> ClickHandler<T> {
        let workbench = cx.entity().downgrade();
        let action = Rc::new(action);
        Rc::new(move |value: &T, window, cx| {
            let action = action.clone();
            let _ = workbench.update(cx, |workbench, cx| action(workbench, value, window, cx));
        })
    }

    /// What the main area shows now.
    fn main_area_content(&self) -> MainArea {
        let tab = self.tabs.tabs().active().cloned();
        let state = self.hosts.state(self.selection.host());
        let place = self
            .selection
            .project()
            .and_then(|view| state?.workspace().tree.get(view.project_id()?))
            .map_or_else(
                || "your home directory".to_owned(),
                |node| node.name.clone(),
            );
        let message = self
            .failure
            .clone()
            .unwrap_or_else(|| format!("A new session starts a shell in {place}."));
        MainArea {
            tab,
            message,
            problem: self.problem_host(),
        }
    }

    /// The host that cannot show its sessions: the selected host first,
    /// then the host of the active tab.
    fn problem_host(&self) -> Option<HostProblem> {
        let selected = self.hosts.get(self.selection.host());
        let shown = self
            .tabs
            .tabs()
            .active()
            .and_then(|session| self.hosts.get(&session.host));
        [selected, shown]
            .into_iter()
            .flatten()
            .find_map(HostProblem::of)
    }

    /// The main area, and the line of the update below it.
    fn main_column(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .child(div().flex_1().min_h_0().flex().child(self.main_area(cx)))
            .child(self.update_notice.clone())
    }

    fn main_area(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = &self.theme;
        let content = self
            .main_area
            .clone()
            .unwrap_or_else(|| self.main_area_content());
        let problem = content.problem.as_ref();
        if let Some(running) = problem.and_then(|problem| problem.outdated_daemon.as_ref()) {
            let host = problem
                .map(|problem| problem.host.clone())
                .unwrap_or_default();
            return card::page(theme, self.outdated_daemon_card(&host, running, cx))
                .into_any_element();
        }
        let tab_host = self.tabs.tabs().active().map(|session| &session.host);
        let Some(tab) = self
            .tabs
            .active_terminal()
            .filter(|_| problem.is_none_or(|problem| tab_host == Some(&problem.host)))
        else {
            return match problem {
                Some(problem) => {
                    card::page(theme, self.link_card(&problem.host, &problem.link, cx))
                        .into_any_element()
                }
                None => self.empty_state(&content.message, cx),
            };
        };
        let bar_height = theme.metrics().control_height + theme.length(LengthToken::Space1) * 2.0;
        let area =
            div()
                .relative()
                .flex_1()
                .min_w_0()
                .h_full()
                .flex()
                .flex_col()
                .border_l(theme.length(LengthToken::LineWidth))
                .border_color(theme.color(ColorToken::LineDivider))
                .bg(theme.color(ColorToken::TerminalBackground))
                .child(
                    AnyView::from(self.tabs.bar().clone()).cached(
                        StyleRefinement::default()
                            .w_full()
                            .h(bar_height)
                            .flex_none(),
                    ),
                )
                .child(div().flex_1().min_h_0().child(
                    AnyView::from(tab.clone()).cached(StyleRefinement::default().size_full()),
                ));
        match problem {
            // The last screen stays under the dimming: the user sees what was
            // there, and that the keys are not sent.
            Some(problem) => area
                .child(card::dimming(theme))
                .child(card::layer(self.link_card(
                    &problem.host,
                    &problem.link,
                    cx,
                )))
                .into_any_element(),
            None => area.into_any_element(),
        }
    }

    /// Replaces the running daemon of `host` with the daemon of this app.
    /// The sessions continue.
    fn replace_daemon(&mut self, host: &HostId, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(entry) = self.hosts.get_mut(host) {
            entry.outdated_daemon = None;
        }
        self.connections.send(host, HostRequest::ReplaceDaemon);
        self.refresh(window, cx);
    }

    /// The card that tells the user that the daemon of `host` is too old,
    /// and the button that replaces it.
    fn outdated_daemon_card(
        &self,
        host: &HostId,
        running: &str,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let workbench = cx.entity().downgrade();
        let place = match host {
            HostId::Local => String::new(),
            HostId::Remote(_) => format!(" on {}", self.hosts.display_name(host)),
        };
        let headline = format!("nomux daemon {running} is running{place}");
        let detail = format!(
            "This app needs nomux {} or newer. Restart the daemon with the one in this app? \
             Your sessions keep running.",
            nomux_desktop_model::MINIMUM_DAEMON_VERSION
        );
        let host = host.clone();
        let action = nomux_sidebar::button(&self.theme, "Restart the daemon")
            .id("replace-daemon")
            .on_click(move |_, window, cx| {
                let _ = workbench.update(cx, |workbench, cx| {
                    workbench.replace_daemon(&host, window, cx);
                });
            });
        card::card(&self.theme, headline, detail, action)
    }

    /// The card for a link of `host` that is not up: the reason, and the
    /// button that connects again now.
    fn link_card(&self, host: &HostId, link: &Link, cx: &mut Context<Self>) -> AnyElement {
        let name = self.hosts.display_name(host);
        let (headline, detail, label) = match (host, link) {
            (_, Link::Up) => (String::new(), String::new(), ""),
            (HostId::Local, Link::Down { reason }) | (HostId::Local, Link::Blocked { reason }) => (
                "The connection to the daemon is lost".to_owned(),
                format!(
                    "{reason}. Keys are not sent while the connection is down. nomux tries again \
                     by itself."
                ),
                "Connect again now",
            ),
            (HostId::Local, Link::Connecting) => (
                "Connecting to the daemon".to_owned(),
                String::new(),
                "Connect again now",
            ),
            (HostId::Remote(_), Link::Connecting) => (
                format!("Connecting to {name}"),
                "nomux connects through SSH and looks at the host. It writes nothing there until \
                 you agree."
                    .to_owned(),
                "Connect again now",
            ),
            (HostId::Remote(_), Link::Down { reason }) => (
                format!("The connection to {name} is lost"),
                format!(
                    "{reason}. Keys are not sent while the connection is down. nomux tries again \
                     by itself. Other hosts are not affected."
                ),
                "Connect again now",
            ),
            (_, Link::KeyProblem(_)) => (String::new(), String::new(), "Try again"),
            (_, Link::NeedsInstall(finding)) => (
                finding.headline(),
                finding.detail(self.sessions_on(host)),
                finding.action_label(),
            ),
            (HostId::Remote(_), Link::Blocked { reason }) => (
                format!("nomux cannot connect to {name}"),
                reason.clone(),
                "Try again",
            ),
        };
        let connections = self.connections.get(host).cloned();
        let install = matches!(link, Link::NeedsInstall(_));
        let action = nomux_sidebar::button(&self.theme, label)
            .id("connect-again")
            .on_click(move |_, _, _| {
                if let Some(connection) = &connections {
                    connection.send(if install {
                        HostRequest::Install
                    } else {
                        HostRequest::ConnectNow
                    });
                }
            });
        if let Link::KeyProblem(problem) = link {
            let actions = self.key_actions(host, problem, action, cx);
            return host_key_card::card(&self.theme, &name, problem, actions).into_any_element();
        }
        card::card(&self.theme, headline, detail, action).into_any_element()
    }

    /// The buttons under the key card: "Trust this key" for an unknown key,
    /// and `try_again`. A changed key has no button that accepts it.
    fn key_actions(
        &self,
        host: &HostId,
        problem: &HostKeyProblem,
        try_again: impl IntoElement,
        cx: &mut Context<Self>,
    ) -> Div {
        let row = div()
            .flex()
            .gap(self.theme.length(LengthToken::Space2))
            .child(try_again);
        let HostKeyProblem::Unknown(key) = problem else {
            return row;
        };
        let workbench = cx.entity().downgrade();
        let host = host.clone();
        let fingerprint = key.fingerprint.clone();
        let trust = nomux_sidebar::button(&self.theme, "Trust this key")
            .id("trust-key")
            .on_click(move |_, window, cx| {
                let (host, fingerprint) = (host.clone(), fingerprint.clone());
                let _ = workbench.update(cx, |workbench, cx| {
                    workbench.confirm_trust_key(host, fingerprint, window, cx);
                });
            });
        row.child(trust)
    }

    /// The number of sessions that the client shows for `host`, `None`
    /// before the first list.
    fn sessions_on(&self, host: &HostId) -> Option<usize> {
        let entry = self.hosts.get(host).filter(|entry| entry.loaded)?;
        Some(entry.state.shown_sessions().count())
    }

    fn empty_state(&self, message: &str, cx: &mut Context<Self>) -> AnyElement {
        let theme = &self.theme;
        let font = theme.font(TextStyle::Title);
        let meta = theme.font(TextStyle::Meta);
        let on_new: ClickHandler<()> =
            Self::handler(cx, |workbench, (): &(), _, _| workbench.new_session());
        let on_add: ClickHandler<()> = Self::handler(cx, |workbench, (): &(), window, cx| {
            workbench.choose_project_folder(window, cx);
        });
        let new_label = if self.selection.project().is_some() {
            "New session"
        } else {
            "New session in home"
        };
        let message = message.to_owned();
        div()
            .flex_1()
            .h_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(theme.length(LengthToken::Space2))
            .bg(theme.color(ColorToken::SurfaceBase))
            .child(
                div()
                    .font_family(font.family)
                    .font_weight(font.weight)
                    .text_size(theme.font_size(TextStyle::Title))
                    .text_color(theme.color(ColorToken::TextPrimary))
                    .child("No session"),
            )
            .child(
                div()
                    .font_family(meta.family)
                    .text_size(theme.font_size(TextStyle::Meta))
                    .text_color(theme.color(ColorToken::TextMuted))
                    .child(message),
            )
            .child(
                div()
                    .flex()
                    .gap(theme.length(LengthToken::Space2))
                    .child(
                        nomux_sidebar::button(theme, new_label)
                            .id("main-new-session")
                            .on_click(move |_, window, cx| on_new(&(), window, cx)),
                    )
                    .child(
                        nomux_sidebar::button(theme, "Add a project folder")
                            .id("main-add-project")
                            .on_click(move |_, window, cx| on_add(&(), window, cx)),
                    ),
            )
            .into_any_element()
    }
}

fn is_dark(appearance: Appearance, system: WindowAppearance) -> bool {
    match appearance {
        Appearance::Dark => true,
        Appearance::Light => false,
        Appearance::System => matches!(
            system,
            WindowAppearance::Dark | WindowAppearance::VibrantDark
        ),
    }
}

pub(crate) fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| {
            u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX)
        })
}

impl Workbench {
    /// `true` while the lost-connection card of the shown host shows: the
    /// sidebar is dimmed like the main area.
    fn connection_is_down(&self) -> bool {
        self.hosts
            .get(self.selection.host())
            .is_some_and(|entry| matches!(entry.link, Link::Down { .. }))
    }

    /// `true` while the local host is lost: the rail is dimmed with it. The
    /// rail has the Projects of the other hosts, which stay as they are.
    fn local_connection_is_down(&self) -> bool {
        matches!(self.hosts.local().link, Link::Down { .. })
    }

    /// The rail, below the window buttons while the title bar line shows.
    fn rail_column(&self) -> impl IntoElement {
        let theme = &self.theme;
        let width = nomux_sidebar::rail_width(theme);
        div()
            .relative()
            .flex_none()
            .flex()
            .flex_col()
            .w(width)
            .h_full()
            .bg(theme.color(ColorToken::SurfaceSunken))
            .when(self.local_connection_is_down(), |column| {
                column.child(card::dimming(theme))
            })
            .when(self.title_bar_shown, |column| {
                column.child(title_bar::drag_region(
                    div().flex_none().w_full().h(title_bar::height(theme)),
                ))
            })
            .child(
                AnyView::from(self.rail.clone())
                    .cached(StyleRefinement::default().w(width).flex_1().min_h_0()),
            )
    }

    /// The sidebar. Its header is a part of the title bar while the title
    /// bar line shows: the header has no control.
    fn sidebar_column(&self) -> impl IntoElement {
        div()
            .relative()
            .flex_none()
            .h_full()
            // Not cached: a cached view that renders again renders each
            // cached view in it again. The rows in it are cached.
            .child(self.sidebar.clone())
            .when(self.connection_is_down(), |column| {
                column.child(card::dimming(&self.theme))
            })
            .when(self.title_bar_shown, |column| {
                column.child(title_bar::drag_region(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .right_0()
                        .h(title_bar::height(&self.theme)),
                ))
            })
    }
}

impl Render for Workbench {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(measurement) = &self.measurement {
            let measurement = measurement.clone();
            window.on_next_frame(move |_, _| measurement.window_painted());
        }
        let theme = self.theme;
        div()
            .key_context(KEY_CONTEXT)
            .on_action(cx.listener(|workbench, _: &NewSession, _, _| workbench.new_session()))
            .on_action(cx.listener(|workbench, _: &JumpToAttention, window, cx| {
                workbench.jump_to_attention(window, cx);
            }))
            .on_action(cx.listener(|workbench, _: &CloseTab, window, cx| {
                workbench.tabs.tabs_mut().close_active();
                workbench.follow_active_tab(window, cx);
            }))
            .on_action(cx.listener(|workbench, _: &NextTab, window, cx| {
                workbench.tabs.tabs_mut().activate_next(1);
                workbench.follow_active_tab(window, cx);
            }))
            .on_action(cx.listener(|workbench, _: &PreviousTab, window, cx| {
                workbench.tabs.tabs_mut().activate_next(-1);
                workbench.follow_active_tab(window, cx);
            }))
            .on_action(cx.listener(|workbench, _: &MoveTabLeft, window, cx| {
                workbench.tabs.tabs_mut().move_active(-1);
                workbench.refresh(window, cx);
            }))
            .on_action(cx.listener(|workbench, _: &MoveTabRight, window, cx| {
                workbench.tabs.tabs_mut().move_active(1);
                workbench.refresh(window, cx);
            }))
            .on_action(cx.listener(|workbench, _: &ActivateLastTab, window, cx| {
                workbench.tabs.tabs_mut().activate_last();
                workbench.follow_active_tab(window, cx);
            }))
            .on_action(cx.listener(|w, _: &ActivateTab1, window, cx| w.activate_tab(0, window, cx)))
            .on_action(cx.listener(|w, _: &ActivateTab2, window, cx| w.activate_tab(1, window, cx)))
            .on_action(cx.listener(|w, _: &ActivateTab3, window, cx| w.activate_tab(2, window, cx)))
            .on_action(cx.listener(|w, _: &ActivateTab4, window, cx| w.activate_tab(3, window, cx)))
            .on_action(cx.listener(|w, _: &ActivateTab5, window, cx| w.activate_tab(4, window, cx)))
            .on_action(cx.listener(|w, _: &ActivateTab6, window, cx| w.activate_tab(5, window, cx)))
            .on_action(cx.listener(|w, _: &ActivateTab7, window, cx| w.activate_tab(6, window, cx)))
            .on_action(cx.listener(|w, _: &ActivateTab8, window, cx| w.activate_tab(7, window, cx)))
            .on_action(cx.listener(|_, _: &About, window, cx| about::show(window, cx)))
            .on_action(cx.listener(|workbench, _: &CheckForUpdates, window, cx| {
                workbench
                    .update_notice
                    .update(cx, |notice, cx| notice.check_now(window, cx));
            }))
            .on_action(cx.listener(|workbench, _: &OpenSettings, window, cx| {
                workbench.open_settings(window, cx);
            }))
            .on_action(cx.listener(|_, _: &Minimize, window, _| window.minimize_window()))
            .on_action(cx.listener(|_, _: &Zoom, window, _| window.zoom_window()))
            .on_action(cx.listener(|workbench, _: &AddProject, window, cx| {
                workbench.choose_project_folder(window, cx);
            }))
            .on_action(cx.listener(|workbench, _: &AddHost, window, cx| {
                workbench.open_add_host(window, cx);
            }))
            .on_action(
                cx.listener(|workbench, _: &NewSessionInProject, window, cx| {
                    workbench.choose_project_for_session(window, cx);
                }),
            )
            .on_action(cx.listener(|workbench, _: &SetUpAgentStatus, window, cx| {
                workbench.set_up_agent_status(window, cx);
            }))
            .on_action(cx.listener(|workbench, _: &ToggleSidebar, _, cx| {
                workbench.sidebar_visible = !workbench.sidebar_visible;
                cx.notify();
            }))
            .track_focus(&self.focus)
            .relative()
            .size_full()
            .flex()
            .bg(theme.color(ColorToken::SurfaceBase))
            .text_color(theme.color(ColorToken::TextPrimary))
            .child(self.rail_column())
            .when(self.sidebar_visible, |root| {
                root.child(self.sidebar_column())
            })
            .child(self.main_column(cx))
            .children(self.context_menu_element())
            .children(self.rename.clone())
            .children(self.add_host.clone())
            .child(self.onboarding.clone())
    }
}

fn theme_of(appearance: Appearance, window: &Window) -> DesktopTheme {
    DesktopTheme::for_appearance(is_dark(appearance, window.appearance()))
}
