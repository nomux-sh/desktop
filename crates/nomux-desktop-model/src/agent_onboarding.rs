//! Agent onboarding: the agent tools that the client knows, whether the
//! status of each one is set up, and the steps from the offer to the
//! written hooks.
//!
//! The steps never skip the user: the offer opens an introduction, the
//! introduction starts the installation of the adapter, and the hooks are
//! written only after the user pressed Apply on the change that the
//! adapter planned.

use std::collections::{BTreeMap, BTreeSet};

/// An agent tool whose status an adapter extension reports. A tool is one
/// entry of [`AGENT_TOOLS`].
#[derive(Debug, PartialEq, Eq)]
pub struct AgentTool {
    /// The program name that the user types, and the name of the tool for
    /// the hooks of nomux.
    pub program: &'static str,
    /// The name for the user.
    pub label: &'static str,
    /// The identifier of the adapter extension.
    pub extension_id: &'static str,
    /// The directory name of the adapter package in the app.
    pub package: &'static str,
}

/// The agent tools that the client offers to set up.
pub const AGENT_TOOLS: &[AgentTool] = &[AgentTool {
    program: "claude",
    label: "Claude Code",
    extension_id: "nomux.agent-claude",
    package: "agent-claude",
}];

/// The tool with the program name `program`.
#[must_use]
pub fn agent_tool(program: &str) -> Option<&'static AgentTool> {
    AGENT_TOOLS.iter().find(|tool| tool.program == program)
}

/// The hooks of a tool in its settings file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HooksFact {
    /// Each hook is there.
    Installed,
    /// No hook is there.
    Missing,
    /// Some hooks are there, and not all.
    Different,
}

/// What the client found about one tool on this computer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ToolFacts {
    /// The program is in a directory of the search path.
    pub found: bool,
    /// The host has the adapter extension.
    pub extension_installed: bool,
    /// The hooks of the tool. `None` if the host has no adapter or cannot
    /// say.
    pub hooks: Option<HooksFact>,
}

impl ToolFacts {
    /// `true` if the adapter and each hook are in place.
    #[must_use]
    pub fn is_set_up(&self) -> bool {
        self.extension_installed && self.hooks == Some(HooksFact::Installed)
    }
}

/// The tools for which the user chose "Not now". One tool name for each
/// line in the saved text.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Dismissed(BTreeSet<String>);

impl Dismissed {
    /// The tools of a saved text. A line that is not a known tool is
    /// dropped.
    #[must_use]
    pub fn from_text(text: &str) -> Self {
        Self(
            text.lines()
                .map(str::trim)
                .filter(|line| agent_tool(line).is_some())
                .map(str::to_owned)
                .collect(),
        )
    }

    /// The text to save.
    #[must_use]
    pub fn to_text(&self) -> String {
        self.0.iter().map(|tool| format!("{tool}\n")).collect()
    }

    fn contains(&self, tool: &AgentTool) -> bool {
        self.0.contains(tool.program)
    }
}

/// What the settings window says about a tool.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolStatus {
    /// The client has no facts yet: the daemon did not answer.
    Unknown,
    /// The adapter and each hook are in place.
    SetUp,
    /// The status is not set up, and the user chose "Not now".
    NotNow,
    /// The status is not set up.
    NotSetUp,
}

/// The review of a change to a settings file of a tool.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Review {
    /// The tool.
    pub tool: &'static AgentTool,
    /// The settings file that the change writes.
    pub path: String,
    /// The change as a unified diff.
    pub diff: String,
}

