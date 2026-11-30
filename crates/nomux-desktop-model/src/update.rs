//! The rules of the update of the application, without I/O.
//!
//! - [`Release`] and [`newest`]: which published release is a newer version
//!   for the running app.
//! - [`CheckSchedule`]: when the app asks for releases: at most once in 24
//!   hours.
//! - [`UpdateSettings`]: the switch of the check in the settings file.
//! - [`expected_checksum`] and [`checksum_matches`]: the check of a
//!   downloaded file against `SHA256SUMS`.
//! - [`session_effect`] and [`confirmation_text`]: what the update does to
//!   the sessions, as the app tells it before it does anything.

mod checksum;
mod effect;
mod release;
mod schedule;
mod settings;

pub use checksum::{checksum_matches, expected_checksum};
pub use effect::{confirmation_text, session_effect};
pub use release::{Asset, Release, image_name, newest};
pub use schedule::{CHECK_INTERVAL, CheckSchedule};
pub use settings::UpdateSettings;
