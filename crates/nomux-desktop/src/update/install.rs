//! The replacement of `nomux.app` on macOS.
//!
//! The steps, and what each failure leaves:
//!
//! 1. Copy the new app from the disk image to a folder next to the
//!    installed app, and verify its signature. A failure here changes
//!    nothing that the user has.
//! 2. Rename the installed app to a backup, and the new app to the place of
//!    the installed one. Both are renames in one folder: no half-written app.
//! 3. Start the new app, with the option `--update-started <file>`. It
//!    writes its version to the file when its window has painted. The old
//!    app waits for that. If the new app ends, shows another version or
//!    does not write the file in time, the old app stops it and puts the
//!    backup back.
//!
//! The app does not change the extended attributes of any file. A file that
//! `curl` downloads has no `com.apple.quarantine`, thus the new app starts
//! without the Gatekeeper prompt, and it was checked against `SHA256SUMS`.

use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use gpui::Window;
use nomux_desktop_model::Version;

/// The option of the new app that makes it confirm its start.
pub const STARTED_OPTION: &str = "--update-started";

/// For the new app: writes its version to `file` when its window has
/// painted. The old app waits for that file.
pub fn confirm_start(file: PathBuf, window: &mut Window) {
    window.on_next_frame(move |_, _| {
        if let Err(error) = std::fs::write(&file, env!("CARGO_PKG_VERSION")) {
            eprintln!("nomux-desktop: cannot write {}: {error}", file.display());
        }
    });
    window.refresh();
}

/// The time that the new app has to paint its window.
const START_TIMEOUT: Duration = Duration::from_secs(30);

/// The folder next to the installed app that holds the new app, the backup
/// and the file of the confirmation.
const WORK_FOLDER: &str = ".nomux-update";

/// Replaces the installed app with the one in the disk image `image`, and
/// starts it. Returns when the new app confirmed that it runs `version`.
pub(super) fn replace_app(image: &Path, version: Version) -> Result<(), String> {
    let app = installed_app()?;
    let work = app
        .parent()
        .ok_or("The app has no folder.")?
        .join(WORK_FOLDER);
    let backup = work.join("previous.app");
    let result = std::fs::remove_dir_all(&work)
        .or_else(ignore_missing)
        .map_err(|error| failure("clean the update folder", &work, &error))
        .and_then(|()| replace(&app, &work, &backup, image, version));
    // After a failure the backup is the only copy of the old app if it is
    // still there: then the folder stays.
    if (result.is_ok() || !backup.exists())
        && let Err(error) = std::fs::remove_dir_all(&work)
    {
        eprintln!("nomux-desktop: cannot remove {}: {error}", work.display());
    }
    result
}

fn replace(
    app: &Path,
    work: &Path,
    backup: &Path,
    image: &Path,
    version: Version,
) -> Result<(), String> {
    std::fs::create_dir(work).map_err(|error| failure("make the update folder", work, &error))?;
    let staged = stage(image, work)?;
    swap(app, &staged, backup)?;
    match start(app, &work.join("started"), version) {
        Ok(()) => Ok(()),
        Err(reason) => match restore(app, backup, work) {
            Ok(()) => Err(format!("{reason} The old app is back in its place.")),
            Err(error) => Err(format!(
                "{reason} The old app could not be put back ({error}). It is at {}.",
                backup.display()
            )),
        },
    }
}

/// The `.app` that runs this process.
fn installed_app() -> Result<PathBuf, String> {
    let executable = std::env::current_exe()
        .map_err(|error| format!("The place of the app is unknown: {error}"))?;
    let app = executable.ancestors().nth(3);
    let in_bundle = executable
        .parent()
        .is_some_and(|folder| folder.ends_with("Contents/MacOS"));
    match app {
        Some(app) if in_bundle && app.extension().is_some_and(|ext| ext == "app") => {
            Ok(app.to_path_buf())
        }
        _ => Err("This copy of nomux does not run from a nomux.app.".to_owned()),
    }
}

/// Copies the app out of the image and verifies its signature.
fn stage(image: &Path, work: &Path) -> Result<PathBuf, String> {
    let mount_point = work.join("image");
    std::fs::create_dir(&mount_point)
        .map_err(|error| failure("make the mount folder", &mount_point, &error))?;
    let staged = work.join("nomux.app");
    {
        let _mount = Mount::attach(image, &mount_point)?;
        run(Command::new("ditto")
            .arg(mount_point.join("nomux.app"))
            .arg(&staged))?;
    }
    run(Command::new("codesign")
        .args(["--verify", "--strict"])
        .arg(&staged))
    .map_err(|reason| format!("The signature of the new app is not valid. {reason}"))?;
    Ok(staged)
}

