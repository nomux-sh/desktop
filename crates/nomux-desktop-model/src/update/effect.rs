//! What the update does to the sessions, in words for the user.

use crate::version::Version;

/// What happens to `sessions` running sessions. The update of the app and
/// the replacement of the daemon end no session: each session runs in a
/// holder that the daemon and the app do not own.
#[must_use]
pub fn session_effect(sessions: usize) -> String {
    match sessions {
        0 => "No session is running.".to_owned(),
        1 => "Your session keeps running.".to_owned(),
        count => format!("All {count} sessions keep running."),
    }
}

/// The text that the app shows before it replaces itself.
#[must_use]
pub fn confirmation_text(version: Version, sessions: usize) -> String {
    format!(
        "nomux {version} replaces this app, and the app starts again.\n\n{}",
        session_effect(sessions)
    )
}
