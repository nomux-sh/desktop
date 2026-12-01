//! What the setup paints: the quiet offer at the bottom of the sidebar, and
//! the dialog over the window for the introduction, the review and a
//! failure.

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, Context, Div, FocusHandle, InteractiveElement, IntoElement, KeyDownEvent,
    ParentElement, Render, Stateful, StatefulInteractiveElement, Styled, Window, div,
};
use nomux_desktop_model::onboarding::{
    AgentTool, Change, Flow, GIT_EXTENSION_ID, Offer, Review, Subject,
};
use nomux_desktop_theme::{ColorToken, LengthToken, TextStyle};
use nomux_sidebar::{rail_width, sidebar_width};

use super::Setup;
use crate::modal;

impl Render for Setup {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        match self.model.flow() {
            Flow::Idle => match self.model.offer() {
                Some(offer) => self.offer(&offer, cx),
                None => div().into_any_element(),
            },
            flow => self.dialog(&flow.clone(), cx),
        }
    }
}

impl Setup {
    pub(super) fn text(&self, style: TextStyle, color: ColorToken) -> Div {
        modal::text(&self.theme, style, color)
    }

    /// The quiet line, for example "Show Claude Code status", and "Not now".
    fn offer(&self, offer: &Offer, cx: &mut Context<Self>) -> AnyElement {
        let theme = &self.theme;
        let space_1 = theme.length(LengthToken::Space1);
        let (open, not_now) = (offer.clone(), offer.clone());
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
                            .id("onboarding-open")
                            .flex_1()
                            .cursor_pointer()
                            .child(offer.label())
                            .on_click(cx.listener(move |setup, _, window, cx| {
                                setup.open_offer(&open, window, cx);
                            })),
                    )
                    .child(
                        self.text(TextStyle::Meta, ColorToken::TextMuted)
                            .id("onboarding-not-now")
                            .cursor_pointer()
                            .child("Not now")
                            .on_click(cx.listener(move |setup, _, window, cx| {
                                setup.not_now(&not_now, window, cx);
                            })),
                    ),
            )
            .into_any_element()
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event.keystroke.key.as_str() {
            "escape" => self.cancel(window, cx),
            "enter" => self.press_primary(window, cx),
            "tab" => {
                let backwards = event.keystroke.modifiers.shift;
                modal::move_focus(&self.tab_order(), backwards, window, cx);
            }
            "space" => self.press_focused(window, cx),
            _ => {}
        }
        cx.stop_propagation();
    }

    /// The controls of the step, in the order of the screen.
    fn tab_order(&self) -> Vec<&FocusHandle> {
        let controls = &self.controls;
        match self.model.flow() {
            Flow::Intro(_) => vec![&controls.secondary, &controls.primary],
            Flow::Review(Review {
                change: Change::Permissions(_),
                ..
            }) => vec![&controls.check_box, &controls.secondary, &controls.primary],
            Flow::Review(_) => vec![&controls.secondary, &controls.primary],
            Flow::Failed { .. } => vec![&controls.primary],
            Flow::Idle | Flow::Working(_) => Vec::new(),
        }
    }

    /// The action of the primary button of the step.
    fn press_primary(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.model.flow() {
            Flow::Intro(_) => self.confirm(window, cx),
            Flow::Review(_) => self.apply(window, cx),
            Flow::Failed { .. } => self.cancel(window, cx),
            Flow::Idle | Flow::Working(_) => {}
        }
    }

    /// Space presses the control that has the focus.
    fn press_focused(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let controls = &self.controls;
        if controls.check_box.is_focused(window) {
            self.toggle_also_for_later_projects(window, cx);
        } else if controls.primary.is_focused(window) {
            self.press_primary(window, cx);
        } else if controls.secondary.is_focused(window) {
            self.cancel(window, cx);
        }
    }

    fn dialog(&self, flow: &Flow, cx: &mut Context<Self>) -> AnyElement {
        let subject = match flow {
            Flow::Idle => return div().into_any_element(),
            Flow::Intro(subject) | Flow::Working(subject) | Flow::Failed { subject, .. } => {
                *subject
            }
            Flow::Review(review) => review.subject,
        };
        let body = match flow {
            Flow::Intro(subject) => self.introduction(*subject, cx),
            Flow::Working(_) => self.working(),
            Flow::Review(review) => self.review(review, cx),
            Flow::Failed { message, .. } => self.failure(message, cx),
            Flow::Idle => div().into_any_element(),
        };
        modal::modal(&self.theme, "onboarding-dialog", &subject.title(), body)
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key_down))
            .into_any_element()
    }

    pub(super) fn paragraph(&self, text: impl Into<gpui::SharedString>) -> Div {
        self.text(TextStyle::Meta, ColorToken::TextSecondary)
            .child(text.into())
    }

    fn cancel_button(&self, label: &str, cx: &mut Context<Self>) -> Stateful<Div> {
        modal::secondary_button(
            &self.theme,
            "onboarding-cancel",
            label,
            &self.controls.secondary,
        )
        .on_click(cx.listener(|onboarding, _, window, cx| onboarding.cancel(window, cx)))
    }

    /// The buttons of a step: the primary button, and the one that cancels.
    fn actions(&self, primary: Stateful<Div>, secondary: Option<Stateful<Div>>) -> Div {
        modal::button_row(&self.theme, primary, secondary)
    }

    /// What the setup does, before it does anything.
    fn introduction(&self, subject: Subject, cx: &mut Context<Self>) -> AnyElement {
        let paragraphs = match subject {
            Subject::Agent(tool) => self.agent_introduction(tool),
            Subject::Git => self.git_introduction(),
        };
        div()
            .flex()
            .flex_col()
            .gap(self.theme.length(LengthToken::Space2))
            .children(paragraphs)
            .child(self.paragraph(removal(subject)))
            .child(
                self.actions(
                    modal::primary_button(
                        &self.theme,
                        "onboarding-continue",
                        "Continue",
                        &self.controls.primary,
                    )
                    .on_click(cx.listener(|setup, _, window, cx| {
                        setup.confirm(window, cx);
                    })),
                    Some(self.cancel_button("Cancel", cx)),
                ),
            )
            .into_any_element()
    }

    fn agent_introduction(&self, tool: &AgentTool) -> Vec<Div> {
        vec![
            self.paragraph(format!(
                "nomux adds its adapter for {} ({}). The adapter may read the hook events of \
                 {} and report the status of its sessions. It reads no file, starts no program \
                 and opens no network connection.",
                tool.label, tool.extension_id, tool.label
            )),
            self.paragraph(format!(
                "Next you see the change to the settings file of {}. nomux writes nothing \
                 there until you press Apply.",
                tool.label
            )),
        ]
    }

    fn working(&self) -> AnyElement {
        self.paragraph("Working with the daemon…")
            .into_any_element()
    }

    /// The change, as the host plans it, and the buttons.
    fn review(&self, review: &Review, cx: &mut Context<Self>) -> AnyElement {
        let theme = &self.theme;
        let change = match &review.change {
            Change::Settings { path, diff } => self.settings_change(path, diff),
            Change::Permissions(plan) => self.permissions(plan, cx),
        };
        div()
            .flex()
            .flex_col()
            .gap(theme.length(LengthToken::Space2))
            .child(change)
            .child(self.paragraph(removal(review.subject)))
            .when_some(self.missing_search_path(review.subject), |column, text| {
                column.child(self.paragraph(text))
            })
            .child(
                self.actions(
                    modal::primary_button(
                        theme,
                        "onboarding-apply",
                        "Apply",
                        &self.controls.primary,
                    )
                    .on_click(cx.listener(|setup, _, window, cx| {
                        setup.apply(window, cx);
                    })),
                    Some(self.cancel_button("Cancel", cx)),
                ),
            )
            .into_any_element()
    }

    fn missing_search_path(&self, subject: Subject) -> Option<String> {
        match subject {
            Subject::Agent(tool) if !self.nomux_on_search_path => Some(format!(
                "{} starts `nomux` for each hook, and `nomux` is not in the PATH. Link the \
                 CLI of this app into a directory of your PATH (see the README), or the \
                 status stays off.",
                tool.label
            )),
            _ => None,
        }
    }

    /// The scrolling box for the lines of a change.
    pub(super) fn code_box(&self, id: &'static str) -> Stateful<Div> {
        let theme = &self.theme;
        div()
            .id(id)
            .flex()
            .flex_col()
            .max_h(theme.length(LengthToken::Space4) * 20.0)
            .overflow_y_scroll()
            .p(theme.metrics().padding)
            .rounded(theme.length(LengthToken::RadiusButton))
            .bg(theme.color(ColorToken::SurfaceSunken))
    }

    fn settings_change(&self, path: &str, diff: &str) -> Div {
        div()
            .flex()
            .flex_col()
            .gap(self.theme.length(LengthToken::Space2))
            .child(self.paragraph(format!(
                "nomux writes this change to {path}, and nothing else:"
            )))
            .child(
                self.code_box("onboarding-diff")
                    .children(diff.lines().map(|line| self.diff_line(line))),
            )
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
            .child(
                self.actions(
                    modal::primary_button(
                        &self.theme,
                        "onboarding-close",
                        "Close",
                        &self.controls.primary,
                    )
                    .on_click(cx.listener(|onboarding, _, window, cx| {
                        onboarding.cancel(window, cx);
                    })),
                    None,
                ),
            )
            .into_any_element()
    }
}

/// The commands that undo the setup.
fn removal(subject: Subject) -> String {
    match subject {
        Subject::Agent(tool) => format!(
            "To remove it later: `nomux hooks uninstall {} --apply` removes the hooks, and \
             `nomux ext rm {}` removes the adapter.",
            tool.program, tool.extension_id
        ),
        Subject::Git => format!(
            "To remove it later: `nomux ext rm {GIT_EXTENSION_ID}` removes the extension and \
             its permissions."
        ),
    }
}
