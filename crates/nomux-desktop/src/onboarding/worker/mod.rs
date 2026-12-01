//! The thread that talks to the daemon for the setups, with its own
//! connection: the connection thread of the window does not know the
//! setups.
//!
//! The thread installs an extension from the package in the app, asks it
//! for the change that the user reads, and applies the change. It keeps the
//! change that it showed, thus Apply does exactly what the user read.

mod agent;
mod git;
mod package;

use std::thread;

use nomux_client::{Client, ClientError, Host, SettingsChange};
use nomux_desktop_model::onboarding::{
    AgentTool, Change, GitFacts, GitProject, Subject, ToolFacts,
};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

use super::search::is_on_search_path;
use crate::host_connection::KIND;

/// What the thread plans.
#[derive(Debug)]
pub(super) enum Plan {
    /// The adapter of an agent tool and the change of its settings file.
    Agent(&'static AgentTool),
    /// The git extension for these Projects.
    Git(GitRequest),
}

/// The facts for the plan of the git extension.
#[derive(Debug)]
pub(super) struct GitRequest {
    pub(super) facts: GitFacts,
    pub(super) projects: Vec<GitProject>,
    pub(super) also_for_later_projects: bool,
}

/// What the view asks the thread to do.
#[derive(Debug)]
pub(super) enum Request {
    /// Look at each tool and at the worktree source again.
    Check,
    /// Inspect the package of the app and plan the change.
    Plan(Plan),
    /// Do the change that the last plan made.
    Apply(Subject),
    /// Plan and apply the grant of the folders of Projects that the user
    /// wants granted at once.
    GrantAtOnce(GitRequest),
}

/// What the thread tells the view.
#[derive(Debug)]
pub(super) enum Update {
    /// What the thread found about each tool.
    Facts(Vec<(&'static AgentTool, ToolFacts)>),
    /// What the thread found about the worktree source.
    GitFacts(GitFacts),
    /// `nomux` is in the search path or not: the hooks start it.
    NomuxOnSearchPath(bool),
    /// The change that Apply does.
    Planned(Change),
    /// The setup is done.
    Applied(Subject),
    /// A step failed, in English for the user.
    Failed(String),
}

/// A change that the user read and that Apply does.
enum Planned {
    Settings(&'static AgentTool, SettingsChange),
    Git(git::Install),
}

/// The view side of the thread.
#[derive(Debug, Clone)]
pub(super) struct Worker {
    requests: UnboundedSender<Request>,
}

impl Worker {
    /// Starts the thread.
    pub(super) fn start() -> std::io::Result<(Self, UnboundedReceiver<Update>)> {
        let (requests, request_receiver) = unbounded_channel();
        let (update_sender, updates) = unbounded_channel();
        thread::Builder::new()
            .name("nomux-onboarding".to_owned())
            .spawn(move || {
                let runtime = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build();
                match runtime {
                    Ok(runtime) => runtime.block_on(serve(request_receiver, update_sender)),
                    Err(error) => {
                        let _ = update_sender.send(Update::Failed(error.to_string()));
                    }
                }
            })?;
        Ok((Self { requests }, updates))
    }

    pub(super) fn send(&self, request: Request) {
        let _ = self.requests.send(request);
    }
}

async fn serve(mut requests: UnboundedReceiver<Request>, updates: UnboundedSender<Update>) {
    let mut planned: Option<Planned> = None;
    while let Some(request) = requests.recv().await {
        let result = match request {
            Request::Check => check(&updates).await,
            Request::Plan(plan) => make_plan(plan, &mut planned, &updates).await,
            Request::Apply(subject) => apply(subject, planned.take(), &updates).await,
            Request::GrantAtOnce(request) => git::grant_at_once(request, &updates).await,
        };
        if let Err(error) = result {
            let _ = updates.send(Update::Failed(error.to_string()));
        }
    }
}

async fn client() -> Result<Client, ClientError> {
    Host::local()?.client(KIND).await
}

async fn check(updates: &UnboundedSender<Update>) -> Result<(), ClientError> {
    let mut client = client().await?;
    let path = std::env::var_os("PATH");
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
    let nomux = is_on_search_path("nomux", path.as_deref(), home.as_deref());
    let _ = updates.send(Update::NomuxOnSearchPath(nomux));
    let extensions = client.list_extensions().await?;
    let facts = agent::facts(&mut client, &extensions, path.as_deref(), home.as_deref()).await;
    let _ = updates.send(Update::Facts(facts));
    let git = git::facts(&mut client, &extensions).await?;
    let _ = updates.send(Update::GitFacts(git));
    Ok(())
}

async fn make_plan(
    plan: Plan,
    planned: &mut Option<Planned>,
    updates: &UnboundedSender<Update>,
) -> Result<(), ClientError> {
    *planned = None;
    match plan {
        Plan::Agent(tool) => agent::plan(tool, planned, updates).await?,
        Plan::Git(request) => git::plan(request, planned, updates).await?,
    }
    check(updates).await
}

async fn apply(
    subject: Subject,
    planned: Option<Planned>,
    updates: &UnboundedSender<Update>,
) -> Result<(), ClientError> {
    match (subject, planned) {
        (Subject::Agent(tool), Some(Planned::Settings(planned_tool, change)))
            if planned_tool == tool =>
        {
            change.apply(tool.program)?;
        }
        (Subject::Git, Some(Planned::Git(install))) => install.apply().await?,
        _ => {
            return Err(ClientError::Failed(
                "no change is planned: start the setup again".to_owned(),
            ));
        }
    }
    let _ = updates.send(Update::Applied(subject));
    check(updates).await
}
