//! The card of a host whose key the client refuses. An unknown key shows the
//! key type, the fingerprint and the command that adds the key by hand; the
//! caller adds the button that trusts it. A changed key shows the file and
//! the line with the other key, and the card has no way to accept it.

use gpui::{
    ClipboardItem, Div, ElementId, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div,
};
use nomux_desktop_model::HostKeyProblem;
use nomux_desktop_theme::{ColorToken, DesktopTheme, LengthToken, TextStyle};

use crate::card;

/// The card for the host `name` with the refused key `problem`, and
/// `actions`, the buttons below the lines.
pub(crate) fn card(
    theme: &DesktopTheme,
    name: &str,
    problem: &HostKeyProblem,
    actions: impl IntoElement,
) -> impl IntoElement {
    let (headline, note, lines) = match problem {
        HostKeyProblem::Unknown(key) => (
            format!("Check the key of {name}"),
            "The host sent this key. Compare the fingerprint with the key of the host. If it is \
             correct, trust it here. Or run the command in a terminal and answer yes, then try \
             again."
                .to_owned(),
            vec![
                line(theme, "Key type", &key.key_type, None),
                line(
                    theme,
                    "Fingerprint",
                    &key.fingerprint,
                    Some("copy-fingerprint"),
                ),
                line(theme, "Command", &key.accept_command, Some("copy-command")),
            ],
        ),
        HostKeyProblem::Changed(key) => (
            format!("The key of {name} changed"),
            "nomux refuses this host and never accepts a changed key. Someone may be between you \
             and the host. If you know that the host has a new key, remove the line below from \
             the file yourself, then try again."
                .to_owned(),
            vec![
                line(theme, "Key type", &key.key_type, None),
                line(theme, "New fingerprint", &key.fingerprint, None),
                line(
                    theme,
                    "Other key in",
                    &format!("{}, line {}", key.file, key.line),
                    Some("copy-known-hosts-line"),
                ),
            ],
        ),
    };
    let lines = div()
        .flex()
        .flex_col()
        .gap(theme.length(LengthToken::Space2))
        .w(theme.length(LengthToken::Space4) * 30.0)
        .children(lines);
    card::frame(theme, headline)
        .child(card::note(theme, note))
        .child(lines)
        .child(actions)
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
