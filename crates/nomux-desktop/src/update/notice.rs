//! The quiet line of the window that tells about a newer version, the one
//! timer of the check, and the steps of the update.

use std::path::PathBuf;

use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, PromptLevel, Render,
    StatefulInteractiveElement, Styled, Task, Window, div,
};
use nomux_desktop_model::update::{CheckSchedule, Release, confirmation_text, newest};
use nomux_desktop_theme::{ColorToken, DesktopTheme, LengthToken, TextStyle};

use tokio::sync::oneshot;

use super::source::Source;
use super::{download, install, releases};
use crate::host_connection::{HostConnection, HostRequest};
use crate::settings;
use crate::workbench::now_ms;

/// The answer of the dialog that starts the update.
const UPDATE_NOW: usize = 0;

/// Where the update is.
enum Phase {
    /// No newer version is known.
    Idle,
    /// A newer release exists.
    Available(Release),
    /// The update runs; the user cannot start another one.
    Working {
        release: Release,
        step: &'static str,
    },
    /// The update stopped. The release stays for a second try.
    Failed { release: Release, message: String },
}

/// The view of the notice. The workbench shows it below the main area.
pub(crate) struct UpdateNotice {
    theme: DesktopTheme,
    source: Option<Source>,
    schedule: CheckSchedule,
    phase: Phase,
    connection: HostConnection,
    /// The timer of the check. It does not exist when the settings turn the
    /// check off.
    timer: Option<Task<()>>,
}

impl UpdateNotice {
    /// The notice. It starts the first check at once, in the background, if
    /// the settings allow it.
    pub(crate) fn new(
        theme: DesktopTheme,
        connection: HostConnection,
        cx: &mut Context<Self>,
    ) -> Self {
        let source = Source::from_environment()
            .map_err(|reason| eprintln!("nomux-desktop: no update check: {reason}"))
            .ok();
        let enabled = settings::updates().check && source.is_some();
        let timer = enabled.then(|| Self::start_timer(cx));
        Self {
            theme,
            source,
            schedule: CheckSchedule::new(),
            phase: Phase::Idle,
            connection,
            timer,
        }
    }

    /// Starts or stops the automatic check, as the settings say. A check
    /// that runs continues.
    pub(crate) fn set_automatic_check(&mut self, on: bool, cx: &mut Context<Self>) {
        let on = on && self.source.is_some();
        if on != self.timer.is_some() {
            self.timer = on.then(|| Self::start_timer(cx));
        }
    }

    pub(crate) fn set_theme(&mut self, theme: DesktopTheme, cx: &mut Context<Self>) {
        self.theme = theme;
        cx.notify();
    }

    /// The one timer: checks when a check is due, then sleeps until the next
    /// one is due. A check that the user asked for moves the next one.
    fn start_timer(cx: &mut Context<Self>) -> Task<()> {
        cx.spawn(async move |notice, cx| {
            loop {
                let wait = notice.update(cx, |notice, _| notice.schedule.wait(now_ms()));
                let Ok(wait) = wait else { return };
                if !wait.is_zero() {
                    cx.background_executor().timer(wait).await;
                    continue;
                }
                let source = notice.update(cx, |notice, _| {
                    notice.schedule.record(now_ms());
                    notice.source.clone()
                });
                let Ok(Some(source)) = source else { return };
                let found = cx
                    .background_executor()
                    .spawn(async move { releases::fetch(&source) })
                    .await;
                let shown = notice.update(cx, |notice, cx| match found {
                    Ok(list) => {
                        notice.show_newest(&list, cx);
                    }
                    Err(reason) => eprintln!("nomux-desktop: update check failed: {reason}"),
                });
                if shown.is_err() {
                    return;
                }
            }
        })
    }

