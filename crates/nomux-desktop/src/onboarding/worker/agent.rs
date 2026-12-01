//! The setup of the status of an agent tool: the adapter extension and the
//! hooks in the settings file of the tool.

use std::ffi::OsStr;
use std::path::Path;

use nomux_client::{
    Client, ClientError, Extension, ExtensionPermissions, HooksState, hooks_of_tool,
    plan_hook_install,
};
use nomux_desktop_model::onboarding::{
    AGENT_TOOLS, AgentTool, Change, HooksFact, Subject, ToolFacts,
};
use tokio::sync::mpsc::UnboundedSender;

use super::{Planned, Update, package};
use crate::onboarding::search::is_on_search_path;

/// What the thread found about each tool.
pub(super) async fn facts(
    client: &mut Client,
    extensions: &[Extension],
    path: Option<&OsStr>,
    home: Option<&Path>,
) -> Vec<(&'static AgentTool, ToolFacts)> {
    let mut facts = Vec::new();
    for tool in AGENT_TOOLS {
        let extension_installed = extensions
            .iter()
            .any(|extension| extension.id == tool.extension_id);
        let hooks = if extension_installed {
            hooks_fact(client, tool).await
        } else {
            None
        };
        let found = is_on_search_path(tool.program, path, home);
        facts.push((
            tool,
            ToolFacts {
                found,
                extension_installed,
                hooks,
            },
        ));
    }
    facts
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

/// Installs the adapter if the host has none, and plans the change of the
/// settings file. The thread keeps the change for Apply.
pub(super) async fn plan(
    tool: &'static AgentTool,
    planned: &mut Option<Planned>,
    updates: &UnboundedSender<Update>,
) -> Result<(), ClientError> {
    let mut client = super::client().await?;
    install_adapter(&mut client, tool).await?;
    let plan = client.hook_install_plan(tool.program).await?;
    let change = plan_hook_install(tool.program, &plan)?;
    if change.is_empty() {
        let _ = updates.send(Update::Applied(Subject::Agent(tool)));
        return Ok(());
    }
    let _ = updates.send(Update::Planned(Change::Settings {
        path: change.path.display().to_string(),
        diff: change.diff.clone(),
    }));
    *planned = Some(Planned::Settings(tool, change));
    Ok(())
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
    let (directory, package) = package::inspect(client, tool.package, tool.label).await?;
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
