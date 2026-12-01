//! What the context menus, the menu bar and the dialogs ask the window to do:
//! adding and removing Projects, renaming and ending sessions, and the
//! overlays that these use. The rules that decide which choices exist are in
//! `nomux_desktop_model::menu`.

use std::path::PathBuf;
use std::rc::Rc;

use gpui::{AnyElement, AppContext, Context, Focusable, Pixels, Point, PromptLevel, Window, point};
use nomux_desktop_model::menu::{self, MenuCommand, MenuTarget};
use nomux_desktop_model::rail::TileTarget;
use nomux_desktop_model::{HostId, ProjectRef, ProjectView, SessionRef, project_name, sidebar};

use super::{OpenMenu, Workbench};
use crate::add_host_dialog::AddHostDialog;
use crate::host_connection::HostRequest;
use crate::rename_dialog::{CancelHandler, DialogText, RenameDialog, SubmitHandler};

impl Workbench {
    /// Shows the context menu of `target` at `position`.
    pub(super) fn open_context_menu(
        &mut self,
        target: &MenuTarget,
        position: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        self.context_menu = Some(OpenMenu {
            position,
            entries: menu::entries(target),
        });
        cx.notify();
    }

    pub(super) fn close_context_menu(&mut self, cx: &mut Context<Self>) {
        if self.context_menu.take().is_some() {
            cx.notify();
        }
    }

    /// The menu that the window shows, as an element.
    pub(super) fn context_menu_element(&self) -> Option<AnyElement> {
        let open = self.context_menu.as_ref()?;
        Some(nomux_sidebar::context_menu(
            &self.theme,
            open.position,
            &open.entries,
            &self.on_choose,
            &self.on_dismiss,
        ))
    }

    /// Does what a choice of a menu says.
    pub(super) fn run_command(
        &mut self,
        command: MenuCommand,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.context_menu = None;
        match command {
            MenuCommand::OpenInTab(session) => self.open_in_tab(&session, window, cx),
            MenuCommand::RenameSession(session) => self.ask_new_name(&session, window, cx),
            MenuCommand::RenameHost(host) => self.ask_host_name(&host, window, cx),
            MenuCommand::CloseTab(session) => {
                self.tabs.tabs_mut().close(&session);
                self.follow_active_tab(window, cx);
            }
            MenuCommand::CloseOtherTabs(session) => {
                self.tabs.tabs_mut().close_others(&session);
                self.follow_active_tab(window, cx);
            }
            MenuCommand::KillSession(session) => self.confirm_kill(session, window, cx),
            MenuCommand::NewSessionInProject(project) => {
                let target = TileTarget::Project(project.host, ProjectView::Project(project.id));
                self.click_tile(&target, window, cx);
                self.new_session();
            }
            MenuCommand::NewSessionInWorktree { host, path } => {
                self.connections.send(
                    &host,
                    HostRequest::CreateSession {
                        directory: Some(PathBuf::from(path)),
                    },
                );
            }
            MenuCommand::RemoveProject(ProjectRef { host, id }) => {
                self.connections
                    .send(&host, HostRequest::RemoveProject { id });
            }
            MenuCommand::RemoveHost(host) => self.confirm_remove_host(host, window, cx),
        }
        cx.notify();
    }

    fn open_in_tab(&mut self, session: &SessionRef, window: &mut Window, cx: &mut Context<Self>) {
        self.tabs.tabs_mut().open(session);
        self.follow_active_tab(window, cx);
        if let Some(terminal) = self.tabs.active_terminal() {
            window.focus(&terminal.focus_handle(cx), cx);
        }
    }

