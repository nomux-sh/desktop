//! The capture mode: the option `--capture <file>`, only in a build with the
//! feature `frame-capture`. The client waits until a row of the terminal tab
//! shows text, renders the frame of the window to an image, writes it as PNG and
//! ends.
//!
//! GPUI renders a window to an image only with its `test-support` feature,
//! thus a release package never has this mode.
//!
//! The option `--capture-menu session|tab|project|worktree` opens the context
//! menu of the first row, the active tab, the first Project tile or the first
//! worktree row before the frame, because a screenshot of the screen is not
//! possible without a permission. The option `--capture-close-worktrees`
//! closes each worktree before the frame. The option `--capture-wait <seconds>`
//! waits before the frame, for a person or a script that clicks in the window.
//! The option `--capture-setup intro|review|agent` opens the setup of the
//! worktrees to its introduction, or to its review of the permissions, or the
//! setup of the agent status to its review, before the frame. The option
//! `--capture-rename` opens the dialog that renames the first session. The
//! option `--capture-add-host` opens the dialog that adds a host. The option
//! `--capture-remote-host` selects the first remote host. The
//! option `--capture-update-failure` shows the notice of a failed update.
//!
//! The option `--capture-settings` opens the settings window before the
//! frame, and the frame is the one of the settings window.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use gpui::{AnyWindowHandle, AsyncWindowContext, Entity};

use crate::terminal_tab::TerminalTab;

/// The context menu that the frame shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptureMenu {
    /// The menu of the selected Session row.
    Session,
    /// The menu of the active tab.
    Tab,
    /// The menu of the tile of the shown Project.
    Project,
    /// The menu of the first worktree row.
    Worktree,
}

impl CaptureMenu {
    /// The menu that a word of the command line names.
    #[must_use]
    pub fn parse(word: &str) -> Option<Self> {
        match word {
            "session" => Some(Self::Session),
            "tab" => Some(Self::Tab),
            "project" => Some(Self::Project),
            "worktree" => Some(Self::Worktree),
            _ => None,
        }
    }
}

/// The step of a setup that the frame shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptureSetup {
    /// The introduction of the worktrees.
    Intro,
    /// The review of the permissions of the worktrees.
    Review,
    /// The review of the change to the settings file of the agent tool.
    Agent,
}

impl CaptureSetup {
    /// The step that a word of the command line names.
    #[must_use]
    pub fn parse(word: &str) -> Option<Self> {
        match word {
            "intro" => Some(Self::Intro),
            "review" => Some(Self::Review),
            "agent" => Some(Self::Agent),
            _ => None,
        }
    }
}

/// The longest wait for the text of a session.
const TIMEOUT: Duration = Duration::from_secs(20);
/// The time after the first text, for the frames that follow it.
const SETTLE: Duration = Duration::from_secs(1);

/// Waits for the text of `tab`, calls `before_frame`, waits `wait` more,
/// writes the frame to `file` and ends the application. The frame is the one of
/// the window that `before_frame` returns, or else the one of the main window.
pub async fn run(
    file: PathBuf,
    tab: impl Fn(&mut AsyncWindowContext) -> Option<Entity<TerminalTab>>,
    before_frame: impl FnOnce(&mut AsyncWindowContext) -> Option<AnyWindowHandle>,
    wait: Duration,
    cx: &mut AsyncWindowContext,
) {
    let started = Instant::now();
    while started.elapsed() < TIMEOUT {
        let shown = tab(cx).is_some_and(|tab| {
            tab.read_with(cx, |tab, _| {
                let snapshot = tab.snapshot();
                (0..snapshot.screen_rows())
                    .any(|row| snapshot.row(row).iter().any(|cell| cell.character != ' '))
            })
        });
        if shown {
            break;
        }
        cx.background_executor()
            .timer(Duration::from_millis(50))
            .await;
    }
    let shown = before_frame(cx);
    cx.background_executor().timer(SETTLE + wait).await;
    let image = match shown {
        Some(handle) => cx
            .update(|_, cx| handle.update(cx, |_, window, _| window.render_to_image()))
            .and_then(|image| image),
        None => cx.update(|window, _| window.render_to_image()),
    };
    match image {
        Ok(Ok(image)) => {
            if let Err(error) = image.save(&file) {
                eprintln!("nomux-desktop: cannot write {}: {error}", file.display());
            }
        }
        Ok(Err(error)) => eprintln!("nomux-desktop: the frame cannot be rendered: {error}"),
        Err(error) => eprintln!("nomux-desktop: the window is gone: {error}"),
    }
    let _ = cx.update(|_, cx| cx.quit());
}
