//! The setup of the status of an agent tool, in the window: the offer, the
//! hint on a row, the introduction, the review of the change and its Apply.
//!
//! The rules and the steps are `nomux_desktop_model::agent_onboarding`. This
//! module has the view, the saved choice "Not now", and the thread that
//! talks to the daemon ([`worker`]). Nothing here writes a file of a tool:
//! the thread writes it only for Apply.

mod search;
mod view;
mod worker;

use std::path::PathBuf;

use gpui::{Context, EventEmitter, FocusHandle, Focusable, Task, Window};
use nomux_desktop_model::agent_onboarding::{AgentTool, Dismissed, Flow, Onboarding, ToolStatus};
use nomux_desktop_theme::DesktopTheme;

use crate::tab_state;
use worker::{Request, Update, Worker};

/// The state of the setup changed. The window shows its content again.
pub(crate) struct Changed {
    /// The dialog was open and is closed: the window takes the focus back.
    pub(crate) dialog_closed: bool,
}

pub(crate) struct AgentOnboarding {
    theme: DesktopTheme,
    model: Onboarding,
    choices_path: Option<PathBuf>,
    worker: Option<Worker>,
    nomux_on_search_path: bool,
    focus: FocusHandle,
    _updates: Option<Task<()>>,
}

impl EventEmitter<Changed> for AgentOnboarding {}

impl Focusable for AgentOnboarding {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl AgentOnboarding {
    /// The setup with the choices that the user saved. It looks at nothing
    /// before [`start`](Self::start).
    pub(crate) fn new(theme: DesktopTheme, cx: &mut Context<Self>) -> Self {
        let choices_path = tab_state::path().map(|path| path.with_file_name("agent-onboarding"));
        let dismissed = choices_path
            .as_deref()
            .and_then(|path| std::fs::read_to_string(path).ok())
            .map_or_else(Dismissed::default, |text| Dismissed::from_text(&text));
        Self {
            theme,
            model: Onboarding::new(dismissed),
            choices_path,
            worker: None,
            nomux_on_search_path: true,
            focus: cx.focus_handle(),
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
        if let (Some(text), Some(path)) = (self.model.undo_not_now(tool), self.choices_path.clone())
        {
            save(path, text, cx);
        }
        cx.notify();
    }

    /// Looks at the tools on this computer. Call it when the daemon runs:
    /// the thread connects to it and does not start it.
    pub(crate) fn start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.worker.is_some() {
            return;
        }
        let (worker, mut updates) = match Worker::start() {
            Ok(started) => started,
            Err(error) => {
                eprintln!("nomux-desktop: cannot start the agent setup thread: {error}");
                return;
            }
        };
        self._updates = Some(cx.spawn_in(window, async move |onboarding, cx| {
            while let Some(update) = updates.recv().await {
                let taken = onboarding.update_in(cx, |onboarding, window, cx| {
                    onboarding.take(update, window, cx);
                });
                if taken.is_err() {
                    return;
                }
            }
        }));
        worker.send(Request::Check);
        self.worker = Some(worker);
    }

    /// Opens the introduction of the setup of `program`.
    pub(crate) fn open(&mut self, program: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.change(window, cx, |model| model.open(program));
    }

    fn take(&mut self, update: Update, window: &mut Window, cx: &mut Context<Self>) {
        match &update {
            Update::NomuxOnSearchPath(found) => {
                self.nomux_on_search_path = *found;
                cx.notify();
                return;
            }
            Update::Failed(message) if !matches!(self.model.flow(), Flow::Working(_)) => {
                eprintln!("nomux-desktop: agent setup: {message}");
            }
            _ => {}
        }
        self.change(window, cx, |model| match update {
            Update::Facts(facts) => {
                for (tool, facts) in facts {
                    model.set_facts(tool, facts);
                }
            }
            Update::Planned { path, diff } => model.review(path, diff),
            Update::Applied => model.finish(),
            Update::Failed(message) => model.fail(message),
            Update::NomuxOnSearchPath(_) => {}
        });
    }

    fn confirm(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut tool = None;
        self.change(window, cx, |model| tool = model.confirm());
        self.send_for(tool, Request::Plan);
    }

    fn apply(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut tool = None;
        self.change(window, cx, |model| tool = model.apply());
        self.send_for(tool, Request::Apply);
    }

    fn cancel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.change(window, cx, Onboarding::cancel);
    }

    /// The user does not want the offer for `tool`. The choice is saved.
    fn not_now(&mut self, tool: &'static AgentTool, window: &mut Window, cx: &mut Context<Self>) {
        let mut text = None;
        self.change(window, cx, |model| text = model.not_now(tool));
        if let (Some(text), Some(path)) = (text, self.choices_path.clone()) {
            save(path, text, cx);
        }
    }

    fn send_for(
        &self,
        tool: Option<&'static AgentTool>,
        request: fn(&'static AgentTool) -> Request,
    ) {
        if let (Some(tool), Some(worker)) = (tool, &self.worker) {
            worker.send(request(tool));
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
        edit(&mut self.model);
        let is_open = self.dialog_is_open();
        if is_open && !was_open {
            window.focus(&self.focus, cx);
        }
        cx.emit(Changed {
            dialog_closed: was_open && !is_open,
        });
        cx.notify();
    }

    /// `true` while a dialog of the setup is over the window.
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