    /// Asks for a folder with the dialog of the system and adds it as a
    /// Project. A folder that is a Project already is shown.
    pub(super) fn choose_project_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Add project".into()),
        });
        cx.spawn_in(window, async move |workbench, cx| {
            let result = chosen.await;
            let _ = workbench.update_in(cx, |workbench, window, cx| match result {
                Ok(Ok(Some(paths))) => {
                    if let Some(directory) = paths.into_iter().next() {
                        workbench.add_folder(directory, window, cx);
                    }
                }
                Ok(Err(error)) => workbench.report_failure(error.to_string(), window, cx),
                Ok(Ok(None)) | Err(_) => {}
            });
        })
        .detach();
    }

    fn add_folder(&mut self, directory: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        // The dialog shows the folders of this computer.
        let host = HostId::Local;
        let known = self
            .hosts
            .state(&host)
            .and_then(|state| state.project_with_directory(&directory))
            .map(str::to_owned);
        match known {
            Some(id) => {
                let target = TileTarget::Project(host, ProjectView::Project(id));
                self.click_tile(&target, window, cx);
            }
            None => self.connections.send(
                &host,
                HostRequest::AddProject {
                    name: project_name(&directory),
                    directory,
                },
            ),
        }
    }

    /// "New Session in Project...": lists the Projects, and the choice starts
    /// the session. Without a Project it asks for a folder.
    pub(super) fn choose_project_for_session(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let entries = menu::project_entries(&self.hosts);
        if entries.is_empty() {
            return self.choose_project_folder(window, cx);
        }
        let metrics = self.theme.metrics();
        self.context_menu = Some(OpenMenu {
            position: point(
                nomux_sidebar::rail_width(&self.theme),
                metrics.control_height * 2.0,
            ),
            entries,
        });
        cx.notify();
    }

    /// Asks "Kill session ...?" in a dialog of the system. Only the answer
    /// "Kill session" ends the session.
    fn confirm_kill(&mut self, session: SessionRef, window: &mut Window, cx: &mut Context<Self>) {
        let home = self.home.as_deref().filter(|_| session.host.is_local());
        let Some(name) = self
            .hosts
            .state(&session.host)
            .and_then(|state| sidebar::session_label(state, &session.id, home))
        else {
            return;
        };
        let answer = window.prompt(
            PromptLevel::Warning,
            &menu::kill_question(&name),
            Some(menu::KILL_DETAIL),
            &["Cancel", "Kill session"],
            cx,
        );
        cx.spawn_in(window, async move |workbench, cx| {
            if answer.await == Ok(KILL_ANSWER) {
                let _ = workbench.update_in(cx, |workbench, window, cx| {
                    workbench.kill_session(session, window, cx);
                });
            }
        })
        .detach();
    }

    fn kill_session(&mut self, session: SessionRef, window: &mut Window, cx: &mut Context<Self>) {
        self.tabs.tabs_mut().close(&session);
        self.follow_active_tab(window, cx);
        self.connections
            .send(&session.host, HostRequest::KillSession { id: session.id });
    }

    /// Asks "Remove the host ...?" in a dialog of the system. Only the
    /// answer "Remove host" removes it. No session ends.
    fn confirm_remove_host(&mut self, host: HostId, window: &mut Window, cx: &mut Context<Self>) {
        let answer = window.prompt(
            PromptLevel::Warning,
            &menu::remove_host_question(&self.hosts.display_name(&host)),
            Some(menu::REMOVE_HOST_DETAIL),
            &["Cancel", "Remove host"],
            cx,
        );
        cx.spawn_in(window, async move |workbench, cx| {
            if answer.await == Ok(KILL_ANSWER) {
                let _ = workbench.update_in(cx, |workbench, window, cx| {
                    workbench.remove_host(&host, window, cx);
                });
            }
        })
        .detach();
    }

    /// Asks "Trust this key?" in a dialog of the system. The question repeats
    /// the fingerprint. Only the answer "Trust key" sends it to the host
    /// thread, which adds the key to the known hosts of the user.
    pub(super) fn confirm_trust_key(
        &mut self,
        host: HostId,
        fingerprint: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let answer = window.prompt(
            PromptLevel::Warning,
            &menu::trust_key_question(&self.hosts.display_name(&host), &fingerprint),
            Some(menu::TRUST_KEY_DETAIL),
            &["Cancel", "Trust key"],
            cx,
        );
        cx.spawn_in(window, async move |workbench, cx| {
            if answer.await == Ok(KILL_ANSWER) {
                let _ = workbench.update(cx, |workbench, _| {
                    workbench
                        .connections
                        .send(&host, HostRequest::TrustKey { fingerprint });
                });
            }
        })
        .detach();
    }

    /// Shows the dialog that asks for the SSH destination of a new host.
    pub(super) fn open_add_host(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let workbench = cx.entity().downgrade();
        let on_submit: SubmitHandler = {
            let workbench = workbench.clone();
            Rc::new(move |destination, window, cx| {
                let workbench = workbench.clone();
                window.defer(cx, move |window, cx| {
                    let _ = workbench.update(cx, |workbench, cx| {
                        workbench.finish_add_host(destination, window, cx);
                    });
                });
            })
        };
        let on_cancel: CancelHandler = Rc::new(move |window, cx| {
            let workbench = workbench.clone();
            window.defer(cx, move |window, cx| {
                let _ = workbench.update(cx, |workbench, cx| workbench.close_add_host(window, cx));
            });
        });
        let theme = self.theme;
        let dialog = cx.new(|cx| AddHostDialog::new(theme, (on_submit, on_cancel), cx));
        window.focus(&dialog.focus_handle(cx), cx);
        self.add_host = Some(dialog);
        cx.notify();
    }

    /// The user agreed: adds the host and shows it.
    fn finish_add_host(
        &mut self,
        destination: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(host) = destination.as_deref().and_then(HostId::remote) else {
            return;
        };
        self.close_add_host(window, cx);
        if self.start_remote(host.clone(), window, cx) {
            self.save_hosts(cx);
        }
        self.selection.select_host(host, &self.hosts);
        self.refresh(window, cx);
    }

    fn close_add_host(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.add_host = None;
        match self.tabs.active_terminal() {
            Some(terminal) => window.focus(&terminal.focus_handle(cx), cx),
            None => window.focus(&self.focus, cx),
        }
        cx.notify();
    }

    /// Shows the dialog that asks for the new name of a session.
    fn ask_new_name(
        &mut self,
        reference: &SessionRef,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(session) = self.hosts.session(reference) else {
            return;
        };
        let current = session.name.clone().unwrap_or_default();
        let workbench = cx.entity().downgrade();
        let reference = reference.clone();
        let on_submit: SubmitHandler = Rc::new(move |name, window, cx| {
            let workbench = workbench.clone();
            let reference = reference.clone();
            window.defer(cx, move |window, cx| {
                let _ = workbench.update(cx, |workbench, cx| {
                    workbench.finish_rename(reference, name, window, cx);
                });
            });
        });
        self.show_rename(&current, DialogText::session(), on_submit, window, cx);
    }

    /// Shows the dialog that asks for the new name of a remote host. The
    /// dialog shows the address of the host.
    fn ask_host_name(&mut self, host: &HostId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(address) = host.destination() else {
            return;
        };
        let text = DialogText::host(address);
        let current = self.hosts.display_name(host);
        let workbench = cx.entity().downgrade();
        let host = host.clone();
        let on_submit: SubmitHandler = Rc::new(move |name, window, cx| {
            let workbench = workbench.clone();
            let host = host.clone();
            window.defer(cx, move |window, cx| {
                let _ = workbench.update(cx, |workbench, cx| {
                    workbench.finish_host_rename(&host, name, window, cx);
                });
            });
        });
        self.show_rename(&current, text, on_submit, window, cx);
    }

    fn show_rename(
        &mut self,
        current: &str,
        text: DialogText,
        on_submit: SubmitHandler,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let workbench = cx.entity().downgrade();
        let on_cancel: CancelHandler = Rc::new(move |window, cx| {
            let workbench = workbench.clone();
            window.defer(cx, move |window, cx| {
                let _ = workbench.update(cx, |workbench, cx| workbench.close_rename(window, cx));
            });
        });
        let theme = self.theme;
        let dialog =
            cx.new(|cx| RenameDialog::new(theme, current, text, (on_submit, on_cancel), cx));
        window.focus(&dialog.focus_handle(cx), cx);
        self.rename = Some(dialog);
        cx.notify();
    }

    fn finish_rename(
        &mut self,
        session: SessionRef,
        name: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_rename(window, cx);
        self.connections.send(
            &session.host,
            HostRequest::RenameSession {
                id: session.id,
                name,
            },
        );
    }

    fn finish_host_rename(
        &mut self,
        host: &HostId,
        name: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_rename(window, cx);
        if self.hosts.rename(host, name.as_deref().unwrap_or_default()) {
            self.save_hosts(cx);
            self.refresh(window, cx);
        }
    }

    /// Closes the dialog and gives the focus back to the terminal.
    fn close_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.rename = None;
        match self.tabs.active_terminal() {
            Some(terminal) => window.focus(&terminal.focus_handle(cx), cx),
            None => window.focus(&self.focus, cx),
        }
        cx.notify();
    }

    /// A request or the connection failed. Before the first list of the
    /// sessions the main area says it; after it, a dialog of the system
    /// does, because the main area shows a terminal.
    pub(super) fn report_failure(
        &mut self,
        message: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.loaded {
            self.failure = Some(message);
            return;
        }
        drop(window.prompt(PromptLevel::Warning, "nomux", Some(&message), &["OK"], cx));
    }
}

