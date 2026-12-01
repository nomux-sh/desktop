//! The tooltip of a tile: the full name, and under it a detail line in the
//! quiet colour. The rail has no words, so the tooltip is where a tile says
//! what it is.

use gpui::{
    AnyView, App, AppContext, Context, IntoElement, ParentElement, Render, SharedString, Styled,
    Window, div,
};
use nomux_desktop_theme::{ColorToken, DesktopTheme, LengthToken, TextStyle};

struct Tooltip {
    theme: DesktopTheme,
    title: SharedString,
    detail: Option<SharedString>,
}

impl Render for Tooltip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let theme = &self.theme;
        let row = theme.font(TextStyle::Row);
        let meta = theme.font(TextStyle::Meta);
        div()
            .flex()
            .flex_col()
            .max_w(theme.length(LengthToken::Space4) * 12.0)
            .px(theme.metrics().padding)
            .py(theme.length(LengthToken::Space1))
            .rounded(theme.length(LengthToken::RadiusRaised))
            .border(theme.length(LengthToken::LineWidth))
            .border_color(theme.color(ColorToken::LineDivider))
            .bg(theme.color(ColorToken::SurfaceRaised))
            .child(
                div()
                    .font_family(row.family)
                    .font_weight(row.weight)
                    .text_size(theme.font_size(TextStyle::Row))
                    .text_color(theme.color(ColorToken::TextPrimary))
                    .child(self.title.clone()),
            )
            .children(self.detail.clone().map(|detail| {
                div()
                    .font_family(meta.family)
                    .text_size(theme.font_size(TextStyle::Meta))
                    .text_color(theme.color(ColorToken::TextSecondary))
                    .child(detail)
            }))
    }
}

/// The builder of a tooltip for `.tooltip(...)`: `title`, and `detail` if
/// it is not `None`.
pub(crate) fn tooltip(
    theme: &DesktopTheme,
    title: &str,
    detail: Option<&str>,
) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let theme = *theme;
    let title = SharedString::from(title.to_owned());
    let detail = detail.map(|detail| SharedString::from(detail.to_owned()));
    move |_, cx| {
        cx.new(|_| Tooltip {
            theme,
            title: title.clone(),
            detail: detail.clone(),
        })
        .into()
    }
}