    /// "Check for Updates...": asks now, also when the settings turn the
    /// automatic check off, and tells the result in a dialog.
    pub(crate) fn check_now(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(source) = self.source.clone() else {
            drop(window.prompt(
                PromptLevel::Warning,
                "nomux",
                Some("The version of this app is not readable."),
                &["OK"],
                cx,
            ));
            return;
        };
        self.schedule.record(now_ms());
        let running = source.running;
        cx.spawn_in(window, async move |notice, cx| {
            let found = cx
                .background_executor()
                .spawn(async move { releases::fetch(&source) })
                .await;
            let _ = notice.update_in(cx, |notice, window, cx| {
                let message = match found {
                    Ok(list) if notice.show_newest(&list, cx) => return,
                    Ok(_) => format!("nomux {running} is the newest version."),
                    Err(reason) => reason,
                };
                drop(window.prompt(PromptLevel::Info, "nomux", Some(&message), &["OK"], cx));
            });
        })
        .detach();
    }

    /// Shows the newest release of `list` if it is newer than this app and
    /// no update runs. Returns `true` if a newer release is known.
    fn show_newest(&mut self, list: &[Release], cx: &mut Context<Self>) -> bool {
        let Some(running) = self.source.as_ref().map(|source| source.running) else {
            return false;
        };
        let Some(release) = newest(list, running) else {
            return false;
        };
        if matches!(self.phase, Phase::Idle | Phase::Available(_)) {
            self.phase = Phase::Available(release.clone());
            cx.notify();
        }
        true
    }

    /// The button "Update". Linux has no self-replace: it opens the release
    /// page. macOS says what happens to the sessions and asks.
    fn press_update(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let release = match &self.phase {
            Phase::Available(release) | Phase::Failed { release, .. } => release.clone(),
            Phase::Idle | Phase::Working { .. } => return,
        };
        if !cfg!(target_os = "macos") {
            cx.open_url(&release.notes_url);
            return;
        }
        let (reply, count) = oneshot::channel();
        self.connection.send(HostRequest::CountSessions(reply));
        cx.spawn_in(window, async move |notice, cx| {
            let sessions = count.await.ok().flatten();
            let Ok(answer) = notice.update_in(cx, |_, window, cx| {
                window.prompt(
                    PromptLevel::Info,
                    &format!("Update to nomux {}?", release.version),
                    Some(&confirmation_text(release.version, sessions)),
                    &["Update now", "Later"],
                    cx,
                )
            }) else {
                return;
            };
            if answer.await == Ok(UPDATE_NOW) {
                let _ = notice.update(cx, |notice, cx| notice.begin(release, cx));
            }
        })
        .detach();
    }

    /// Downloads and verifies the image, then replaces the app. The two
    /// steps run on the background executor; the window stays usable.
    fn begin(&mut self, release: Release, cx: &mut Context<Self>) {
        let Some(source) = self.source.clone() else {
            return;
        };
        let version = release.version;
        let installing = release.clone();
        self.set_step(release.clone(), "Downloading", cx);
        cx.spawn(async move |notice, cx| {
            let directory =
                std::env::temp_dir().join(format!("nomux-update-{}", std::process::id()));
            let for_download = directory.clone();
            let image = cx
                .background_executor()
                .spawn(async move {
                    make_directory(&for_download)
                        .and_then(|()| download::fetch_image(&source, &release, &for_download))
                })
                .await;
            let outcome = match image {
                Ok(image) => {
                    let _ = notice.update(cx, |notice, cx| {
                        notice.set_step(installing, "Installing", cx)
                    });
                    cx.background_executor()
                        .spawn(async move { install::replace_app(&image, version) })
                        .await
                }
                Err(reason) => Err(reason),
            };
            if let Err(error) = std::fs::remove_dir_all(&directory) {
                eprintln!(
                    "nomux-desktop: cannot remove {}: {error}",
                    directory.display()
                );
            }
            let _ = notice.update(cx, |notice, cx| notice.finish(outcome, cx));
        })
        .detach();
    }

    fn set_step(&mut self, release: Release, step: &'static str, cx: &mut Context<Self>) {
        self.phase = Phase::Working { release, step };
        cx.notify();
    }

    /// The new app runs: this app ends. The sessions continue in the daemon.
    fn finish(&mut self, outcome: Result<(), String>, cx: &mut Context<Self>) {
        match outcome {
            Ok(()) => cx.quit(),
            Err(message) => {
                self.phase = failed(std::mem::replace(&mut self.phase, Phase::Idle), message);
                cx.notify();
            }
        }
    }

