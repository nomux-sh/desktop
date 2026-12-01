//! What the setup of the worktrees shows: the introduction, and the exact
//! permissions that the git extension gets.

use gpui::{
    Context, Div, InteractiveElement, ParentElement, StatefulInteractiveElement, Styled, div,
};
use nomux_desktop_model::onboarding::{GIT_EXTENSION_ID, GitPlan};
use nomux_desktop_theme::{ColorToken, LengthToken, TextStyle};

use super::Setup;

impl Setup {
    pub(super) fn git_introduction(&self) -> Vec<Div> {
        vec![
            self.paragraph(format!(
                "nomux adds the Git extension ({GIT_EXTENSION_ID}) that this app carries. It \
                 lists the worktrees of your Projects in the sidebar."
            )),
            self.paragraph(
                "Next you see each permission that the extension gets. nomux installs nothing \
                 and grants nothing until you press Apply.",
            ),
        ]
    }

    /// Each permission that Apply gives, and the choice for later Projects.
    pub(super) fn permissions(&self, plan: &GitPlan, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        div()
            .flex()
            .flex_col()
            .gap(theme.length(LengthToken::Space2))
            .child(self.paragraph(format!(
                "Apply {} {GIT_EXTENSION_ID} {}. The extension gets these permissions, and no \
                 more:",
                match plan.replaces {
                    Some(_) => "replaces the installed version with",
                    None => "installs",
                },
                plan.version
            )))
            .child(
                self.code_box("onboarding-permissions")
                    .children(self.permission_lines(plan)),
            )
            .child(self.later_projects_choice(plan, cx))
    }

    fn permission_lines(&self, plan: &GitPlan) -> Vec<Div> {
        let mut lines = vec![self.permission_line("Folders it reads and writes:")];
        lines.extend(plan.folders.iter().map(|folder| {
            let mark = if folder.is_new { "new  " } else { "     " };
            self.permission_line(format!("  {mark}{}", folder.path))
        }));
        lines.push(self.permission_line(format!(
            "Programs it starts: {}",
            list_or_none(&plan.process)
        )));
        lines.push(self.permission_line(format!(
            "Network: {}",
            if plan.network { "yes" } else { "none" }
        )));
        lines.push(self.permission_line(format!("Host services: {}", list_or_none(&plan.scopes))));
        lines
    }

    fn permission_line(&self, text: impl Into<gpui::SharedString>) -> Div {
        self.text(TextStyle::Code, ColorToken::TextSecondary)
            .whitespace_nowrap()
            .child(text.into())
    }

    fn later_projects_choice(
        &self,
        plan: &GitPlan,
        cx: &mut Context<Self>,
    ) -> impl gpui::IntoElement {
        let mark = if plan.also_for_later_projects {
            "[x]"
        } else {
            "[ ]"
        };
        self.text(TextStyle::Row, ColorToken::TextPrimary)
            .id("onboarding-also-later")
            .cursor_pointer()
            .child(format!("{mark} Also for Projects that I add later"))
            .on_click(cx.listener(|setup, _, window, cx| {
                setup.toggle_also_for_later_projects(window, cx);
            }))
    }
}

fn list_or_none(items: &[String]) -> String {
    if items.is_empty() {
        "none".to_owned()
    } else {
        items.join(", ")
    }
}
