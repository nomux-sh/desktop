//! The agent tools that the client offers to set up: the status of each
//! tool comes from an adapter extension and the hooks in its settings file.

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
