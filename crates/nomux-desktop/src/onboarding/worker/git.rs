//! The setup of the worktrees: the git extension, and the folders of the
//! Projects that it may read and write.
//!
//! An installed extension keeps its folders and its version until the host
//! removes it, thus a new folder or a new version is a removal and an
//! installation in one step. The installation grants the folders and the
//! permissions that the plan lists, and no more.

use std::path::{Path, PathBuf};

use nomux_client::{Client, ClientError, Extension, ExtensionPermissions, NodeKind};
use nomux_desktop_model::onboarding::{
    Change, GIT_EXTENSION_ID, GIT_PACKAGE, GitFacts, GitPackage, GitPlan, GitProject, InstalledGit,
    Subject,
};
use tokio::sync::mpsc::UnboundedSender;

use super::{GitRequest, Planned, Update, package};

/// The plan and the package that Apply installs.
pub(super) struct Install {
    plan: GitPlan,
    directory: PathBuf,
}

impl Install {
    /// Replaces the extension on the host with the package of the app, with
    /// the permissions of the plan.
    pub(super) async fn apply(self) -> Result<(), ClientError> {
        let mut client = super::client().await?;
        if self.plan.replaces.is_some() {
            client.remove_extension(GIT_EXTENSION_ID).await?;
        }
        let granted = ExtensionPermissions {
            fs: self.plan.granted_folders(),
            process: self.plan.process,
            network: self.plan.network,
            scopes: self.plan.scopes,
        };
        client.install_extension(&self.directory, granted).await?;
        Ok(())
    }
}

/// What the thread found about the git extension and the Projects that are
/// git repositories. A repository has a `.git` entry in its folder: the
/// client runs no `git`.
pub(super) async fn facts(
    client: &mut Client,
    extensions: &[Extension],
) -> Result<GitFacts, ClientError> {
    let installed = extensions
        .iter()
        .find(|extension| extension.id == GIT_EXTENSION_ID)
        .map(|extension| InstalledGit {
            version: extension.version.clone(),
            granted_folders: extension.granted.fs.clone(),
        });
    let workspace = client.workspace().await?;
    let repositories = workspace
        .tree
        .nodes()
        .into_iter()
        .filter_map(|node| match &node.kind {
            NodeKind::Project { directory } if directory.join(".git").exists() => {
                Some(GitProject {
                    name: node.name.clone(),
                    folder: directory.to_string_lossy().into_owned(),
                    worktrees: linked_worktrees(directory),
                })
            }
            _ => None,
        })
        .collect();
    Ok(GitFacts {
        installed,
        repositories,
    })
}

/// Inspects the package of the app and plans the change. The thread keeps
/// the plan for Apply.
pub(super) async fn plan(
    request: GitRequest,
    planned: &mut Option<Planned>,
    updates: &UnboundedSender<Update>,
) -> Result<(), ClientError> {
    let install = make_install(request).await?;
    let _ = updates.send(Update::Planned(Change::Permissions(install.plan.clone())));
    *planned = Some(Planned::Git(install));
    Ok(())
}

/// Grants the folders of the Projects with no review: the user chose "Also
/// for Projects that I add later" when the user read the permissions.
pub(super) async fn grant_at_once(
    request: GitRequest,
    updates: &UnboundedSender<Update>,
) -> Result<(), ClientError> {
    make_install(request).await?.apply().await?;
    let _ = updates.send(Update::Applied(Subject::Git));
    super::check(updates).await
}

async fn make_install(request: GitRequest) -> Result<Install, ClientError> {
    let mut client = super::client().await?;
    let (directory, inspected) = package::inspect(&mut client, GIT_PACKAGE, "Git").await?;
    if inspected.id != GIT_EXTENSION_ID {
        return Err(ClientError::Failed(format!(
            "the package of the app is {}, not {GIT_EXTENSION_ID}: nomux installs nothing",
            inspected.id
        )));
    }
    let requested = inspected.requested;
    let package = GitPackage {
        version: inspected.version,
        folders: requested.fs,
        process: requested.process,
        network: requested.network,
        scopes: requested.scopes,
    };
    let projects: Vec<&GitProject> = request.projects.iter().collect();
    let plan = request
        .facts
        .plan(&package, &projects, request.also_for_later_projects)
        .map_err(ClientError::Failed)?;
    Ok(Install { plan, directory })
}

/// The folders of the linked worktrees of the repository in `directory`.
/// Git keeps a `gitdir` file for each one in `.git/worktrees/<name>`; it
/// holds the path of the `.git` file of the worktree. A worktree whose
/// folder is gone is not listed.
fn linked_worktrees(directory: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(directory.join(".git/worktrees")) else {
        return Vec::new();
    };
    let mut folders: Vec<String> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| std::fs::read_to_string(entry.path().join("gitdir")).ok())
        .filter_map(|text| {
            let git_file = Path::new(text.trim());
            git_file
                .parent()
                .filter(|folder| folder.is_dir())
                .map(Path::to_path_buf)
        })
        .map(|folder| folder.to_string_lossy().into_owned())
        .collect();
    folders.sort();
    folders
}
