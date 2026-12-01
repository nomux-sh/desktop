//! The setups in the window: the offer, the hint on a row, the
//! introduction, the review of the change and its Apply. A setup is the
//! status of an agent tool, or the worktrees of the Projects.
//!
//! The rules and the steps are `nomux_desktop_model::onboarding`. This
//! module has the view, the saved choices, and the thread that talks to the
//! daemon ([`worker`]). Nothing here installs, grants or writes a file: the
//! thread does it only for Apply.

mod git_view;
mod search;
mod view;
mod worker;

use std::path::PathBuf;

use gpui::{Context, EventEmitter, FocusHandle, Focusable, Task, Window};
use nomux_desktop_model::onboarding::{
    AgentTool, Change, Choices, Flow, Offer, Onboarding, Subject, ToolStatus,
};
use nomux_desktop_theme::DesktopTheme;

use crate::tab_state;
use worker::{GitRequest, Plan, Request, Update, Worker};

/// The state of a setup changed. The window shows its content again.
pub(crate) struct Changed {
    /// The dialog was open and is closed: the window takes the focus back.
    pub(crate) dialog_closed: bool,
    /// The host has a new worktree source: the window loads the worktrees
    /// again.
    pub(crate) worktrees_changed: bool,
}

pub(crate) struct Setup {
    theme: DesktopTheme,
    model: Onboarding,
    choices_path: Option<PathBuf>,
    worker: Option<Worker>,
    nomux_on_search_path: bool,
    focus: FocusHandle,
    controls: Controls,
    _updates: Option<Task<()>>,
}

/// The controls of a dialog that take the focus.
struct Controls {
    check_box: FocusHandle,
    primary: FocusHandle,
    secondary: FocusHandle,
}

impl Controls {
    fn new(cx: &mut Context<Setup>) -> Self {
        Self {
            check_box: cx.focus_handle(),
            primary: cx.focus_handle(),
            secondary: cx.focus_handle(),
        }
    }
}

impl EventEmitter<Changed> for Setup {}

impl Focusable for Setup {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Setup {
    /// The setups with the choices that the user saved. It looks at nothing
    /// before [`start`](Self::start).
    pub(crate) fn new(theme: DesktopTheme, cx: &mut Context<Self>) -> Self {
        let choices_path = tab_state::path().map(|path| path.with_file_name("agent-onboarding"));
        let choices = choices_path
            .as_deref()
            .and_then(|path| std::fs::read_to_string(path).ok())
            .map_or_else(Choices::default, |text| Choices::from_text(&text));
        Self {
            theme,
            model: Onboarding::new(choices),
            choices_path,
            worker: None,
            nomux_on_search_path: true,
            focus: cx.focus_handle(),
            controls: Controls::new(cx),
            _updates: None,
        }
    }

    pub(crate) fn set_theme(&mut self, theme: DesktopTheme, cx: &mut Context<Self>) {
        self.theme = theme;
        cx.notify();
    }

    /// The programs whose status is not set up, for the hint on the rows.
    pub(crate) fn unset_programs(&self) -> Vec<&'static str> {
        self.model.unset_programs()
    }

    /// What the settings window says about `tool`.
    pub(crate) fn status(&self, tool: &AgentTool) -> ToolStatus {
        self.model.status(tool)
    }

    /// The user takes back "Not now" for `tool`: the offer comes back. The
    /// choice is saved.
    pub(crate) fn undo_not_now(&mut self, tool: &AgentTool, cx: &mut Context<Self>) {
        if self.model.undo_not_now(tool).is_some() {
            self.save_choices(cx);
        }
        cx.notify();
    }

