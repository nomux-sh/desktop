//! The update of the application.
//!
//! - [`UpdateNotice`]: the view of the quiet line in the window, the check
//!   at the start and every 24 hours, and the steps of the update.
//! - `source`: where the releases are, and the overrides for a test.
//! - `curl`: the one transport. It sends no data except the address and a
//!   `User-Agent` with the version of the app.
//! - `releases`: the list of the releases of GitHub.
//! - `download`: the disk image of the release and its checksum.
//! - `install`: the replacement of the `.app` on macOS.
//!
//! The rules (which release is newer, when to check, what to tell the user)
//! are in `nomux_desktop_model::update`.

mod curl;
mod download;
mod install;
mod notice;
mod releases;
mod source;

pub use install::{STARTED_OPTION, confirm_start};
pub(crate) use notice::UpdateNotice;
