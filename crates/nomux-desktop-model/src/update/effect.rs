//! What the update does to the sessions, in words for the user.

use crate::version::Version;

/// What happens to `sessions` running sessions, `None` if the number is not
/// known. The update of the app and
/// the replacement of the daemon end no session: each session runs in a
/// holder that the daemon and the app do not own.
#[must_use]
pub fn session_effect(sessions: Option<usize>) -> String {
    match sessions {
        None => "The number of sessions is not known. Your sessions keep running.".to_owned(),
        Some(0) => "No session is running.".to_owned(),
        Some(1) => "Your session keeps running.".to_owned(),
        Some(count) => format!("All {count} sessions keep running."),
    }
}

/// The text that the app shows before it replaces itself.
#[must_use]
pub fn confirmation_text(version: Version, sessions: Option<usize>) -> String {
    format!(
        "nomux {version} replaces this app, and the app starts again.\n\n{}",
        session_effect(sessions)
    )
}
