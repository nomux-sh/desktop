//! Onboarding: what the client offers to set up, whether it is set up, and
//! the steps from the offer to the change.
//!
//! There are two kinds of setup. The status of an agent tool ([`agent`])
//! needs an adapter and hooks in the settings file of the tool. The
//! worktrees of the Projects ([`git`]) need the git extension and the
//! folders of the Projects.
//!
//! The steps never skip the user: the offer opens an introduction, the
//! introduction starts the inspection of the package of the app, and
//! nothing is installed or written until the user pressed Apply on the
//! change that the review showed.

mod agent;
mod choices;
mod git;

use std::collections::BTreeMap;

pub use agent::{AGENT_TOOLS, AgentTool, HooksFact, ToolFacts, agent_tool};
pub use choices::Choices;
pub use git::{
    EXTENSION_ID as GIT_EXTENSION_ID, FOLDER_PLACEHOLDER as GIT_FOLDER_PLACEHOLDER, FolderGrant,
    GitFacts, GitPackage, GitPlan, GitProject, InstalledGit, PACKAGE as GIT_PACKAGE,
};

/// The choice "Not now" for the worktrees of each Project.
const GIT_NOT_NOW: &str = "git";
/// The choice to grant the folder of each later Project at once.
const GIT_LATER: &str = "git-later";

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

/// What a setup sets up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Subject {
    /// The status of an agent tool.
    Agent(&'static AgentTool),
    /// The worktrees of the Projects.
    Git,
}

impl Subject {
    /// The title of the setup for the user.
    #[must_use]
    pub fn title(&self) -> String {
        match self {
            Self::Agent(tool) => format!("Show {} status", tool.label),
            Self::Git => "Show worktrees".to_owned(),
        }
    }
}

/// The quiet line that offers a setup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Offer {
    /// The status of an agent tool.
    Agent(&'static AgentTool),
    /// The worktrees of one or more Projects.
    Git {
        /// The text of the line.
        label: String,
    },
}

impl Offer {
    /// The text of the line.
    #[must_use]
    pub fn label(&self) -> String {
        match self {
            Self::Agent(tool) => Subject::Agent(tool).title(),
            Self::Git { label } => label.clone(),
        }
    }
}

/// The change that the user reads before Apply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    /// The change to a settings file of an agent tool.
    Settings {
        /// The settings file that the change writes.
        path: String,
        /// The change as a unified diff.
        diff: String,
    },
    /// The permissions that the git extension gets.
    Permissions(GitPlan),
}

/// The review of a change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Review {
    /// What the change sets up.
    pub subject: Subject,
    /// The change.
    pub change: Change,
}

/// The step of the setup of one subject.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Flow {
    /// No setup runs.
    #[default]
    Idle,
    /// The user reads what the setup does. Nothing is installed.
    Intro(Subject),
    /// The host inspects the package and plans the change, or applies it.
    Working(Subject),
    /// The user reads the change. Nothing is installed or written.
    Review(Review),
    /// A step failed.
    Failed {
        /// What the setup sets up.
        subject: Subject,
        /// The reason, in English for the user.
        message: String,
    },
}

/// The facts about what can be set up, the choices of the user and the step
/// of the setup.
#[derive(Debug, Clone, Default)]
pub struct Onboarding {
    facts: BTreeMap<&'static str, ToolFacts>,
    git: GitFacts,
    choices: Choices,
    flow: Flow,
    last_automatic: Vec<String>,
}

impl Onboarding {
    /// A client that starts with the saved choices of the user.
    #[must_use]
    pub fn new(choices: Choices) -> Self {
        Self {
            choices,
            ..Self::default()
        }
    }

    /// The choices of the user, to save.
    #[must_use]
    pub fn choices_text(&self) -> String {
        self.choices.to_text()
    }

    /// Takes the facts about a tool.
    pub fn set_facts(&mut self, tool: &AgentTool, facts: ToolFacts) {
        self.facts.insert(tool.program, facts);
    }

    /// Takes the facts about the worktree source.
    pub fn set_git_facts(&mut self, facts: GitFacts) {
        self.git = facts;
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

    /// The setup to offer: an agent tool that is found, not set up, and not
    /// dismissed, else the worktrees. No offer while a setup runs.
    #[must_use]
    pub fn offer(&self) -> Option<Offer> {
        if self.flow != Flow::Idle {
            return None;
        }
        self.agent_offer()
            .map(Offer::Agent)
            .or_else(|| self.git_offer())
    }

    fn agent_offer(&self) -> Option<&'static AgentTool> {
        AGENT_TOOLS.iter().find(|tool| {
            !self.choices.contains(tool.program)
                && self
                    .facts
                    .get(tool.program)
                    .is_some_and(|facts| facts.found && !facts.is_set_up())
        })
    }

    /// The Projects that the user can still set up the worktrees for. A
    /// Project that the user dismissed, or that a later grant covers, is
    /// not in the list.
    #[must_use]
    pub fn git_projects_to_offer(&self) -> Vec<&GitProject> {
        let without_source = !self.git.has_worktree_source();
        if without_source && self.choices.contains(GIT_NOT_NOW) {
            return Vec::new();
        }
        if !without_source && self.choices.contains(GIT_LATER) {
            return Vec::new();
        }
        self.git
            .without_worktrees()
            .into_iter()
            .filter(|project| without_source || !self.choices.contains(&git_project_key(project)))
            .collect()
    }

