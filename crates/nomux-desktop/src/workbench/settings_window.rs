//! The settings window of the workbench: opens it, and applies a change of
//! a setting to the running app.

use gpui::{
    AppContext, Context, Subscription, TitlebarOptions, Window, WindowBounds, WindowHandle,
    WindowOptions, px, size,
};

use super::Workbench;
use crate::settings;
use crate::settings_window::{Event, SettingsWindow};

/// The size of the settings window, in logical pixels.
const SIZE: (f32, f32) = (560.0, 640.0);

/// The open settings window, and the subscription to what it asks for.
pub(super) struct OpenSettingsWindow {
    handle: WindowHandle<SettingsWindow>,
    _subscription: Subscription,
}

impl Workbench {
    /// Opens the settings window, or brings the open one to the front.
    pub(super) fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(open) = &self.settings_window
            && open
                .handle
                .update(cx, |_, window, _| window.activate_window())
                .is_ok()
        {
            return;
        }
        let theme = self.theme;
        let view = cx.new(|cx| SettingsWindow::new(theme, self.onboarding.clone(), cx));
        let subscription =
            cx.subscribe_in(&view, window, |workbench, _, event: &Event, window, cx| {
                workbench.settings_window_asks(event, window, cx);
            });
        let bounds = gpui::Bounds::centered(None, size(px(SIZE.0), px(SIZE.1)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions {
                title: Some("Settings".into()),
                ..TitlebarOptions::default()
            }),
            app_id: Some("sh.nomux.desktop".to_owned()),
            ..WindowOptions::default()
        };
        match cx.open_window(options, |_, _| view) {
            Ok(handle) => {
                self.settings_window = Some(OpenSettingsWindow {
                    handle,
                    _subscription: subscription,
                });
            }
            Err(error) => eprintln!("nomux-desktop: the settings window cannot open: {error}"),
        }
    }

    /// The dialogs of the app show over the main window: it comes to the
    /// front for a request of the settings window.
    fn settings_window_asks(&mut self, event: &Event, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            Event::Changed => self.apply_settings(window, cx),
            Event::CheckForUpdates => {
                window.activate_window();
                self.update_notice
                    .update(cx, |notice, cx| notice.check_now(window, cx));
            }
            Event::SetUpAgent(program) => {
                window.activate_window();
                self.onboarding
                    .update(cx, |onboarding, cx| onboarding.open(program, window, cx));
            }
        }
    }

    /// Reads the settings file again and gives each part its new value.
    fn apply_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for notifier in self.notifiers.values_mut() {
            notifier.set_settings(settings::notifications());
        }
        let check = settings::updates().check;
        self.update_notice
            .update(cx, |notice, cx| notice.set_automatic_check(check, cx));
        self.appearance = self.fixed_appearance.or_chosen(settings::appearance());
        self.follow_appearance(window, cx);
    }

    /// Gives the theme of the workbench to the settings window.
    pub(super) fn share_theme(&self, cx: &mut Context<Self>) {
        let theme = self.theme;
        if let Some(open) = &self.settings_window {
            let _ = open
                .handle
                .update(cx, |view, _, cx| view.set_theme(theme, cx));
        }
    }
}

#[cfg(feature = "frame-capture")]
impl Workbench {
    /// Opens the settings window for the picture of the capture mode, and
    /// returns it.
    pub fn open_settings_for_capture(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<gpui::AnyWindowHandle> {
        self.open_settings(window, cx);
        self.settings_window.as_ref().map(|open| open.handle.into())
    }
}