/// The step of the setup of one tool.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Flow {
    /// No setup runs.
    #[default]
    Idle,
    /// The user reads what the setup does. Nothing is installed.
    Intro(&'static AgentTool),
    /// The host installs the adapter and plans the change, or writes it.
    Working(&'static AgentTool),
    /// The user reads the change. Nothing is written.
    Review(Review),
    /// A step failed.
    Failed {
        /// The tool.
        tool: &'static AgentTool,
        /// The reason, in English for the user.
        message: String,
    },
}

/// The facts about the tools, the choices of the user and the step of the
/// setup.
#[derive(Debug, Clone, Default)]
pub struct Onboarding {
    facts: BTreeMap<&'static str, ToolFacts>,
    dismissed: Dismissed,
    flow: Flow,
}

impl Onboarding {
    /// A client that starts with the saved choices of the user.
    #[must_use]
    pub fn new(dismissed: Dismissed) -> Self {
        Self {
            dismissed,
            ..Self::default()
        }
    }

    /// Takes the facts about a tool.
    pub fn set_facts(&mut self, tool: &AgentTool, facts: ToolFacts) {
        self.facts.insert(tool.program, facts);
    }

    /// The step of the setup.
    #[must_use]
    pub fn flow(&self) -> &Flow {
        &self.flow
    }

    /// The programs whose status is not set up. A tool without facts is
    /// not in the list.
    #[must_use]
    pub fn unset_programs(&self) -> Vec<&'static str> {
        self.facts
            .iter()
            .filter(|(_, facts)| !facts.is_set_up())
            .map(|(program, _)| *program)
            .collect()
    }

    /// The tool to offer: found, not set up, and not dismissed. No offer
    /// while a setup runs.
    #[must_use]
    pub fn offer(&self) -> Option<&'static AgentTool> {
        if self.flow != Flow::Idle {
            return None;
        }
        AGENT_TOOLS.iter().find(|tool| {
            !self.dismissed.contains(tool)
                && self
                    .facts
                    .get(tool.program)
                    .is_some_and(|facts| facts.found && !facts.is_set_up())
        })
    }

    /// Opens the introduction of the setup of `program`. Does nothing if
    /// the tool is unknown, is set up, or a setup runs.
    pub fn open(&mut self, program: &str) {
        let Some(tool) = agent_tool(program) else {
            return;
        };
        let set_up = self
            .facts
            .get(tool.program)
            .is_some_and(ToolFacts::is_set_up);
        if self.flow == Flow::Idle && !set_up {
            self.flow = Flow::Intro(tool);
        }
    }

    /// The user accepted the introduction. Returns the tool to install.
    pub fn confirm(&mut self) -> Option<&'static AgentTool> {
        let Flow::Intro(tool) = self.flow else {
            return None;
        };
        self.flow = Flow::Working(tool);
        Some(tool)
    }

    /// The host planned the change of the settings file.
    pub fn review(&mut self, path: String, diff: String) {
        if let Flow::Working(tool) = self.flow {
            self.flow = Flow::Review(Review { tool, path, diff });
        }
    }

    /// The user pressed Apply. Returns the tool whose change the host
    /// writes.
    pub fn apply(&mut self) -> Option<&'static AgentTool> {
        let Flow::Review(review) = &self.flow else {
            return None;
        };
        let tool = review.tool;
        self.flow = Flow::Working(tool);
        Some(tool)
    }

    /// The setup ended: the hooks are in place.
    pub fn finish(&mut self) {
        if matches!(self.flow, Flow::Working(_)) {
            self.flow = Flow::Idle;
        }
    }

    /// A step failed.
    pub fn fail(&mut self, message: String) {
        if let Flow::Working(tool) = self.flow {
            self.flow = Flow::Failed { tool, message };
        }
    }

    /// The user closed the introduction, the review or the failure. The
    /// offer comes back: only "Not now" hides it.
    pub fn cancel(&mut self) {
        if !matches!(self.flow, Flow::Working(_)) {
            self.flow = Flow::Idle;
        }
    }

    /// The status of `tool` for the settings window.
    #[must_use]
    pub fn status(&self, tool: &AgentTool) -> ToolStatus {
        match self.facts.get(tool.program) {
            None => ToolStatus::Unknown,
            Some(facts) if facts.is_set_up() => ToolStatus::SetUp,
            Some(_) if self.dismissed.contains(tool) => ToolStatus::NotNow,
            Some(_) => ToolStatus::NotSetUp,
        }
    }

    /// The user takes back "Not now" for `tool`. Returns the text to save,
    /// or `None` if no choice was saved.
    pub fn undo_not_now(&mut self, tool: &AgentTool) -> Option<String> {
        if !self.dismissed.0.remove(tool.program) {
            return None;
        }
        Some(self.dismissed.to_text())
    }

    /// The user chose "Not now" for `tool`. Returns the text to save, or
    /// `None` if the choice was saved before.
    pub fn not_now(&mut self, tool: &AgentTool) -> Option<String> {
        if !self.dismissed.0.insert(tool.program.to_owned()) {
            return None;
        }
        Some(self.dismissed.to_text())
    }
}
