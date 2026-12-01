//! What the settings window paints: four sections, each with rows. A row
//! has a label and its controls.

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, Context, Div, ElementId, InteractiveElement, IntoElement, ParentElement,
    Render, SharedString, Stateful, StatefulInteractiveElement, Styled, Window, div,
};
use nomux_desktop_model::agent_onboarding::{AGENT_TOOLS, AgentTool, ToolStatus};
use nomux_desktop_model::appearance::Appearance;
use nomux_desktop_model::notification::NotificationSettings;
use nomux_desktop_model::settings_file::switch_value;
use nomux_desktop_model::update::UpdateSettings;
use nomux_desktop_theme::{ColorToken, LengthToken, TextStyle};
use nomux_sidebar::button;

use super::{Event, SettingsWindow};
use crate::OpenSettings;

impl Render for SettingsWindow {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = &self.theme;
        let space_2 = theme.length(LengthToken::Space2);
        div()
            .id("settings-window")
            .on_action(cx.listener(|_, _: &OpenSettings, window, _| window.activate_window()))
            .size_full()
            .flex()
            .flex_col()
            .gap(space_2 * 2.0)
            .p(theme.length(LengthToken::Space4))
            .bg(theme.color(ColorToken::SurfaceBase))
            .child(self.appearance_section(cx))
            .child(self.notifications_section(cx))
            .child(self.updates_section(cx))
            .child(self.agents_section(cx))
            .child(self.footer(cx))
    }
}

impl SettingsWindow {
    fn text(&self, style: TextStyle, color: ColorToken) -> Div {
        let font = self.theme.font(style);
        div()
            .font_family(font.family)
            .font_weight(font.weight)
            .text_size(self.theme.font_size(style))
            .text_color(self.theme.color(color))
    }

    fn section(&self, title: &str, rows: Vec<AnyElement>) -> Div {
        let space_1 = self.theme.length(LengthToken::Space1);
        div()
            .flex()
            .flex_col()
            .gap(space_1)
            .child(
                self.text(TextStyle::Title, ColorToken::TextPrimary)
                    .child(title.to_owned()),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .rounded(self.theme.length(LengthToken::RadiusRaised))
                    .border(self.theme.length(LengthToken::LineWidth))
                    .border_color(self.theme.color(ColorToken::LineDivider))
                    .bg(self.theme.color(ColorToken::SurfaceRaised))
                    .children(rows),
            )
    }