/// The index of "Kill session" in the answers of the question.
const KILL_ANSWER: usize = 1;

#[cfg(feature = "frame-capture")]
impl Workbench {
    fn first_worktree_path(&self) -> Option<String> {
        let id = self.selection.project().and_then(ProjectView::project_id)?;
        self.hosts
            .state(self.selection.host())?
            .worktrees_of(id)
            .first()
            .map(|worktree| worktree.path.clone())
    }

    /// Closes each worktree of the shown Project for the picture of the
    /// capture mode.
    pub fn close_worktrees_for_capture(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.selection.project().and_then(ProjectView::project_id) else {
            return;
        };
        let host = self.selection.host().clone();
        let Some(state) = self.hosts.state(&host) else {
            return;
        };
        let paths: Vec<String> = state
            .worktrees_of(id)
            .iter()
            .map(|worktree| worktree.path.clone())
            .collect();
        for path in paths {
            if self.selection.is_worktree_open(&host, &path) {
                self.selection.toggle_worktree(&host, &path);
            }
        }
        self.refresh(window, cx);
    }

    /// Shows the notice of a failed update for the picture of the capture
    /// mode.
    pub fn show_update_failure_for_capture(&mut self, cx: &mut Context<Self>) {
        self.update_notice
            .update(cx, |notice, cx| notice.show_failure_for_capture(cx));
    }

