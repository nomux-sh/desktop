//! The `nomux-desktop` binary.
//!
//! Options (not shown in a help text, for tests and measurements):
//!
//! - `--appearance dark|light`: a fixed theme instead of the theme of the
//!   system.
//! - `--reduce-motion`: no motion, also when the system setting allows it.
//! - `--window-size <width>x<height>`: the size of the window in logical
//!   pixels instead of 1280x800.
//! - `--measure <file>`: runs the measurement mode and writes its report
//!   to the file. `measure.rs` describes the scenario.
//! - `--update-started <file>`: for the app that an update starts. It
//!   writes its version to the file when its window has painted.
//! - `--capture <file>`: only in a build with the feature `frame-capture`.
//!   Writes the first frame with the text of a session to a PNG file and
//!   ends. `capture.rs` describes it.
//! - `--capture-wait <seconds>`: with `--capture`, waits before the frame.
//! - `--capture-menu session|tab|project|worktree`: with `--capture`, shows a
//!   context menu in the frame.
//! - `--capture-close-worktrees`: with `--capture`, closes each worktree in
//!   the frame.
//! - `--capture-wait <seconds>`: with `--capture`, waits before the frame.
//! - `--capture-settings`: with `--capture`, the frame is the settings
//!   window.
//! - `--capture-setup intro|review|agent`: with `--capture`, opens a setup in
//!   the frame.
//! - `--capture-rename`: with `--capture`, opens the dialog that renames the
//!   first session in the frame.
//! - `--capture-add-host`: with `--capture`, opens the dialog that adds a
//!   host in the frame.
//! - `--capture-remote-host`: with `--capture`, selects the first remote
//!   host, so that the frame shows its card.

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Instant;

use gpui::App;
use nomux_desktop::measure::Measurement;
use nomux_desktop::{Appearance, fonts};

struct Options {
    appearance: Appearance,
    reduce_motion: bool,
    window_size: (f32, f32),
    measure: Option<PathBuf>,
    update_started: Option<PathBuf>,
    #[cfg(feature = "frame-capture")]
    capture: Option<PathBuf>,
    #[cfg(feature = "frame-capture")]
    capture_menu: Option<nomux_desktop::capture::CaptureMenu>,
    #[cfg(feature = "frame-capture")]
    capture_close_worktrees: bool,
    #[cfg(feature = "frame-capture")]
    capture_settings: bool,
    #[cfg(feature = "frame-capture")]
    capture_wait: std::time::Duration,
    #[cfg(feature = "frame-capture")]
    capture_setup: Option<nomux_desktop::capture::CaptureSetup>,
    #[cfg(feature = "frame-capture")]
    capture_rename: bool,
    #[cfg(feature = "frame-capture")]
    capture_add_host: bool,
    #[cfg(feature = "frame-capture")]
    capture_remote_host: bool,
    #[cfg(feature = "frame-capture")]
    capture_update_failure: bool,
}

fn parse_options() -> Result<Options, String> {
    let mut options = Options {
        appearance: Appearance::System,
        reduce_motion: false,
        window_size: nomux_desktop::WINDOW_SIZE,
        measure: None,
        update_started: None,
        #[cfg(feature = "frame-capture")]
        capture: None,
        #[cfg(feature = "frame-capture")]
        capture_menu: None,
        #[cfg(feature = "frame-capture")]
        capture_close_worktrees: false,
        #[cfg(feature = "frame-capture")]
        capture_settings: false,
        #[cfg(feature = "frame-capture")]
        capture_wait: std::time::Duration::ZERO,
        #[cfg(feature = "frame-capture")]
        capture_setup: None,
        #[cfg(feature = "frame-capture")]
        capture_rename: false,
        #[cfg(feature = "frame-capture")]
        capture_add_host: false,
        #[cfg(feature = "frame-capture")]
        capture_remote_host: false,
        #[cfg(feature = "frame-capture")]
        capture_update_failure: false,
    };
    let mut arguments = std::env::args().skip(1);
    while let Some(argument) = arguments.next() {
        match argument.as_str() {
            "--appearance" => {
                options.appearance = match arguments.next().as_deref() {
                    Some("dark") => Appearance::Dark,
                    Some("light") => Appearance::Light,
                    _ => return Err("--appearance needs `dark` or `light`".to_owned()),
                };
            }
            "--reduce-motion" => options.reduce_motion = true,
            "--window-size" => {
                options.window_size = arguments
                    .next()
                    .as_deref()
                    .and_then(parse_window_size)
                    .ok_or("--window-size needs <width>x<height>, for example 1100x700")?;
            }
            "--measure" => {
                let path = arguments.next().ok_or("--measure needs a file")?;
                options.measure = Some(PathBuf::from(path));
            }
            nomux_desktop::STARTED_OPTION => {
                let path = arguments.next().ok_or("--update-started needs a file")?;
                options.update_started = Some(PathBuf::from(path));
            }
            #[cfg(feature = "frame-capture")]
            "--capture" => {
                let path = arguments.next().ok_or("--capture needs a file")?;
                options.capture = Some(PathBuf::from(path));
            }
            #[cfg(feature = "frame-capture")]
            "--capture-menu" => {
                options.capture_menu = Some(
                    arguments
                        .next()
                        .as_deref()
                        .and_then(nomux_desktop::capture::CaptureMenu::parse)
                        .ok_or("--capture-menu needs `session`, `tab`, `project` or `worktree`")?,
                );
            }
            #[cfg(feature = "frame-capture")]
            "--capture-close-worktrees" => options.capture_close_worktrees = true,
            #[cfg(feature = "frame-capture")]
            "--capture-settings" => options.capture_settings = true,
            #[cfg(feature = "frame-capture")]
            "--capture-wait" => {
                let seconds = arguments
                    .next()
                    .and_then(|text| text.parse().ok())
                    .ok_or("--capture-wait needs a number of seconds")?;
                options.capture_wait = std::time::Duration::from_secs(seconds);
            }
            #[cfg(feature = "frame-capture")]
            "--capture-rename" => options.capture_rename = true,
            #[cfg(feature = "frame-capture")]
            "--capture-remote-host" => options.capture_remote_host = true,
            #[cfg(feature = "frame-capture")]
            "--capture-add-host" => options.capture_add_host = true,
            #[cfg(feature = "frame-capture")]
            "--capture-update-failure" => options.capture_update_failure = true,
            #[cfg(feature = "frame-capture")]
            "--capture-setup" => {
                options.capture_setup = Some(
                    arguments
                        .next()
                        .as_deref()
                        .and_then(nomux_desktop::capture::CaptureSetup::parse)
                        .ok_or("--capture-setup needs `intro`, `review` or `agent`")?,
                );
            }
            other => return Err(format!("unknown argument `{other}`")),
        }
    }
    Ok(options)
}