    /// A failed update with the longest reason that the app makes, for the
    /// picture of the capture mode.
    #[cfg(feature = "frame-capture")]
    pub(crate) fn show_failure_for_capture(&mut self, cx: &mut Context<Self>) {
        self.phase = Phase::Failed {
            release: Release {
                version: nomux_desktop_model::Version::parse("9.9.9").expect("version"),
                notes_url: String::new(),
                prerelease: false,
                assets: Vec::new(),
            },
            message: "The checksum of nomux-9.9.9-macos-arm64.dmg does not match SHA256SUMS. \
                      The file was deleted. The app was not changed."
                .to_owned(),
        };
        cx.notify();
    }

    fn line(&self, text: String, release: Option<&Release>, cx: &mut Context<Self>) -> AnyElement {
        let theme = &self.theme;
        let meta = theme.font(TextStyle::Meta);
        let gap = theme.length(LengthToken::Space2);
        let metrics = theme.metrics();
        let notes = release.map(|release| release.notes_url.clone());
        div()
            .flex_none()
            .w_full()
            .min_h(metrics.control_height + theme.length(LengthToken::Space1) * 2.0)
            .py(theme.length(LengthToken::Space1))
            .px(metrics.padding)
            .flex()
            .items_center()
            .gap(gap)
            .border_t(theme.length(LengthToken::LineWidth))
            .border_color(theme.color(ColorToken::LineDivider))
            .bg(theme.color(ColorToken::SurfaceSunken))
            .font_family(meta.family)
            .text_size(theme.font_size(TextStyle::Meta))
            .text_color(theme.color(ColorToken::TextSecondary))
            .child(div().min_w_0().child(text))
            .children(notes.map(|url| {
                div()
                    .id("update-notes")
                    .flex_none()
                    .cursor_pointer()
                    .underline()
                    .child("Release notes")
                    .on_click(move |_, _, cx| cx.open_url(&url))
            }))
            .child(div().flex_1())
            .children(release.map(|_| {
                nomux_sidebar::button(theme, update_label())
                    .id("update-button")
                    .flex_none()
                    .on_click(cx.listener(|notice, _, window, cx| notice.press_update(window, cx)))
            }))
            .into_any_element()
    }
}

/// The phase after a failed update: the release stays for a second try.
fn failed(phase: Phase, message: String) -> Phase {
    match phase {
        Phase::Available(release)
        | Phase::Working { release, .. }
        | Phase::Failed { release, .. } => Phase::Failed { release, message },
        Phase::Idle => Phase::Idle,
    }
}

/// The label of the button: macOS replaces the app, Linux opens the page.
fn update_label() -> &'static str {
    if cfg!(target_os = "macos") {
        "Update"
    } else {
        "Open release page"
    }
}

fn make_directory(path: &PathBuf) -> Result<(), String> {
    std::fs::create_dir_all(path).map_err(|error| {
        format!(
            "The update cannot save a file in {}: {error}",
            path.display()
        )
    })
}

impl Render for UpdateNotice {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        match &self.phase {
            Phase::Idle => div().into_any_element(),
            Phase::Available(release) => {
                let text = format!("nomux {} is available.", release.version);
                self.line(text, Some(&release.clone()), cx)
            }
            Phase::Working { release, step } => {
                self.line(format!("{step} nomux {}...", release.version), None, cx)
            }
            Phase::Failed { release, message } => {
                let text = format!("The update to {} failed. {message}", release.version);
                self.line(text, Some(&release.clone()), cx)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release() -> Release {
        Release {
            version: nomux_desktop_model::Version::parse("0.1.3").expect("version"),
            notes_url: "https://example.org/notes".to_owned(),
            prerelease: false,
            assets: Vec::new(),
        }
    }

    #[test]
    fn an_error_while_the_update_works_shows_the_reason_and_keeps_the_release() {
        let working = Phase::Working {
            release: release(),
            step: "Downloading",
        };
        let Phase::Failed { release, message } = failed(working, "The checksum differs.".into())
        else {
            panic!("the update did not fail");
        };
        assert_eq!(release.version.to_string(), "0.1.3");
        assert_eq!(message, "The checksum differs.");
    }
}