    /// Opens a setup for the picture of the capture mode.
    pub fn open_setup_for_capture(
        &mut self,
        step: crate::capture::CaptureSetup,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.onboarding.update(cx, |setup, cx| {
            setup.open_for_capture(step, window, cx);
        });
    }

    /// Opens a context menu for the picture of the capture mode.
    pub fn open_menu_for_capture(
        &mut self,
        which: crate::capture::CaptureMenu,
        cx: &mut Context<Self>,
    ) {
        use crate::capture::CaptureMenu;

        let rail = nomux_sidebar::rail_width(&self.theme);
        let bar = crate::tab_bar::tab_bar_height(&self.theme);
        let row = self.theme.metrics().row_height;
        let active = self.tabs.tabs().active().cloned();
        let (target, position) = match which {
            CaptureMenu::Session => {
                let Some(id) = self.selection.session() else {
                    return;
                };
                let session = SessionRef::on(self.selection.host().clone(), id);
                let has_tab = self.tabs.tabs().sessions().contains(&session);
                (
                    MenuTarget::Session { session, has_tab },
                    point(rail + row * 3.0, bar + row),
                )
            }
            CaptureMenu::Tab => {
                let Some(session) = active else {
                    return;
                };
                let tab_count = self.tabs.tabs().sessions().len();
                (
                    MenuTarget::Tab { session, tab_count },
                    point(rail + row * 11.0, bar / 2.0),
                )
            }
            CaptureMenu::Worktree => {
                let Some(path) = self.first_worktree_path() else {
                    return;
                };
                (
                    MenuTarget::Worktree {
                        host: self.selection.host().clone(),
                        path,
                    },
                    point(rail + row * 3.0, bar + row),
                )
            }
            CaptureMenu::Project => {
                let Some(id) = self
                    .selection
                    .project()
                    .and_then(ProjectView::project_id)
                    .map(str::to_owned)
                else {
                    return;
                };
                (
                    MenuTarget::Project(ProjectRef {
                        host: self.selection.host().clone(),
                        id,
                    }),
                    point(rail, bar),
                )
            }
        };
        self.open_context_menu(&target, position, cx);
    }

    /// Opens the dialog that renames the first session for the picture of
    /// the capture mode.
    pub fn open_rename_for_capture(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let first = self
            .hosts
            .local()
            .state
            .shown_sessions()
            .next()
            .map(|s| SessionRef::local(&s.id));
        if let Some(session) = first {
            self.ask_new_name(&session, window, cx);
        }
    }

    /// Opens the dialog that adds a host for the picture of the capture mode.
    pub fn open_add_host_for_capture(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_add_host(window, cx);
    }

    /// Selects the first remote host for the picture of the capture mode.
    pub fn select_remote_host_for_capture(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let remote = self
            .hosts
            .iter()
            .map(|entry| entry.id.clone())
            .find(|id| !id.is_local());
        if let Some(host) = remote {
            self.selection.select_host(host, &self.hosts);
            self.refresh(window, cx);
        }
    }
}
