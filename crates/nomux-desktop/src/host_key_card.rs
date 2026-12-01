//! The card of a host whose key is not known: the key type, the fingerprint
//! and the command each on a line of their own, a button that copies the
//! fingerprint and one that copies the command, and the button that tries
//! again. The user runs the command in a terminal; the window never accepts
//! a key.

use gpui::{
    ClipboardItem, Div, ElementId, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div,
};
use nomux_desktop_model::UnknownHostKey;
use nomux_desktop_theme::{ColorToken, DesktopTheme, LengthToken, TextStyle};

use crate::card;

/// The card for the host `name` with the key `key`, and `try_again`, the
/// button that connects again.
pub(crate) fn card(
    theme: &DesktopTheme,
    name: &str,
    key: &UnknownHostKey,
    try_again: impl IntoElement,
) -> impl IntoElement {
    let lines = div()
        .flex()
        .flex_col()
        .gap(theme.length(LengthToken::Space2))
        .w(theme.length(LengthToken::Space4) * 30.0)
        .child(line(theme, "Key type", &key.key_type, None))
        .child(line(
            theme,
            "Fingerprint",
            &key.fingerprint,
            Some("copy-fingerprint"),
        ))
        .child(line(
            theme,
            "Command",
            &key.accept_command,
            Some("copy-command"),
        ));
    card::frame(theme, format!("Check the key of {name}"))
        .child(card::note(
            theme,
            "The host sent this key. Compare the fingerprint with the key of the host. If it is \
             correct, run the command in a terminal and answer yes. Then try again."
                .to_owned(),
        ))
        .child(lines)
        .child(try_again)
}

/// A label, the value under it in the monospace font, and a Copy button
/// when `copy` has an identifier.
fn line(theme: &DesktopTheme, label: &str, value: &str, copy: Option<&'static str>) -> Div {
    let meta = theme.font(TextStyle::Meta);
    let code = theme.font(TextStyle::Code);
    let text = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .child(
            div()
                .font_family(meta.family)
                .text_size(theme.font_size(TextStyle::Meta))
                .text_color(theme.color(ColorToken::TextMuted))
                .child(label.to_owned()),
        )
        .child(
            div()
                .font_family(code.family)
                .text_size(theme.font_size(TextStyle::Code))
                .text_color(theme.color(ColorToken::TextPrimary))
                .child(value.to_owned()),
        );
    let row = div()
        .flex()
        .items_center()
        .gap(theme.length(LengthToken::Space2))
        .child(text);
    match copy {
        Some(id) => row.child(copy_button(theme, id, value)),
        None => row,
    }
}

fn copy_button(theme: &DesktopTheme, id: &'static str, value: &str) -> impl IntoElement {
    let value = value.to_owned();
    nomux_sidebar::button(theme, "Copy")
        .id(ElementId::Name(id.into()))
        .flex_none()
        .on_click(move |_, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(value.clone())))
}
