//! The check box: a box with a check mark and a label. A click toggles it,
//! and so does Space on the focused box (GPUI sends a click). The owner holds the state.

use gpui::prelude::FluentBuilder;
use gpui::{
    FocusHandle, InteractiveElement, LineCap, LineJoin, ParentElement, PathBuilder, PathStyle,
    Stateful, StrokeOptions, Styled, canvas, div, point,
};
use nomux_desktop_theme::{ColorToken, DesktopTheme, LengthToken, TextStyle};

use crate::modal;

/// The stroke of the check mark, in units of the box.
const MARK_STROKE: f32 = 0.14;

/// A check box with `label`, ticked or not. It is a stop of the focus and
/// shows the focus ring. The caller adds `on_click`.
pub(crate) fn check_box(
    theme: &DesktopTheme,
    id: &'static str,
    label: &str,
    checked: bool,
    focus: &FocusHandle,
) -> Stateful<gpui::Div> {
    let side = theme.length(LengthToken::SizeIcon);
    let fill = if checked {
        theme.color(ColorToken::Accent)
    } else {
        theme.color(ColorToken::SurfaceSunken)
    };
    let border = if checked {
        theme.color(ColorToken::Accent)
    } else {
        theme.color(ColorToken::LineDivider)
    };
    let mark = theme.color(ColorToken::TextOnAccent);
    let the_box = div()
        .flex_none()
        .size(side)
        .rounded(theme.length(LengthToken::RadiusButton) / 2.0)
        .border(theme.length(LengthToken::LineWidth))
        .border_color(border)
        .bg(fill)
        .when(checked, move |the_box| {
            the_box.child(
                canvas(
                    |_, _, _| {},
                    move |bounds, (), window, _| {
                        let unit = bounds.size.width;
                        let at = |x: f32, y: f32| bounds.origin + point(unit * x, unit * y);
                        let mut path = PathBuilder::stroke(unit * MARK_STROKE).with_style(
                            PathStyle::Stroke(StrokeOptions {
                                line_width: (unit * MARK_STROKE).into(),
                                line_cap: LineCap::Round,
                                line_join: LineJoin::Round,
                                ..StrokeOptions::default()
                            }),
                        );
                        path.move_to(at(0.24, 0.52));
                        path.line_to(at(0.43, 0.70));
                        path.line_to(at(0.77, 0.30));
                        if let Ok(path) = path.build() {
                            window.paint_path(path, mark);
                        }
                    },
                )
                .size_full(),
            )
        });
    let row = div()
        .id(id)
        .flex()
        .items_center()
        .gap(theme.length(LengthToken::Space2))
        .py(theme.length(LengthToken::Space1))
        .rounded(theme.length(LengthToken::RadiusButton))
        .cursor_pointer()
        .child(the_box)
        .child(modal::text(theme, TextStyle::Row, ColorToken::TextPrimary).child(label.to_owned()));
    modal::focusable(theme, row, focus)
}