/// `<width>x<height>` in logical pixels, each one at least 1.
fn parse_window_size(text: &str) -> Option<(f32, f32)> {
    let (width, height) = text.split_once('x')?;
    let width: u16 = width.parse().ok()?;
    let height: u16 = height.parse().ok()?;
    (width > 0 && height > 0).then(|| (f32::from(width), f32::from(height)))
}

fn main() -> ExitCode {
    let started = Instant::now();
    let options = match parse_options() {
        Ok(options) => options,
        Err(message) => {
            eprintln!("nomux-desktop: {message}");
            return ExitCode::FAILURE;
        }
    };
    let measurement = options
        .measure
        .map(|report| Measurement::new(report, started));
    gpui_platform::application().run(move |cx: &mut App| {
        if let Err(error) = fonts::load(cx) {
            eprintln!("nomux-desktop: the shipped fonts cannot be loaded: {error}");
        }
        cx.set_app_identity("sh.nomux.desktop", "nomux");
        nomux_desktop::bind_keys(cx);
        nomux_desktop::install_menus(cx);
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        let handle = match nomux_desktop::open_window(
            options.appearance,
            options.window_size,
            measurement.clone(),
            cx,
        ) {
            Ok(window) => window,
            Err(error) => {
                eprintln!("nomux-desktop: the window cannot open: {error}");
                cx.quit();
                return;
            }
        };
        if options.reduce_motion {
            cx.set_reduce_motion(true);
        } else {
            nomux_desktop::reduced_motion::follow_system(handle, cx);
        }
        if let Some(file) = options.update_started.clone() {
            let _ = handle.update(cx, |_, window, _| {
                nomux_desktop::confirm_start(file, window)
            });
        }
        #[cfg(feature = "frame-capture")]
        if let Some(file) = options.capture.clone() {
            let _ = handle.update(cx, |_, window, cx| {
                window
                    .spawn(cx, async move |cx| {
                        nomux_desktop::capture::run(
                            file,
                            move |cx| {
                                handle
                                    .read_with(cx, |workbench, _| workbench.tab().cloned())
                                    .ok()
                                    .flatten()
                            },
                            move |cx| {
                                if options.capture_close_worktrees {
                                    let _ = handle.update(cx, |workbench, window, cx| {
                                        workbench.close_worktrees_for_capture(window, cx);
                                    });
                                }
                                if let Some(step) = options.capture_setup {
                                    let _ = handle.update(cx, |workbench, window, cx| {
                                        workbench.open_setup_for_capture(step, window, cx);
                                    });
                                }
                                if options.capture_update_failure {
                                    let _ = handle.update(cx, |workbench, _, cx| {
                                        workbench.show_update_failure_for_capture(cx);
                                    });
                                }
                                if options.capture_rename {
                                    let _ = handle.update(cx, |workbench, window, cx| {
                                        workbench.open_rename_for_capture(window, cx);
                                    });
                                }
                                if options.capture_remote_host {
                                    let _ = handle.update(cx, |workbench, window, cx| {
                                        workbench.select_remote_host_for_capture(window, cx);
                                    });
                                }
                                if options.capture_add_host {
                                    let _ = handle.update(cx, |workbench, window, cx| {
                                        workbench.open_add_host_for_capture(window, cx);
                                    });
                                }
                                if let Some(menu) = options.capture_menu {
                                    let _ = handle.update(cx, |workbench, _, cx| {
                                        workbench.open_menu_for_capture(menu, cx);
                                    });
                                }
                                if options.capture_settings {
                                    return handle
                                        .update(cx, |workbench, window, cx| {
                                            workbench.open_settings_for_capture(window, cx)
                                        })
                                        .ok()
                                        .flatten();
                                }
                                None
                            },
                            options.capture_wait,
                            cx,
                        )
                        .await;
                    })
                    .detach();
            });
        }
        if let Some(measurement) = measurement {
            let _ = handle.update(cx, |_, window, cx| {
                window
                    .spawn(cx, async move |cx| {
                        measurement.run(handle, cx).await;
                    })
                    .detach();
            });
        }
        cx.activate(true);
    });
    ExitCode::SUCCESS
}
