//! The thread that talks to the daemon for the setup of an agent tool, with
//! its own connection: the connection thread of the window does not know
//! the setup.
//!
//! The thread installs the adapter extension, asks it for the change of the
//! settings file of the tool, and writes the change. It keeps the change
//! that it showed, thus Apply writes exactly the diff that the user read.

use std::path::PathBuf;
use std::thread;

use nomux_client::{
    Client, ClientError, ExtensionPermissions, HooksState, Host, SettingsChange, hooks_of_tool,
    plan_hook_install,
};
use nomux_desktop_model::agent_onboarding::{AGENT_TOOLS, AgentTool, HooksFact, ToolFacts};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

use super::search::{bundled_package, is_on_search_path};
use crate::host_connection::KIND;

/// What the view asks the thread to do.
#[derive(Debug)]
pub(super) enum Request {
    /// Look at each tool again.
    Check,
    /// Install the adapter if the host has none, and plan the change of the
    /// settings file.
    Plan(&'static AgentTool),
    /// Write the change that the last plan made.
    Apply(&'static AgentTool),
}

/// What the thread tells the view.
#[derive(Debug)]
pub(super) enum Update {
    /// What the thread found about each tool.
    Facts(Vec<(&'static AgentTool, ToolFacts)>),
    /// `nomux` is in the search path or not: the hooks start it.
    NomuxOnSearchPath(bool),
    /// The change that Apply writes.
    Planned { path: String, diff: String },
    /// The hooks are in place.
    Applied,
    /// A step failed, in English for the user.
    Failed(String),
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
    let mut planned: Option<(&'static AgentTool, SettingsChange)> = None;
    while let Some(request) = requests.recv().await {
        let result = match request {
            Request::Check => check(&updates).await,
            Request::Plan(tool) => plan(tool, &mut planned, &updates).await,
            Request::Apply(tool) => apply(tool, planned.take(), &updates).await,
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
    let home = home();
    let nomux = is_on_search_path("nomux", path.as_deref(), home.as_deref());
    let _ = updates.send(Update::NomuxOnSearchPath(nomux));
    let extensions = client.list_extensions().await?;
    let mut facts = Vec::new();
    for tool in AGENT_TOOLS {
        let extension_installed = extensions
            .iter()
            .any(|extension| extension.id == tool.extension_id);
        let hooks = if extension_installed {
            hooks_fact(&mut client, tool).await
        } else {
            None
        };
        let found = is_on_search_path(tool.program, path.as_deref(), home.as_deref());
        facts.push((
            tool,
            ToolFacts {
                found,
                extension_installed,
                hooks,
            },
        ));
    }
    let _ = updates.send(Update::Facts(facts));
    Ok(())
}

/// The hooks of a tool. A plan or a settings file that cannot be read gives
/// `None`: the setup then shows the reason.
async fn hooks_fact(client: &mut Client, tool: &AgentTool) -> Option<HooksFact> {
    let plan = client.hook_install_plan(tool.program).await.ok()?;
    let hooks = hooks_of_tool(tool.program, Some(&plan)).ok()??;
    Some(match hooks.state {
        HooksState::Installed => HooksFact::Installed,
        HooksState::Missing => HooksFact::Missing,
        HooksState::Different => HooksFact::Different,
    })
}

async fn plan(
    tool: &'static AgentTool,
    planned: &mut Option<(&'static AgentTool, SettingsChange)>,
    updates: &UnboundedSender<Update>,
) -> Result<(), ClientError> {
    *planned = None;
    let mut client = client().await?;
    install_adapter(&mut client, tool).await?;
    let plan = client.hook_install_plan(tool.program).await?;
    let change = plan_hook_install(tool.program, &plan)?;
    if change.is_empty() {
        let _ = updates.send(Update::Applied);
        return check(updates).await;
    }
    let _ = updates.send(Update::Planned {
        path: change.path.display().to_string(),
        diff: change.diff.clone(),
    });
    *planned = Some((tool, change));
    check(updates).await
}

async fn apply(
    tool: &'static AgentTool,
    planned: Option<(&'static AgentTool, SettingsChange)>,
    updates: &UnboundedSender<Update>,
) -> Result<(), ClientError> {
    let Some((planned_tool, change)) = planned.filter(|(planned_tool, _)| *planned_tool == tool)
    else {
        return Err(ClientError::Failed(
            "no change is planned: start the setup again".to_owned(),
        ));
    };
    change.apply(planned_tool.program)?;
    let _ = updates.send(Update::Applied);
    check(updates).await
}

/// Installs the adapter of `tool` from the package in the app, if the host
/// does not have it. The adapter gets the permissions that its manifest
/// asks for, and only host-service scopes: the introduction of the setup
/// tells the user these scopes.
async fn install_adapter(client: &mut Client, tool: &AgentTool) -> Result<(), ClientError> {
    let installed = client
        .list_extensions()
        .await?
        .iter()
        .any(|extension| extension.id == tool.extension_id);
    if installed {
        return Ok(());
    }
    let directory = package_directory(tool)?;
    let package = client.inspect_extension(&directory).await?;
    let ExtensionPermissions {
        fs,
        process,
        network,
        ..
    } = &package.requested;
    if !fs.is_empty() || !process.is_empty() || *network {
        return Err(ClientError::Failed(format!(
            "{} asks for more than the status of {}: nomux installs nothing",
            package.id, tool.label
        )));
    }
    client
        .install_extension(&directory, package.requested)
        .await?;
    Ok(())
}

fn package_directory(tool: &AgentTool) -> Result<PathBuf, ClientError> {
    std::env::current_exe()
        .ok()
        .and_then(|executable| bundled_package(tool.package, &executable))
        .ok_or_else(|| {
            ClientError::Failed(format!(
                "this build has no package of the adapter for {}. Install it with \
                 `nomux ext install {}`.",
                tool.label, tool.package
            ))
        })
}

fn home() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}
