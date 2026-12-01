//! What the setup paints: the quiet offer at the bottom of the sidebar, and
//! the dialog over the window for the introduction, the review and a
//! failure.

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, Context, Div, InteractiveElement, IntoElement, KeyDownEvent, ParentElement, Render,
    Stateful, StatefulInteractiveElement, Styled, Window, div,
};
use nomux_desktop_model::agent_onboarding::{AgentTool, Flow, Review};
use nomux_desktop_theme::{ColorToken, LengthToken, TextStyle};
use nomux_sidebar::{button, rail_width, sidebar_width};

use super::AgentOnboarding;

impl Render for AgentOnboarding {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        match self.model.flow() {
            Flow::Idle => match self.model.offer() {
                Some(tool) => self.offer(tool, cx),
                None => div().into_any_element(),
            },
            flow => self.dialog(&flow.clone(), cx),
        }
    }
}

impl AgentOnboarding {
    fn text(&self, style: TextStyle, color: ColorToken) -> Div {
        let font = self.theme.font(style);
        div()
            .font_family(font.family)
            .font_weight(font.weight)
            .text_size(self.theme.font_size(style))
            .text_color(self.theme.color(color))
    }

    /// The quiet line: "Show Claude Code status" and "Not now".
    fn offer(&self, tool: &'static AgentTool, cx: &mut Context<Self>) -> AnyElement {
        let theme = &self.theme;
        let space_1 = theme.length(LengthToken::Space1);
        div()
            .absolute()
            .bottom_0()
            .left(rail_width(theme))
            .w(sidebar_width(theme))
            .p(space_1)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(theme.length(LengthToken::Space2))
                    .h(theme.metrics().control_height)
                    .px(theme.metrics().padding)
                    .rounded(theme.length(LengthToken::RadiusButton))
                    .border(theme.length(LengthToken::LineWidth))
                    .border_color(theme.color(ColorToken::LineDivider))
                    .bg(theme.color(ColorToken::SurfaceRaised))
                    .child(
                        self.text(TextStyle::Row, ColorToken::TextPrimary)
                            .id("agent-onboarding-open")
                            .flex_1()
                            .cursor_pointer()
                            .child(format!("Show {} status", tool.label))
                            .on_click(cx.listener(move |onboarding, _, window, cx| {
                                onboarding.open(tool.program, window, cx);
                            })),
                    )
                    .child(
                        self.text(TextStyle::Meta, ColorToken::TextMuted)
                            .id("agent-onboarding-not-now")
                            .cursor_pointer()
                            .child("Not now")
                            .on_click(cx.listener(move |onboarding, _, window, cx| {
                                onboarding.not_now(tool, window, cx);
                            })),
                    ),
            )
            .into_any_element()
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event.keystroke.key.as_str() {
            "escape" => self.cancel(window, cx),
            "enter" => match self.model.flow() {
                Flow::Intro(_) => self.confirm(window, cx),
                Flow::Review(_) => self.apply(window, cx),
                Flow::Failed { .. } => self.cancel(window, cx),
                Flow::Idle | Flow::Working(_) => {}
            },
            _ => return,
        }
        cx.stop_propagation();
    }

    fn dialog(&self, flow: &Flow, cx: &mut Context<Self>) -> AnyElement {
        let theme = &self.theme;
        let tool = match flow {
            Flow::Idle => return div().into_any_element(),
            Flow::Intro(tool) | Flow::Working(tool) | Flow::Failed { tool, .. } => *tool,
            Flow::Review(review) => review.tool,
        };
        let body = match flow {
            Flow::Intro(tool) => self.introduction(tool, cx),
            Flow::Working(_) => self.working(),
            Flow::Review(review) => self.review(review, cx),
            Flow::Failed { message, .. } => self.failure(message, cx),
            Flow::Idle => div().into_any_element(),
        };
        div()
            .id("agent-onboarding-dialog")
            .absolute()
            .inset_0()
            .flex()
            .items_start()
            .justify_center()
            .pt(theme.length(LengthToken::Space4) * 3.0)
            .occlude()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key_down))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(theme.length(LengthToken::Space2))
                    .w(theme.length(LengthToken::Space4) * 34.0)
                    .p(theme.metrics().padding)
                    .rounded(theme.length(LengthToken::RadiusRaised))
                    .border(theme.length(LengthToken::LineWidth))
                    .border_color(theme.color(ColorToken::LineDivider))
                    .bg(theme.color(ColorToken::SurfaceRaised))
                    .child(
                        self.text(TextStyle::Title, ColorToken::TextPrimary)
                            .child(format!("Show {} status", tool.label)),
                    )
                    .child(body),
            )
            .into_any_element()
    }

    fn paragraph(&self, text: impl Into<gpui::SharedString>) -> Div {
        self.text(TextStyle::Meta, ColorToken::TextSecondary)
            .child(text.into())
    }

    fn actions(&self, buttons: Vec<Stateful<Div>>) -> Div {
        div()
            .flex()
            .justify_end()
            .gap(self.theme.length(LengthToken::Space2))
            .children(buttons)
    }

    fn cancel_button(&self, label: &str, cx: &mut Context<Self>) -> Stateful<Div> {
        button(&self.theme, label)
            .id("agent-onboarding-cancel")
            .on_click(cx.listener(|onboarding, _, window, cx| onboarding.cancel(window, cx)))
    }

    /// What the setup does, before it does anything.
    fn introduction(&self, tool: &AgentTool, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .gap(self.theme.length(LengthToken::Space2))
            .child(self.paragraph(format!(
                "nomux adds its adapter for {} ({}). The adapter may read the hook events of \
                 {} and report the status of its sessions. It reads no file, starts no program \
                 and opens no network connection.",
                tool.label, tool.extension_id, tool.label
            )))
            .child(self.paragraph(format!(
                "Next you see the change to the settings file of {}. nomux writes nothing \
                 there until you press Apply.",
                tool.label
            )))
            .child(self.paragraph(removal(tool)))
            .child(self.actions(vec![
                button(&self.theme, "Continue")
                    .id("agent-onboarding-continue")
                    .on_click(cx.listener(|onboarding, _, window, cx| {
                        onboarding.confirm(window, cx);
                    })),
                self.cancel_button("Cancel", cx),
            ]))
            .into_any_element()
    }

    fn working(&self) -> AnyElement {
        self.paragraph("Working with the daemon…")
            .into_any_element()
    }

    /// The diff, as the adapter plans it, and the buttons.
    fn review(&self, review: &Review, cx: &mut Context<Self>) -> AnyElement {
        let theme = &self.theme;
        let diff = div()
            .id("agent-onboarding-diff")
            .flex()
            .flex_col()
            .max_h(theme.length(LengthToken::Space4) * 20.0)
            .overflow_y_scroll()
            .p(theme.metrics().padding)
            .rounded(theme.length(LengthToken::RadiusButton))
            .bg(theme.color(ColorToken::SurfaceSunken))
            .children(review.diff.lines().map(|line| self.diff_line(line)));
        div()
            .flex()
            .flex_col()
            .gap(theme.length(LengthToken::Space2))
            .child(self.paragraph(format!(
                "nomux writes this change to {}, and nothing else:",
                review.path
            )))
            .child(diff)
            .child(self.paragraph(removal(review.tool)))
            .when(!self.nomux_on_search_path, |column| {
                column.child(self.paragraph(format!(
                    "{} starts `nomux` for each hook, and `nomux` is not in the PATH. Link the \
                     CLI of this app into a directory of your PATH (see the README), or the \
                     status stays off.",
                    review.tool.label
                )))
            })
            .child(self.actions(vec![
                button(theme, "Apply")
                    .id("agent-onboarding-apply")
                    .on_click(cx.listener(|onboarding, _, window, cx| {
                        onboarding.apply(window, cx);
                    })),
                self.cancel_button("Cancel", cx),
            ]))
            .into_any_element()
    }

    fn diff_line(&self, line: &str) -> Div {
        let color = match line.chars().next() {
            Some('+') if !line.starts_with("+++") => ColorToken::StateDone,
            Some('-') if !line.starts_with("---") => ColorToken::StateError,
            _ => ColorToken::TextSecondary,
        };
        self.text(TextStyle::Code, color)
            .whitespace_nowrap()
            .child(line.to_owned())
    }

    fn failure(&self, message: &str, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .gap(self.theme.length(LengthToken::Space2))
            .child(self.paragraph(message.to_owned()))
            .child(self.actions(vec![self.cancel_button("Close", cx)]))
            .into_any_element()
    }
}

/// The two commands that undo the setup.
fn removal(tool: &AgentTool) -> String {
    format!(
        "To remove it later: `nomux hooks uninstall {} --apply` removes the hooks, and \
         `nomux ext rm {}` removes the adapter.",
        tool.program, tool.extension_id
    )
}
