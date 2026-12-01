//! The settings window: the values of the settings file, changed in the
//! window. A click writes the file at once, through [`settings::set`], and
//! tells the workbench with [`Event::Changed`]. The workbench applies the
//! new values to the running app.
//!
//! The window shows what the app reads: the appearance, the two kinds of
//! notification, the automatic check for updates, and the status of each
//! agent tool. The choice "Not now" of a tool is in its own file, and the
//! agent setup writes it.

mod view;

use gpui::{Context, Entity, EventEmitter, Subscription};
use nomux_desktop_model::appearance::Appearance;
use nomux_desktop_model::notification::NotificationSettings;
use nomux_desktop_model::update::UpdateSettings;
use nomux_desktop_theme::DesktopTheme;

use crate::agent_onboarding::AgentOnboarding;
use crate::settings;

/// What the window asks the workbench to do.
pub(crate) enum Event {
    /// A value of the settings file changed.
    Changed,
    /// The user asked to check for a newer version now.
    CheckForUpdates,
    /// The user asked to set up the status of the tool with this program
    /// name.
    SetUpAgent(&'static str),
}

/// The values of the settings file.
#[derive(Clone, Copy)]
struct Values {
    appearance: Appearance,
    notifications: NotificationSettings,
    updates: UpdateSettings,
}

impl Values {
    fn read() -> Self {
        Self {
            appearance: settings::appearance(),
            notifications: settings::notifications(),
            updates: settings::updates(),
        }
    }
}

pub(crate) struct SettingsWindow {
    theme: DesktopTheme,
    values: Values,
    onboarding: Entity<AgentOnboarding>,
    /// The reason that the last write failed.
    failure: Option<String>,
    _onboarding_changes: Subscription,
}

impl EventEmitter<Event> for SettingsWindow {}

impl SettingsWindow {
    /// The window content with the values that the file has now.
    pub(crate) fn new(
        theme: DesktopTheme,
        onboarding: Entity<AgentOnboarding>,
        cx: &mut Context<Self>,
    ) -> Self {
        let changes = cx.observe(&onboarding, |_, _, cx| cx.notify());
        Self {
            theme,
            values: Values::read(),
            onboarding,
            failure: None,
            _onboarding_changes: changes,
        }
    }

    pub(crate) fn set_theme(&mut self, theme: DesktopTheme, cx: &mut Context<Self>) {
        self.theme = theme;
        cx.notify();
    }

    /// Writes `value` for `key`, then reads the file again: a line that the
    /// user edited by hand is in the values too.
    fn change(&mut self, key: &str, value: &str, cx: &mut Context<Self>) {
        self.failure = settings::set(key, value)
            .err()
            .map(|error| format!("The settings file cannot be written: {error}"));
        self.values = Values::read();
        cx.emit(Event::Changed);
        cx.notify();
    }
}
