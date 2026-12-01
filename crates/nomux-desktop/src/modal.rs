//! The modal dialog: a scrim over the whole window, the dialog in the centre
//! of the window, buttons in the order of the platform, and the keys that
//! keep the focus inside.

use gpui::{
    App, Div, ElementId, FocusHandle, Hsla, InteractiveElement, IntoElement, ParentElement,
    Stateful, Styled, Window, div, transparent_black,
};
use nomux_desktop_theme::{ColorToken, DesktopTheme, LengthToken, TextStyle};

/// The opacity of the scrim: the window stays readable under the dialog.
const SCRIM_ALPHA: f32 = 0.7;

/// The width of the dialog, in multiples of `space.4`.
const WIDTH_UNITS: f32 = 34.0;

/// The colour that dims what is below a dialog: the surface of the theme,
/// see-through. `nomux-theme` has no token for a scrim.
pub(crate) fn scrim_color(theme: &DesktopTheme) -> Hsla {
    let mut color = theme.color(ColorToken::SurfaceBase);
    color.a = SCRIM_ALPHA;
    color
}

/// The scrim over the whole window with the dialog in its centre. The scrim
/// takes each mouse event and does nothing with it. The owner tracks the
/// focus and the keys on the returned element.
pub(crate) fn modal(
    theme: &DesktopTheme,
    id: &'static str,
    title: &str,
    body: impl IntoElement,
) -> Stateful<Div> {
    let space_4 = theme.length(LengthToken::Space4);
    div()
        .id(id)
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .p(space_4)
        .bg(scrim_color(theme))
        .occlude()
        .child(
            div()
                .flex()
                .flex_col()
                .gap(theme.length(LengthToken::Space2))
                .w_full()
                .max_w(space_4 * WIDTH_UNITS)
                .p(theme.metrics().padding)
                .rounded(theme.length(LengthToken::RadiusRaised))
                .border(theme.length(LengthToken::LineWidth))
                .border_color(theme.color(ColorToken::LineDivider))
                .bg(theme.color(ColorToken::SurfaceRaised))
                .child(
                    text(theme, TextStyle::Title, ColorToken::TextPrimary).child(title.to_owned()),
                )
                .child(body),
        )
}

/// A line of text in a step of the type scale.
pub(crate) fn text(theme: &DesktopTheme, style: TextStyle, color: ColorToken) -> Div {
    let font = theme.font(style);
    div()
        .font_family(font.family)
        .font_weight(font.weight)
        .text_size(theme.font_size(style))
        .text_color(theme.color(color))
}

/// The button that the dialog is for: the accent fill.
pub(crate) fn primary_button(
    theme: &DesktopTheme,
    id: impl Into<ElementId>,
    label: &str,
    focus: &FocusHandle,
) -> Stateful<Div> {
    let accent = theme.color(ColorToken::Accent);
    let hover = accent.blend(theme.color(ColorToken::FillHover));
    focusable(
        theme,
        nomux_sidebar::button(theme, label)
            .bg(accent)
            .text_color(theme.color(ColorToken::TextOnAccent))
            .hover(move |style| style.bg(hover))
            .id(id),
        focus,
    )
    .cursor_pointer()
}

/// The other button: the flat fill of a control.
pub(crate) fn secondary_button(
    theme: &DesktopTheme,
    id: impl Into<ElementId>,
    label: &str,
    focus: &FocusHandle,
) -> Stateful<Div> {
    focusable(theme, nomux_sidebar::button(theme, label).id(id), focus).cursor_pointer()
}

/// The row of the two buttons. The primary button is at the right, except on
/// Windows.
pub(crate) fn button_row(
    theme: &DesktopTheme,
    primary: Stateful<Div>,
    secondary: Option<Stateful<Div>>,
) -> Div {
    let row = div()
        .flex()
        .justify_end()
        .gap(theme.length(LengthToken::Space2));
    if cfg!(target_os = "windows") {
        row.child(primary).children(secondary)
    } else {
        row.children(secondary).child(primary)
    }
}

/// Makes `element` a stop of the focus with the ring of the theme. The ring
/// shows for the keyboard only. The border is always there, thus the ring
/// moves nothing.
pub(crate) fn focusable<E>(theme: &DesktopTheme, element: E, focus: &FocusHandle) -> E
where
    E: InteractiveElement + Styled,
{
    let ring = theme.color(ColorToken::FocusRing);
    element
        .track_focus(focus)
        .border(theme.length(LengthToken::FocusRingWidth))
        .border_color(transparent_black())
        .focus_visible(move |style| style.border_color(ring))
}

/// Moves the focus to the next control of `order`, or to the previous one,
/// and wraps at the end. Without a focused control it takes the first one,
/// or the last one. The focus never leaves `order`.
pub(crate) fn move_focus(
    order: &[&FocusHandle],
    backwards: bool,
    window: &mut Window,
    cx: &mut App,
) {
    let focused = order.iter().position(|handle| handle.is_focused(window));
    if let Some(next) = next_stop(focused, order.len(), backwards) {
        window.focus(order[next], cx);
    }
}

fn next_stop(focused: Option<usize>, count: usize, backwards: bool) -> Option<usize> {
    let last = count.checked_sub(1)?;
    Some(match (focused, backwards) {
        (None, false) => 0,
        (None, true) => last,
        (Some(index), false) => (index + 1) % count,
        (Some(index), true) => index.checked_sub(1).unwrap_or(last),
    })
}

#[cfg(test)]
mod tests {
    use super::next_stop;

    #[test]
    fn the_focus_wraps_at_both_ends() {
        assert_eq!(next_stop(Some(2), 3, false), Some(0));
        assert_eq!(next_stop(Some(0), 3, true), Some(2));
        assert_eq!(next_stop(Some(0), 3, false), Some(1));
    }

    #[test]
    fn the_focus_enters_the_dialog_from_outside() {
        assert_eq!(next_stop(None, 3, false), Some(0));
        assert_eq!(next_stop(None, 3, true), Some(2));
        assert_eq!(next_stop(None, 0, false), None);
    }
}