/// A mounted disk image. It is detached when the value ends.
struct Mount(PathBuf);

impl Mount {
    fn attach(image: &Path, mount_point: &Path) -> Result<Self, String> {
        run(Command::new("hdiutil")
            .args([
                "attach",
                "-nobrowse",
                "-readonly",
                "-noautoopen",
                "-mountpoint",
            ])
            .arg(mount_point)
            .arg(image))?;
        Ok(Self(mount_point.to_path_buf()))
    }
}

impl Drop for Mount {
    fn drop(&mut self) {
        if let Err(reason) = run(Command::new("hdiutil").arg("detach").arg(&self.0)) {
            eprintln!("nomux-desktop: cannot detach the disk image: {reason}");
        }
    }
}

/// The installed app becomes the backup, the staged app takes its place.
fn swap(app: &Path, staged: &Path, backup: &Path) -> Result<(), String> {
    std::fs::rename(app, backup).map_err(|error| failure("move the old app", app, &error))?;
    if let Err(error) = std::fs::rename(staged, app) {
        let reason = failure("put the new app in place", app, &error);
        return match std::fs::rename(backup, app) {
            Ok(()) => Err(reason),
            Err(back) => Err(format!(
                "{reason} The old app could not be put back ({back}). It is at {}.",
                backup.display()
            )),
        };
    }
    Ok(())
}

/// Puts the backup back and moves the failed app out of the way.
fn restore(app: &Path, backup: &Path, work: &Path) -> Result<(), std::io::Error> {
    std::fs::rename(app, work.join("failed.app"))?;
    std::fs::rename(backup, app)
}

/// Starts the new app and waits for its confirmation. The new app stays
/// alive on success; on a failure it is stopped.
fn start(app: &Path, started: &Path, version: Version) -> Result<(), String> {
    let executable = std::env::current_exe()
        .map_err(|error| format!("The place of the app is unknown: {error}"))?;
    let relative = executable
        .ancestors()
        .nth(3)
        .and_then(|old_app| executable.strip_prefix(old_app).ok())
        .ok_or("The place of the app is unknown.")?;
    let mut child = Command::new(app.join(relative))
        .arg(STARTED_OPTION)
        .arg(started)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        // The new app must not end with the terminal or the group of the old one.
        .process_group(0)
        .spawn()
        .map_err(|error| format!("The new app did not start: {error}."))?;
    let outcome = wait_for_confirmation(&mut child, started, version);
    if outcome.is_err() {
        let _ = child.kill();
        let _ = child.wait();
    }
    outcome
}

fn wait_for_confirmation(
    child: &mut Child,
    started: &Path,
    version: Version,
) -> Result<(), String> {
    let deadline = Instant::now() + START_TIMEOUT;
    loop {
        if let Ok(text) = std::fs::read_to_string(started) {
            return match Version::parse(&text) {
                Some(running) if running == version => Ok(()),
                _ => Err(format!(
                    "The new app is version {}, not {version}.",
                    text.trim()
                )),
            };
        }
        if let Ok(Some(status)) = child.try_wait() {
            return Err(format!("The new app ended at its start ({status})."));
        }
        if Instant::now() > deadline {
            return Err("The new app did not show its window in 30 seconds.".to_owned());
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

fn run(command: &mut Command) -> Result<(), String> {
    let program = command.get_program().to_string_lossy().into_owned();
    let output = command
        .output()
        .map_err(|error| format!("{program} did not start: {error}."))?;
    if output.status.success() {
        return Ok(());
    }
    let reason = String::from_utf8_lossy(&output.stderr);
    Err(format!("{program} failed: {}", reason.trim()))
}

fn failure(action: &str, path: &Path, error: &std::io::Error) -> String {
    format!(
        "The app cannot {action} ({}): {error}. Update by hand from the release page.",
        path.display()
    )
}

fn ignore_missing(error: std::io::Error) -> std::io::Result<()> {
    if error.kind() == std::io::ErrorKind::NotFound {
        Ok(())
    } else {
        Err(error)
    }
}
