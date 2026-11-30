//! The transport of the update: the `curl` of the system.
//!
//! curl is on macOS and on each Linux that the client runs on, and it uses
//! the certificates of the system. It spares the client an HTTP stack and a
//! TLS library. The request carries no cookie and no identifier: its only
//! header besides the standard ones is `User-Agent: nomux-desktop/<version>`
//! and, for the list of releases, `Accept`.

use std::path::Path;
use std::process::Command;

use super::source::Source;

const USER_AGENT: &str = concat!("nomux-desktop/", env!("CARGO_PKG_VERSION"));

/// The text that `url` gives.
pub(super) fn fetch_text(source: &Source, url: &str) -> Result<String, String> {
    let mut command = base(source, url);
    command.args(["--max-time", "30"]);
    command.args(["--header", "Accept: application/vnd.github+json"]);
    let output = run(command)?;
    String::from_utf8(output).map_err(|_| format!("The answer of {url} is not text."))
}

/// Saves the file at `url` to `destination`. A download that stalls for 30
/// seconds stops.
pub(super) fn download(source: &Source, url: &str, destination: &Path) -> Result<(), String> {
    let mut command = base(source, url);
    command.args(["--speed-limit", "1000", "--speed-time", "30"]);
    command.arg("--output").arg(destination);
    run(command).map(drop)
}

fn base(source: &Source, url: &str) -> Command {
    let mut command = Command::new("curl");
    command.args(["--fail", "--silent", "--show-error", "--location"]);
    command.args(["--connect-timeout", "20"]);
    command.args(["--user-agent", USER_AGENT]);
    if source.https_only {
        command.args(["--proto", "=https", "--proto-redir", "=https"]);
    }
    command.args(["--url", url]);
    command
}

fn run(mut command: Command) -> Result<Vec<u8>, String> {
    let output = command.output().map_err(|error| {
        format!("The update needs the program curl, which did not start: {error}")
    })?;
    if output.status.success() {
        return Ok(output.stdout);
    }
    let reason = String::from_utf8_lossy(&output.stderr);
    Err(format!("Download failed: {}", reason.trim()))
}
