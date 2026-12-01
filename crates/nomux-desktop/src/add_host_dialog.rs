//! The dialog that adds a remote host: one line with the SSH destination in
//! a modal dialog, and the words that say what the host gets. The button
//! that connects is the consent of the user. Enter connects, Escape cancels.

use gpui::{
    App, ClipboardItem, Context, FocusHandle, Focusable, InteractiveElement, IntoElement,
    KeyDownEvent, ParentElement, Render, StatefulInteractiveElement, Styled, Window, div,
};
use nomux_desktop_model::LineEditor;
use nomux_desktop_theme::{ColorToken, DesktopTheme, LengthToken, TextStyle};

use crate::modal;

use crate::rename_dialog::{CancelHandler, SubmitHandler};

/// What the dialog says before the user connects.
const CONSENT: &str = "Adding the host connects to it. If nomux is missing there or older, nomux \
    copies its programs (about 5 MB) to ~/.nomux/bin on the host. Sessions that run on the host \
    keep running. The app keeps the host current later and does not ask again. nomux stores no \
    password: it signs in with your SSH agent and your keys.";

pub(crate) struct AddHostDialog {
    theme: DesktopTheme,
    editor: LineEditor,
    focus: FocusHandle,
    add: FocusHandle,
    cancel: FocusHandle,
    on_submit: SubmitHandler,
    on_cancel: CancelHandler,
}

impl AddHostDialog {
    pub(crate) fn new(
        theme: DesktopTheme,
        handlers: (SubmitHandler, CancelHandler),
        cx: &mut Context<Self>,
    ) -> Self {
        let (on_submit, on_cancel) = handlers;
        Self {
            theme,
            editor: LineEditor::new(""),
            focus: cx.focus_handle(),
            add: cx.focus_handle(),
            cancel: cx.focus_handle(),
            on_submit,
            on_cancel,
        }
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let keystroke = &event.keystroke;
        match keystroke.key.as_str() {
            "enter" => {
                // A focused button would also click on the release of Enter.
                window.prevent_default();
                self.submit(window, cx);
            }
            "escape" => (self.on_cancel)(window, cx),
            "tab" => {
                let order = [&self.focus, &self.cancel, &self.add];
                modal::move_focus(&order, keystroke.modifiers.shift, window, cx);
            }
            _ if !self.focus.is_focused(window) => {}
            "backspace" => self.editor.backspace(),
            "delete" => self.editor.delete(),
            "left" => self.editor.left(),
            "right" => self.editor.right(),
            "home" => self.editor.home(),
            "end" => self.editor.end(),
            "v" if keystroke.modifiers.secondary(cx) => self.paste(cx),
            _ if keystroke.modifiers.secondary(cx) => return,
            _ => match &keystroke.key_char {
                Some(text) => self.editor.insert(text),
                None => return,
            },
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let destination = self.editor.text().trim();
        let destination = (!destination.is_empty()).then(|| destination.to_owned());
        (self.on_submit)(destination, window, cx);
    }

    fn paste(&mut self, cx: &mut Context<Self>) {
        if let Some(text) = cx
            .read_from_clipboard()
            .and_then(|item: ClipboardItem| item.text())
        {
            self.editor.insert(&text);
        }
    }
}

impl Focusable for AddHostDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for AddHostDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = &self.theme;
        let metrics = theme.metrics();
        let (before, after) = self.editor.split();
        let cursor = div()
            .w(theme.length(LengthToken::FocusRingWidth))
            .h(theme.length(LengthToken::SizeIcon))
            .bg(theme.color(ColorToken::Accent));
        let line = modal::text(theme, TextStyle::Row, ColorToken::TextPrimary)
            .flex()
            .items_center()
            .h(metrics.control_height)
            .px(metrics.padding)
            .rounded(theme.length(LengthToken::RadiusButton))
            .bg(theme.color(ColorToken::SurfaceSunken))
            .overflow_hidden()
            .whitespace_nowrap()
            .child(before.to_owned())
            .child(cursor)
            .child(after.to_owned());
        let hint = modal::text(theme, TextStyle::Meta, ColorToken::TextMuted)
            .child("user@host, a Host of your ~/.ssh/config, or ssh://user@host:port. Enter adds. Escape cancels.");
        let buttons = modal::button_row(
            theme,
            modal::primary_button(
                theme,
                "add-host-submit",
                "Add and install if needed",
                &self.add,
            )
            .on_click(cx.listener(|dialog, _, window, cx| dialog.submit(window, cx))),
            Some(
                modal::secondary_button(theme, "add-host-cancel", "Cancel", &self.cancel)
                    .on_click(cx.listener(|dialog, _, window, cx| (dialog.on_cancel)(window, cx))),
            ),
        );
        let body = div()
            .flex()
            .flex_col()
            .gap(theme.length(LengthToken::Space2))
            .child(line)
            .child(hint)
            .child(modal::text(theme, TextStyle::Meta, ColorToken::TextSecondary).child(CONSENT))
            .child(buttons);
        modal::modal(theme, "add-host-dialog", "Add host", body)
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key_down))
    }
}
