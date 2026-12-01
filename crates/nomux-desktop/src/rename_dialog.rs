//! The dialog that asks for the new name of a session or of a host: one line
//! of text in a modal dialog. Enter gives the name, Escape cancels, and an
//! empty line clears the name.

use std::rc::Rc;

use gpui::{
    App, ClipboardItem, Context, FocusHandle, Focusable, InteractiveElement, IntoElement,
    KeyDownEvent, ParentElement, Render, StatefulInteractiveElement, Styled, Window, div,
};
use nomux_desktop_model::LineEditor;
use nomux_desktop_theme::{ColorToken, DesktopTheme, LengthToken, TextStyle};

use crate::modal;

/// What the dialog tells its owner: the new name, or `None` to clear it.
pub(crate) type SubmitHandler = Rc<dyn Fn(Option<String>, &mut Window, &mut App)>;
/// The dialog was cancelled.
pub(crate) type CancelHandler = Rc<dyn Fn(&mut Window, &mut App)>;

/// The words of the dialog.
pub(crate) struct DialogText {
    pub(crate) title: &'static str,
    pub(crate) hint: &'static str,
    /// A line under the field, for example the address of a host.
    pub(crate) detail: Option<String>,
}

impl DialogText {
    pub(crate) fn session() -> Self {
        Self {
            title: "Rename session",
            hint: "Enter renames. Escape cancels. An empty name clears the name.",
            detail: None,
        }
    }

    /// The text for a host at `address`.
    pub(crate) fn host(address: &str) -> Self {
        Self {
            title: "Rename host",
            hint: "Enter renames. Escape cancels. An empty name gives the first name back.",
            detail: Some(format!("Address: {address}")),
        }
    }
}

pub(crate) struct RenameDialog {
    theme: DesktopTheme,
    text: DialogText,
    editor: LineEditor,
    focus: FocusHandle,
    rename: FocusHandle,
    cancel: FocusHandle,
    on_submit: SubmitHandler,
    on_cancel: CancelHandler,
}

impl RenameDialog {
    pub(crate) fn new(
        theme: DesktopTheme,
        name: &str,
        text: DialogText,
        handlers: (SubmitHandler, CancelHandler),
        cx: &mut Context<Self>,
    ) -> Self {
        let (on_submit, on_cancel) = handlers;
        Self {
            theme,
            text,
            editor: LineEditor::new(name),
            focus: cx.focus_handle(),
            rename: cx.focus_handle(),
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
                let order = [&self.focus, &self.cancel, &self.rename];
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
        let name = self.editor.text().trim();
        let name = (!name.is_empty()).then(|| name.to_owned());
        (self.on_submit)(name, window, cx);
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

impl Focusable for RenameDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for RenameDialog {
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
        let hint = modal::text(theme, TextStyle::Meta, ColorToken::TextMuted).child(self.text.hint);
        let detail = self.text.detail.clone().map(|detail| {
            modal::text(theme, TextStyle::Meta, ColorToken::TextSecondary).child(detail)
        });
        let buttons = modal::button_row(
            theme,
            modal::primary_button(theme, "rename-submit", "Rename", &self.rename)
                .on_click(cx.listener(|dialog, _, window, cx| dialog.submit(window, cx))),
            Some(
                modal::secondary_button(theme, "rename-cancel", "Cancel", &self.cancel)
                    .on_click(cx.listener(|dialog, _, window, cx| (dialog.on_cancel)(window, cx))),
            ),
        );
        let body = div()
            .flex()
            .flex_col()
            .gap(theme.length(LengthToken::Space2))
            .child(line)
            .children(detail)
            .child(hint)
            .child(buttons);
        modal::modal(theme, "rename-dialog", self.text.title, body)
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key_down))
    }
}
