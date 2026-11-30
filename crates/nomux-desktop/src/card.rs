//! The card that tells the user why the window cannot show its content, and
//! offers the one action that helps: a daemon that is too old, or a lost
//! connection to the daemon.

use gpui::{Div, IntoElement, ParentElement, Styled, div};
use nomux_desktop_theme::{ColorToken, DesktopTheme, LengthToken, TextStyle};

/// The card: a headline, a detail and an action.
pub(crate) fn card(
    theme: &DesktopTheme,
    headline: String,
    detail: String,
    action: impl IntoElement,
) -> impl IntoElement {
    let font = theme.font(TextStyle::Title);
    let meta = theme.font(TextStyle::Meta);
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(theme.length(LengthToken::Space2))
        .p(theme.length(LengthToken::Space4))
        .bg(theme.color(ColorToken::SurfaceRaised))
        .border(theme.length(LengthToken::LineWidth))
        .border_color(theme.color(ColorToken::LineHairline))
        .child(
            div()
                .font_family(font.family)
                .font_weight(font.weight)
                .text_size(theme.font_size(TextStyle::Title))
                .text_color(theme.color(ColorToken::TextPrimary))
                .child(headline),
        )
        .child(
            div()
                .max_w(theme.length(LengthToken::Space4) * 24.0)
                .font_family(meta.family)
                .text_size(theme.font_size(TextStyle::Meta))
                .text_color(theme.color(ColorToken::TextMuted))
                .text_center()
                .child(detail),
        )
        .child(action)
}

/// A full area of the window that centers `content` on the base surface.
pub(crate) fn page(theme: &DesktopTheme, content: impl IntoElement) -> Div {
    div()
        .flex_1()
        .h_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .bg(theme.color(ColorToken::SurfaceBase))
        .child(content)
}

/// A layer over the area of its parent that centers `content`. The parent
/// must be positioned.
pub(crate) fn layer(content: impl IntoElement) -> Div {
    div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .child(content)
}

/// A layer over the area of its parent that dims what is below it: the
/// surface of the theme, see-through.
pub(crate) fn dimming(theme: &DesktopTheme) -> Div {
    let mut color = theme.color(ColorToken::SurfaceBase);
    color.a = DIMMING_ALPHA;
    div().absolute().top_0().left_0().size_full().bg(color)
}

/// The opacity of the dimming: the last screen stays readable under the
/// card.
const DIMMING_ALPHA: f32 = 0.7;
