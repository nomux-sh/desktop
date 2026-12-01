//! The root view of the window: the rail, the sidebar and the main area.
//! It routes the updates of the host to the model and the clicks to the
//! selection, and gives each view its new content. The model, the views
//! and the terminal have their own types. `commands` has what the context
//! menus, the menu bar and the dialogs ask for.

mod commands;
mod settings_window;

use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, AnyView, AppContext, Context, Entity, FocusHandle, Focusable, InteractiveElement,
    IntoElement, ParentElement, Pixels, Point, Render, StatefulInteractiveElement, StyleRefinement,
    Styled, Subscription, SystemNotification, Task, Window, WindowAppearance, div,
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
use nomux_desktop_model::{HostState, ProjectView, Reload, Selection, rail};
use nomux_desktop_theme::{ColorToken, DesktopTheme, DurationToken, LengthToken, TextStyle};
use nomux_sidebar::{ClickHandler, ContextHandler, RailHandlers, RailView, SidebarView};
use tokio::sync::mpsc::UnboundedReceiver;

use crate::card;
use crate::host_connection::{HostConnection, HostRequest, HostUpdate};
use crate::measure::Measurement;
use crate::onboarding::{Changed as OnboardingChanged, Setup};
use crate::rename_dialog::RenameDialog;
use crate::tab_bar::TabHandler;
use crate::terminal_tab::TerminalTab;
use crate::terminal_tabs::TerminalTabs;
use crate::update::UpdateNotice;
use crate::{
    About, ActivateLastTab, ActivateTab1, ActivateTab2, ActivateTab3, ActivateTab4, ActivateTab5,
    ActivateTab6, ActivateTab7, ActivateTab8, AddProject, CheckForUpdates, CloseTab,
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
    tab: Option<String>,
    message: String,
    /// The version of a running daemon that is too old.
    outdated_daemon: Option<String>,
    /// The reason the connection to the daemon is down, if it is.
    connection_lost: Option<String>,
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
    host: HostState,
    selection: Selection,
    connection: HostConnection,
    notifier: Notifier,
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
    created_session: Option<String>,
    failure: Option<String>,
    /// The version of a running daemon that is too old, until the user
    /// replaces it.
    outdated_daemon: Option<String>,
    /// Whether the connection to the daemon is up.
    link: Link,
    home: Option<PathBuf>,
    sidebar_visible: bool,
    /// The focus of the window when no terminal has it: the menu bar and
    /// the key bindings need a focused element that handles their actions.
    focus: FocusHandle,
    context_menu: Option<OpenMenu>,
    on_choose: ClickHandler<MenuCommand>,
    on_dismiss: ClickHandler<()>,
    rename: Option<Entity<RenameDialog>>,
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
                    workbench.apply(update, window, cx);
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
        let on_row: ClickHandler<String> =
            Self::handler(cx, |workbench, id: &String, window, cx| {
                workbench.click_session(id, window, cx);
            });
        let on_worktree: ClickHandler<String> =
            Self::handler(cx, |workbench, path: &String, window, cx| {
                workbench.selection.toggle_worktree(path);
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
        let on_activate: TabHandler = Self::tab_handler(cx, |workbench, id, window, cx| {
            workbench.tabs.tabs_mut().show(id);
            workbench.follow_active_tab(window, cx);
        });
        let on_close: TabHandler = Self::tab_handler(cx, |workbench, id, window, cx| {
            workbench.tabs.tabs_mut().close(id);
            workbench.follow_active_tab(window, cx);
        });
        let tabs = TerminalTabs::new(
            connection.clone(),
            theme,
            measurement.clone(),
            (on_activate, on_close, on_context.clone()),
            cx,
        );
        let title_bar_shown = title_bar::shown(window);
        let header_start = title_bar_shown.then(|| title_bar::header_start(&theme));
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        Self {
            theme,
            appearance,
            fixed_appearance,
            host: HostState::default(),
            selection: Selection::default(),
            connection: connection.clone(),
            notifier: Notifier::new(now_ms(), settings::notifications()),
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
            outdated_daemon: None,
            link: Link::Up,
            home: std::env::var_os("HOME").map(PathBuf::from),
            sidebar_visible: true,
            focus,
            context_menu: None,
            on_choose,
            on_dismiss,
            rename: None,
            update_notice: cx.new(|cx| UpdateNotice::new(theme, connection.clone(), cx)),
            settings_window: None,
            measurement,
            _tasks: vec![updates_task, ages_task],
            _subscriptions: subscriptions,
        }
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
            self.connection.send(HostRequest::Load(Reload {
                worktrees: true,
                ..Reload::default()
            }));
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
        if let Some(id) = self.tabs.tabs().active().map(str::to_owned) {
            self.select_session_of_host(&id);
        }
        self.refresh(window, cx);
    }

    /// Selects the row of the active tab if the sidebar shows its Project.
    fn sync_selection(&mut self) {
        let active = self.tabs.tabs().active().filter(|id| {
            self.host.session(id).is_some_and(|session| {
                self.selection.project().map(ProjectView::project_id)
                    == Some(self.host.project_of(session))
            })
        });
        match active {
            Some(id) => self.selection.select_session(id),
            None => self.selection.clear_session(),
        }
    }

    /// Gives the rail and the sidebar their content, the main area its
    /// session, and starts or stops the clock. Each view renders again only
    /// if its content changed.
    fn refresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.tabs
            .sync(&self.host, self.home.as_deref(), self.theme, window, cx);
        if self.tabs.active_terminal().is_none()
            && self.rename.is_none()
            && !self.onboarding.read(cx).dialog_is_open()
        {
            window.focus(&self.focus, cx);
        }
        self.sync_selection();
        let tiles = rail::rail(&self.host, &self.selection);
        let unset_tools = self.onboarding.read(cx).unset_programs();
        let content = sidebar_with_unset_tools(
            &self.host,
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

    fn apply(&mut self, update: HostUpdate, window: &mut Window, cx: &mut Context<Self>) {
        match update {
            HostUpdate::Workspace(workspace) => {
                self.host.set_workspace(workspace);
                self.onboarding.read(cx).check_again();
            }
            HostUpdate::Sessions(sessions) => {
                self.host.set_sessions(sessions);
                if !self.loaded {
                    self.loaded = true;
                    self.open_first_tabs();
                    self.onboarding
                        .update(cx, |onboarding, cx| onboarding.start(window, cx));
                }
                if let Some(id) = self.created_session.take() {
                    if self.host.session(&id).is_some() {
                        self.tabs.tabs_mut().open(&id);
                        self.select_session_of_host(&id);
                    } else {
                        self.created_session = Some(id);
                    }
                }
            }
            HostUpdate::AgentTree(tree) => self.host.set_agent_tree(tree),
            HostUpdate::Worktrees(worktrees) => self.host.set_worktrees(worktrees),
            HostUpdate::Event(event) => {
                let reload = self.host.apply_event(&event);
                if matches!(event.body, EventBody::WorkspaceChanged { .. }) {
                    self.onboarding.read(cx).check_again();
                }
                self.notify(&event, window, cx);
                if !reload.is_empty() {
                    self.connection.send(HostRequest::Load(reload));
                }
            }
            HostUpdate::SessionCreated(session) => self.created_session = Some(session.id),
            HostUpdate::ProjectAdded(id) => {
                self.selection
                    .select_project(ProjectView::Project(id), &self.host);
            }
            HostUpdate::DaemonOutdated { running } => self.outdated_daemon = Some(running),
            HostUpdate::ConnectionLost(reason) => self.set_link(Link::Down { reason }, cx),
            HostUpdate::Connected => self.set_link(Link::Up, cx),
            HostUpdate::Failed(message) => self.report_failure(message, window, cx),
        }
        self.selection.reconcile(&self.host);
        self.refresh(window, cx);
    }

    /// Shows the connection as up or down, and tells the terminals.
    fn set_link(&mut self, link: Link, cx: &mut Context<Self>) {
        self.link = link;
        self.tabs.set_link(&self.link, cx);
    }

    /// At the first list of the sessions: the tabs of the last run, else
    /// the first session of the first Project.
    fn open_first_tabs(&mut self) {
        if self.tabs.restore(&self.host) {
            if let Some(id) = self.tabs.tabs().active().map(str::to_owned) {
                self.select_session_of_host(&id);
            }
            return;
        }
        self.selection.reconcile(&self.host);
        if let Some(id) = self.selection.session().map(str::to_owned) {
            self.tabs.tabs_mut().show(&id);
        }
    }

    /// Shows the Project of a session and selects the session.
    fn select_session_of_host(&mut self, id: &str) {
        let Some(session) = self.host.session(id) else {
            return;
        };
        let view = self
            .host
            .project_of(session)
            .map_or(ProjectView::Unassigned, |project| {
                ProjectView::Project(project.to_owned())
            });
        self.selection.select_project(view, &self.host);
        self.selection.select_session(id);
    }

    fn click_tile(&mut self, target: &TileTarget, window: &mut Window, cx: &mut Context<Self>) {
        match target {
            TileTarget::Project(view) => {
                self.selection.select_project(view.clone(), &self.host);
                self.activate_tab_of_project(view);
            }
            TileTarget::Group(id) => self.selection.toggle_group(id),
        }
        self.refresh(window, cx);
    }

    /// Activates the first tab of a session of the Project `view`, if one is
    /// open. The other tabs stay as they are.
    fn activate_tab_of_project(&mut self, view: &ProjectView) {
        let host = &self.host;
        let tab = self.tabs.tabs().sessions().iter().position(|id| {
            host.session(id)
                .is_some_and(|session| host.project_of(session) == view.project_id())
        });
        if let Some(index) = tab {
            self.tabs.tabs_mut().activate(index);
        }
    }

    /// A click on a row shows the session in the active tab; with the
    /// platform modifier (Cmd on macOS, Ctrl on Linux) it opens a new tab.
    fn click_session(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if window.modifiers().secondary(cx) {
            self.tabs.tabs_mut().open(id);
        } else {
            self.tabs.tabs_mut().show(id);
        }
        self.follow_active_tab(window, cx);
        if let Some(terminal) = self.tabs.active_terminal() {
            window.focus(&terminal.focus_handle(cx), cx);
        }
    }

    /// Opens the tab of the next session that needs the user, in any
    /// Project, and gives it the focus. Does nothing if no session needs the
    /// user.
    pub fn jump_to_attention(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let list = attention(&self.host);
        let Some(id) = next_needing_you(&list, self.tabs.tabs().active()).map(str::to_owned) else {
            return;
        };
        self.open_session(&id, window, cx);
    }

    /// Opens the tab of a session and gives it the focus.
    fn open_session(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.host.session(id).is_none() {
            return;
        }
        self.tabs.tabs_mut().open(id);
        self.follow_active_tab(window, cx);
        if let Some(terminal) = self.tabs.active_terminal() {
            window.focus(&terminal.focus_handle(cx), cx);
        }
    }

    /// Shows a system notification if the rules of the model say so for the
    /// event of the host.
    fn notify(&mut self, event: &HostEvent, window: &Window, cx: &mut Context<Self>) {
        let viewing = Viewing {
            window_active: window.is_window_active(),
            session: self.tabs.tabs().active(),
        };
        let Some(notice) = self.notifier.on_event(event, &self.host, &viewing) else {
            return;
        };
        cx.show_system_notification(SystemNotification {
            tag: notice.session_id.into(),
            title: notice.title.into(),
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
            let session_id = response.tag.to_string();
            let workbench = workbench.clone();
            let _ = window.update(cx, move |_, window, cx| {
                window.activate_window();
                let _ = workbench.update(cx, |workbench, cx| {
                    workbench.open_session(&session_id, window, cx);
                });
            });
        });
    }

    /// Starts a session with the shell of the user in the directory of the
    /// shown Project, or in the home directory. It opens in a new tab.
    pub fn new_session(&mut self) {
        let directory = self
            .selection
            .project()
            .and_then(ProjectView::project_id)
            .and_then(|id| self.host.project_directory(id))
            .map(PathBuf::from);
        self.connection
            .send(HostRequest::CreateSession { directory });
    }

    fn tab_handler(
        cx: &mut Context<Self>,
        action: impl Fn(&mut Self, &str, &mut Window, &mut Context<Self>) + 'static,
    ) -> TabHandler {
        let workbench = cx.entity().downgrade();
        let action = Rc::new(action);
        Rc::new(move |id: &str, window, cx| {
            let action = action.clone();
            let _ = workbench.update(cx, |workbench, cx| action(workbench, id, window, cx));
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
        let tab = self.tabs.tabs().active().map(str::to_owned);
        let place = self
            .selection
            .project()
            .and_then(|view| self.host.workspace().tree.get(view.project_id()?))
            .map_or_else(
                || "your home directory".to_owned(),
                |node| node.name.clone(),
            );
        let message = self
            .failure
            .clone()
            .unwrap_or_else(|| format!("A new session starts a shell in {place}."));
        let connection_lost = match &self.link {
            Link::Up => None,
            Link::Down { reason } => Some(reason.clone()),
        };
        MainArea {
            tab,
            message,
            outdated_daemon: self.outdated_daemon.clone(),
            connection_lost,
        }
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
        if let Some(running) = &content.outdated_daemon {
            return card::page(theme, self.outdated_daemon_card(running, cx)).into_any_element();
        }
        let Some(tab) = self.tabs.active_terminal() else {
            return match &content.connection_lost {
                Some(reason) => card::page(theme, self.connection_card(reason)).into_any_element(),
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
        match &content.connection_lost {
            // The last screen stays under the dimming: the user sees what was
            // there, and that the keys are not sent.
            Some(reason) => area
                .child(card::dimming(theme))
                .child(card::layer(self.connection_card(reason)))
                .into_any_element(),
            None => area.into_any_element(),
        }
    }

    /// Replaces the running daemon with the daemon of this app. The sessions
    /// continue.
    fn replace_daemon(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.outdated_daemon = None;
        self.connection.send(HostRequest::ReplaceDaemon);
        self.refresh(window, cx);
    }

    /// The card that tells the user that the daemon is too old, and the
    /// button that replaces it.
    fn outdated_daemon_card(&self, running: &str, cx: &mut Context<Self>) -> impl IntoElement {
        let workbench = cx.entity().downgrade();
        let headline = format!("nomux daemon {running} is running");
        let detail = format!(
            "This app needs nomux {} or newer. Restart the daemon with the one in this app? \
             Your sessions keep running.",
            nomux_desktop_model::MINIMUM_DAEMON_VERSION
        );
        let action = nomux_sidebar::button(&self.theme, "Restart the daemon")
            .id("replace-daemon")
            .on_click(move |_, window, cx| {
                let _ = workbench.update(cx, |workbench, cx| {
                    workbench.replace_daemon(window, cx);
                });
            });
        card::card(&self.theme, headline, detail, action)
    }

    /// The card that tells the user that the connection to the daemon is
    /// lost, with the reason and the button that connects again now.
    fn connection_card(&self, reason: &str) -> impl IntoElement {
        let connection = self.connection.clone();
        let detail = format!(
            "{reason}. Keys are not sent while the connection is down. nomux tries again by itself."
        );
        let action = nomux_sidebar::button(&self.theme, "Connect again now")
            .id("connect-again")
            .on_click(move |_, _, _| connection.send(HostRequest::ConnectNow));
        card::card(
            &self.theme,
            "The connection to the daemon is lost".to_owned(),
            detail,
            action,
        )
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
    /// `true` while the lost-connection card shows: the rail and the sidebar
    /// are dimmed like the main area.
    fn connection_is_down(&self) -> bool {
        matches!(self.link, Link::Down { .. })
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
            .when(self.connection_is_down(), |column| {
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
            .child(self.onboarding.clone())
    }
}

fn theme_of(appearance: Appearance, window: &Window) -> DesktopTheme {
    DesktopTheme::for_appearance(is_dark(appearance, window.appearance()))
}