    /// Looks at the tools and at the worktree source. Call it when the
    /// daemon runs: the thread connects to it and does not start it.
    pub(crate) fn start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.worker.is_some() {
            return;
        }
        let (worker, mut updates) = match Worker::start() {
            Ok(started) => started,
            Err(error) => {
                eprintln!("nomux-desktop: cannot start the setup thread: {error}");
                return;
            }
        };
        self._updates = Some(cx.spawn_in(window, async move |setup, cx| {
            while let Some(update) = updates.recv().await {
                let taken = setup.update_in(cx, |setup, window, cx| {
                    setup.take(update, window, cx);
                });
                if taken.is_err() {
                    return;
                }
            }
        }));
        worker.send(Request::Check);
        self.worker = Some(worker);
    }

    /// Looks again: the Projects changed.
    pub(crate) fn check_again(&self) {
        if let Some(worker) = &self.worker {
            worker.send(Request::Check);
        }
    }

    /// Opens the introduction of the setup of `program`.
    pub(crate) fn open(&mut self, program: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.change(window, cx, |model| model.open(program));
    }

    fn open_offer(&mut self, offer: &Offer, window: &mut Window, cx: &mut Context<Self>) {
        match offer {
            Offer::Agent(tool) => self.open(tool.program, window, cx),
            Offer::Git { .. } => self.change(window, cx, Onboarding::open_git),
        }
    }

    /// Opens a setup to `step` for the picture of the capture mode.
    #[cfg(feature = "frame-capture")]
    pub(crate) fn open_for_capture(
        &mut self,
        step: crate::capture::CaptureSetup,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use crate::capture::CaptureSetup;
        match step {
            CaptureSetup::Agent => self.open("claude", window, cx),
            CaptureSetup::Intro | CaptureSetup::Review => {
                self.change(window, cx, Onboarding::open_git);
            }
        }
        if step != CaptureSetup::Intro {
            self.confirm(window, cx);
        }
    }

    fn take(&mut self, update: Update, window: &mut Window, cx: &mut Context<Self>) {
        match &update {
            Update::NomuxOnSearchPath(found) => {
                self.nomux_on_search_path = *found;
                cx.notify();
                return;
            }
            Update::Failed(message) if !matches!(self.model.flow(), Flow::Working(_)) => {
                eprintln!("nomux-desktop: setup: {message}");
            }
            _ => {}
        }
        let worktrees_changed = matches!(update, Update::Applied(Subject::Git));
        self.change(window, cx, |model| match update {
            Update::Facts(facts) => {
                for (tool, facts) in facts {
                    model.set_facts(tool, facts);
                }
            }
            Update::GitFacts(facts) => model.set_git_facts(facts),
            Update::Planned(Change::Settings { path, diff }) => model.review(path, diff),
            Update::Planned(Change::Permissions(plan)) => model.review_git(plan),
            Update::Applied(_) => model.finish(),
            Update::Failed(message) => model.fail(message),
            Update::NomuxOnSearchPath(_) => {}
        });
        if worktrees_changed {
            cx.emit(Changed {
                dialog_closed: false,
                worktrees_changed: true,
            });
        }
        self.grant_at_once_if_due();
    }

    /// A Project that the user wants granted at once: no dialog, because the
    /// user chose it when the user read the permissions.
    fn grant_at_once_if_due(&mut self) {
        if !self.model.automatic_grant_due() {
            return;
        }
        let (facts, _, _) = self.model.git_request();
        let request = GitRequest {
            facts,
            projects: self.model.automatic_projects(),
            also_for_later_projects: true,
        };
        if let Some(worker) = &self.worker {
            worker.send(Request::GrantAtOnce(request));
        }
    }

    fn confirm(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut subject = None;
        self.change(window, cx, |model| subject = model.confirm());
        let plan = match subject {
            Some(Subject::Agent(tool)) => Plan::Agent(tool),
            Some(Subject::Git) => {
                let (facts, projects, also_for_later_projects) = self.model.git_request();
                Plan::Git(GitRequest {
                    facts,
                    projects,
                    also_for_later_projects,
                })
            }
            None => return,
        };
        if let Some(worker) = &self.worker {
            worker.send(Request::Plan(plan));
        }
    }

    fn apply(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut subject = None;
        self.change(window, cx, |model| subject = model.apply());
        let Some(subject) = subject else {
            return;
        };
        if subject == Subject::Git {
            self.save_choices(cx);
        }
        if let Some(worker) = &self.worker {
            worker.send(Request::Apply(subject));
        }
    }

    fn toggle_also_for_later_projects(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.change(window, cx, Onboarding::toggle_also_for_later_projects);
    }

    fn cancel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.change(window, cx, Onboarding::cancel);
    }

    /// The user does not want the offer. The choice is saved.
    fn not_now(&mut self, offer: &Offer, window: &mut Window, cx: &mut Context<Self>) {
        let mut text = None;
        self.change(window, cx, |model| {
            text = match offer {
                Offer::Agent(tool) => model.not_now(tool),
                Offer::Git { .. } => model.not_now_git(),
            };
        });
        if text.is_some() {
            self.save_choices(cx);
        }
    }

    fn save_choices(&self, cx: &gpui::App) {
        if let Some(path) = self.choices_path.clone() {
            save(path, self.model.choices_text(), cx);
        }
    }

    /// Runs `edit` on the model and tells the window if the dialog closed.
    fn change(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        edit: impl FnOnce(&mut Onboarding),
    ) {
        let was_open = self.dialog_is_open();
        let step = std::mem::discriminant(self.model.flow());
        edit(&mut self.model);
        let is_open = self.dialog_is_open();
        if is_open && step != std::mem::discriminant(self.model.flow()) {
            // Each step has other controls: the focus starts at the dialog.
            window.focus(&self.focus, cx);
        }
        cx.emit(Changed {
            dialog_closed: was_open && !is_open,
            worktrees_changed: false,
        });
        cx.notify();
    }

    /// `true` while a dialog of a setup is over the window.
    pub(crate) fn dialog_is_open(&self) -> bool {
        *self.model.flow() != Flow::Idle
    }
}

/// Writes the saved choices on a background thread. A failure is printed:
/// the choice holds for this run, and the offer comes back at the next start.
fn save(path: PathBuf, text: String, cx: &gpui::App) {
    cx.background_executor()
        .spawn(async move {
            let written = path
                .parent()
                .map_or(Ok(()), std::fs::create_dir_all)
                .and_then(|()| std::fs::write(&path, text));
            if let Err(error) = written {
                eprintln!("nomux-desktop: cannot write {}: {error}", path.display());
            }
        })
        .detach();
}