    /// A row: the label with a quiet line below it, and the controls.
    fn row(&self, label: &str, detail: Option<String>, controls: Vec<AnyElement>) -> AnyElement {
        let theme = &self.theme;
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(theme.length(LengthToken::Space2))
            .min_h(theme.metrics().row_height)
            .px(theme.metrics().padding)
            .py(theme.length(LengthToken::Space1))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(
                        self.text(TextStyle::Row, ColorToken::TextPrimary)
                            .child(label.to_owned()),
                    )
                    .when_some(detail, |column, detail| {
                        column.child(
                            self.text(TextStyle::Meta, ColorToken::TextMuted)
                                .child(detail),
                        )
                    }),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(theme.length(LengthToken::Space1))
                    .children(controls),
            )
            .into_any_element()
    }

    /// One choice of a group: it writes `value` for `key`.
    fn choice(
        &self,
        key: &'static str,
        value: &'static str,
        label: &str,
        selected: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = &self.theme;
        let id: ElementId = SharedString::from(format!("{key}-{value}")).into();
        let color = if selected {
            ColorToken::TextPrimary
        } else {
            ColorToken::TextSecondary
        };
        self.text(TextStyle::Row, color)
            .id(id)
            .flex()
            .items_center()
            .h(theme.metrics().control_height)
            .px(theme.metrics().padding)
            .rounded(theme.length(LengthToken::RadiusButton))
            .cursor_pointer()
            .when(selected, |choice| {
                choice.bg(theme.color(ColorToken::FillSelected))
            })
            .child(label.to_owned())
            .on_click(cx.listener(move |window, _, _, cx| window.change(key, value, cx)))
            .into_any_element()
    }

    fn switch(&self, key: &'static str, on: bool, cx: &mut Context<Self>) -> Vec<AnyElement> {
        vec![
            self.choice(key, switch_value(true), "On", on, cx),
            self.choice(key, switch_value(false), "Off", !on, cx),
        ]
    }

    fn action(
        &self,
        id: &'static str,
        label: &str,
        on_click: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let button: Stateful<Div> = button(&self.theme, label).id(id).cursor_pointer();
        button
            .on_click(cx.listener(move |view, _, window, cx| on_click(view, window, cx)))
            .into_any_element()
    }

    fn appearance_section(&self, cx: &mut Context<Self>) -> Div {
        let chosen = self.values.appearance;
        let choices = [
            (Appearance::System, "System"),
            (Appearance::Light, "Light"),
            (Appearance::Dark, "Dark"),
        ]
        .into_iter()
        .map(|(appearance, label)| {
            self.choice(
                Appearance::KEY,
                appearance.value(),
                label,
                chosen == appearance,
                cx,
            )
        })
        .collect();
        self.section("Appearance", vec![self.row("Theme", None, choices)])
    }

    fn notifications_section(&self, cx: &mut Context<Self>) -> Div {
        let kinds = self.values.notifications;
        self.section(
            "Notifications",
            vec![
                self.row(
                    "A session needs you",
                    None,
                    self.switch(NotificationSettings::NEEDS_YOU_KEY, kinds.needs_you, cx),
                ),
                self.row(
                    "A session is done",
                    None,
                    self.switch(NotificationSettings::DONE_KEY, kinds.done, cx),
                ),
            ],
        )
    }

    fn updates_section(&self, cx: &mut Context<Self>) -> Div {
        let check_now = self.action(
            "settings-check-now",
            "Check now",
            |_, _, cx| cx.emit(Event::CheckForUpdates),
            cx,
        );
        self.section(
            "Updates",
            vec![
                self.row(
                    "Check for updates",
                    Some("Once a day, while the app runs".to_owned()),
                    self.switch(UpdateSettings::CHECK_KEY, self.values.updates.check, cx),
                ),
                self.row(
                    "Version",
                    Some(env!("CARGO_PKG_VERSION").to_owned()),
                    vec![check_now],
                ),
            ],
        )
    }

    fn agents_section(&self, cx: &mut Context<Self>) -> Div {
        let rows = AGENT_TOOLS
            .iter()
            .map(|tool| self.agent_row(tool, cx))
            .collect();
        self.section("Agents", rows)
    }

    fn agent_row(&self, tool: &'static AgentTool, cx: &mut Context<Self>) -> AnyElement {
        let status = self.onboarding.read(cx).status(tool);
        let (detail, set_up, undo) = match status {
            ToolStatus::Unknown => ("Not checked yet", false, false),
            ToolStatus::SetUp => ("Status is set up", false, false),
            ToolStatus::NotSetUp => ("Status is not set up", true, false),
            ToolStatus::NotNow => ("Status is not set up. You chose Not now.", true, true),
        };
        let mut controls = Vec::new();
        if undo {
            controls.push(self.action(
                "settings-agent-offer-again",
                "Offer again",
                move |view, _, cx| {
                    view.onboarding
                        .update(cx, |onboarding, cx| onboarding.undo_not_now(tool, cx));
                },
                cx,
            ));
        }
        if set_up {
            controls.push(self.action(
                "settings-agent-set-up",
                "Set up...",
                move |_, _, cx| cx.emit(Event::SetUpAgent(tool.program)),
                cx,
            ));
        }
        self.row(tool.label, Some(detail.to_owned()), controls)
    }

    fn footer(&self, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .flex_col()
            .gap(self.theme.length(LengthToken::Space2))
            .when_some(self.failure.clone(), |footer, failure| {
                footer.child(
                    self.text(TextStyle::Meta, ColorToken::StateError)
                        .child(failure),
                )
            })
            .child(div().flex().child(self.action(
                "settings-show-configuration",
                "Show the configuration file",
                |_, _, cx| show_configuration_file(cx),
                cx,
            )))
    }
}

/// Shows the configuration file in the file manager. A file that does not
/// exist yet shows its closest folder.
fn show_configuration_file(cx: &mut App) {
    let Some(file) = nomux_core::configuration::default_configuration_path() else {
        return;
    };
    if file.exists() {
        cx.reveal_path(&file);
    } else if let Some(folder) = file.ancestors().find(|folder| folder.is_dir()) {
        cx.open_with_system(folder);
    }
}