    fn git_offer(&self) -> Option<Offer> {
        let projects = self.git_projects_to_offer();
        let label = match projects.as_slice() {
            [] => return None,
            _ if !self.git.has_worktree_source() => "Show worktrees".to_owned(),
            [project] => format!("Show worktrees of {}", project.name),
            projects => format!("Show worktrees of {} Projects", projects.len()),
        };
        Some(Offer::Git { label })
    }

    /// The facts and the Projects for the plan of the worktree setup.
    #[must_use]
    pub fn git_request(&self) -> (GitFacts, Vec<GitProject>, bool) {
        (
            self.git.clone(),
            self.git_projects_to_offer().into_iter().cloned().collect(),
            self.choices.contains(GIT_LATER),
        )
    }

    /// `true` one time for each set of Projects that the user wants granted
    /// at once: the host has the worktree source, the user chose "Also for
    /// Projects that I add later", and a Project is outside the granted
    /// folders. The caller grants without a dialog.
    pub fn automatic_grant_due(&mut self) -> bool {
        if self.flow != Flow::Idle
            || !self.git.has_worktree_source()
            || !self.choices.contains(GIT_LATER)
        {
            return false;
        }
        let folders: Vec<String> = self
            .git
            .without_worktrees()
            .into_iter()
            .map(|project| project.folder.clone())
            .collect();
        if folders.is_empty() || folders == self.last_automatic {
            return false;
        }
        self.last_automatic = folders;
        true
    }

    /// The Projects for the automatic grant.
    #[must_use]
    pub fn automatic_projects(&self) -> Vec<GitProject> {
        self.git.without_worktrees().into_iter().cloned().collect()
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
            self.flow = Flow::Intro(Subject::Agent(tool));
        }
    }

    /// Opens the introduction of the worktree setup. Does nothing if each
    /// Project has its worktrees, or a setup runs.
    pub fn open_git(&mut self) {
        if self.flow == Flow::Idle && !self.git_projects_to_offer().is_empty() {
            self.flow = Flow::Intro(Subject::Git);
        }
    }

    /// The user accepted the introduction. Returns what to inspect.
    pub fn confirm(&mut self) -> Option<Subject> {
        let Flow::Intro(subject) = self.flow else {
            return None;
        };
        self.flow = Flow::Working(subject);
        Some(subject)
    }

    /// The host planned the change of the settings file.
    pub fn review(&mut self, path: String, diff: String) {
        self.review_change(Change::Settings { path, diff });
    }

    /// The host planned the permissions of the git extension.
    pub fn review_git(&mut self, plan: GitPlan) {
        self.review_change(Change::Permissions(plan));
    }

    fn review_change(&mut self, change: Change) {
        if let Flow::Working(subject) = self.flow {
            self.flow = Flow::Review(Review { subject, change });
        }
    }

    /// The user ticked or cleared "Also for Projects that I add later" in
    /// the review. The choice holds when the user presses Apply.
    pub fn toggle_also_for_later_projects(&mut self) {
        if let Flow::Review(Review {
            change: Change::Permissions(plan),
            ..
        }) = &mut self.flow
        {
            plan.also_for_later_projects = !plan.also_for_later_projects;
        }
    }

    /// The user pressed Apply. Returns what the host writes or installs.
    pub fn apply(&mut self) -> Option<Subject> {
        let Flow::Review(review) = &self.flow else {
            return None;
        };
        let subject = review.subject;
        if let Change::Permissions(plan) = &review.change {
            self.choices.set(GIT_LATER, plan.also_for_later_projects);
        }
        self.flow = Flow::Working(subject);
        Some(subject)
    }

    /// The setup ended.
    pub fn finish(&mut self) {
        if matches!(self.flow, Flow::Working(_)) {
            self.flow = Flow::Idle;
        }
    }

    /// A step failed.
    pub fn fail(&mut self, message: String) {
        if let Flow::Working(subject) = self.flow {
            self.flow = Flow::Failed { subject, message };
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
            Some(_) if self.choices.contains(tool.program) => ToolStatus::NotNow,
            Some(_) => ToolStatus::NotSetUp,
        }
    }

    /// The user takes back "Not now" for `tool`. Returns the text to save,
    /// or `None` if no choice was saved.
    pub fn undo_not_now(&mut self, tool: &AgentTool) -> Option<String> {
        self.choices
            .remove(tool.program)
            .then(|| self.choices.to_text())
    }

    /// The user chose "Not now" for `tool`. Returns the text to save, or
    /// `None` if the choice was saved before.
    pub fn not_now(&mut self, tool: &AgentTool) -> Option<String> {
        self.choices
            .insert(tool.program.to_owned())
            .then(|| self.choices.to_text())
    }

    /// The user chose "Not now" for the worktrees that the line offers.
    /// Returns the text to save, or `None` if nothing changed.
    pub fn not_now_git(&mut self) -> Option<String> {
        let keys: Vec<String> = if self.git.has_worktree_source() {
            self.git_projects_to_offer()
                .into_iter()
                .map(git_project_key)
                .collect()
        } else {
            vec![GIT_NOT_NOW.to_owned()]
        };
        let mut changed = false;
        for key in keys {
            changed |= self.choices.insert(key);
        }
        changed.then(|| self.choices.to_text())
    }
}

fn git_project_key(project: &GitProject) -> String {
    format!("{GIT_NOT_NOW}:{}", project.folder)
}
