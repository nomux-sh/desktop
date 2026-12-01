//! The worktree source: the `nomux.git` extension, and the folders of the
//! Projects that it may read and write.
//!
//! The daemon lists the worktrees of a Project only if the extension is
//! there, is new enough, and has the folder of the Project in its granted
//! folders. This module finds what is missing and plans the change. It
//! plans nothing that the user did not see: the plan lists each permission
//! that the host gets.

use std::path::Path;

use crate::Version;

/// The identifier of the extension.
pub const EXTENSION_ID: &str = "nomux.git";

/// The directory name of the package in the app.
pub const PACKAGE: &str = "git";

/// The first version of the extension that reports the worktrees with the
/// number of changed files. An older one is offered the update.
const FIRST_VERSION_WITH_WORKTREES: &str = "0.3.0";

/// The folder entry of the manifest that stands for a folder of the user.
pub const FOLDER_PLACEHOLDER: &str = "${worktree}";

/// A Project whose folder is a git repository.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitProject {
    /// The name of the Project.
    pub name: String,
    /// The absolute path of its folder.
    pub folder: String,
    /// The absolute paths of its linked worktrees. A linked worktree can be
    /// outside the folder of the Project.
    pub worktrees: Vec<String>,
}

impl GitProject {
    /// The folder of the Project, then the folders of its linked worktrees.
    fn folders(&self) -> impl Iterator<Item = &String> {
        std::iter::once(&self.folder).chain(&self.worktrees)
    }
}

/// `true` if `path` is one of `granted` or is below one of them.
fn is_covered<'a>(mut granted: impl Iterator<Item = &'a String>, path: &str) -> bool {
    granted.any(|folder| Path::new(path).starts_with(folder))
}

/// The extension on the host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledGit {
    /// The version of the extension.
    pub version: String,
    /// The folders that the user approved.
    pub granted_folders: Vec<String>,
}

/// What the client found about the worktree source.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GitFacts {
    /// The extension on the host, if it is there.
    pub installed: Option<InstalledGit>,
    /// The Projects whose folder is a git repository.
    pub repositories: Vec<GitProject>,
}

/// What the manifest of the package in the app asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitPackage {
    /// The version of the package.
    pub version: String,
    /// The folders that the manifest asks for.
    pub folders: Vec<String>,
    /// The programs that the extension starts.
    pub process: Vec<String>,
    /// `true` if the extension opens network connections.
    pub network: bool,
    /// The scopes of host services.
    pub scopes: Vec<String>,
}

/// A folder that the extension gets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderGrant {
    /// The absolute path.
    pub path: String,
    /// `false` if the host has this grant already.
    pub is_new: bool,
}

/// The change that Apply makes, and the permissions that the extension has
/// after it. The user reads this before Apply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitPlan {
    /// The version that Apply installs.
    pub version: String,
    /// The version on the host that Apply replaces. `None` if the
    /// extension is not installed.
    pub replaces: Option<String>,
    /// Each folder that the extension gets.
    pub folders: Vec<FolderGrant>,
    /// The programs that the extension starts.
    pub process: Vec<String>,
    /// `true` if the extension opens network connections.
    pub network: bool,
    /// The scopes of host services.
    pub scopes: Vec<String>,
    /// The user wants the folder of each later Project granted at once.
    pub also_for_later_projects: bool,
}

impl GitPlan {
    /// The folders that Apply grants, with the ones that the host has
    /// already.
    #[must_use]
    pub fn granted_folders(&self) -> Vec<String> {
        self.folders
            .iter()
            .map(|folder| folder.path.clone())
            .collect()
    }
}

impl GitFacts {
    /// `true` if the extension is there and reports the worktrees.
    #[must_use]
    pub fn has_worktree_source(&self) -> bool {
        let first = Version::parse(FIRST_VERSION_WITH_WORKTREES);
        self.installed.as_ref().is_some_and(|installed| {
            let version = Version::parse(&installed.version);
            version.is_some() && version >= first
        })
    }

    /// The Projects whose worktrees the daemon cannot list: each one if the
    /// host has no worktree source, else each one with the folder of the
    /// Project or of a worktree outside the granted folders.
    #[must_use]
    pub fn without_worktrees(&self) -> Vec<&GitProject> {
        let granted = self
            .installed
            .as_ref()
            .filter(|_| self.has_worktree_source())
            .map(|installed| installed.granted_folders.as_slice());
        self.repositories
            .iter()
            .filter(|project| {
                granted.is_none_or(|folders| {
                    project
                        .folders()
                        .any(|path| !is_covered(folders.iter(), path))
                })
            })
            .collect()
    }

    /// The plan that sets up the worktree source for `projects` with the
    /// package of the app. The folders that the host has granted stay.
    ///
    /// # Errors
    ///
    /// Returns the reason if the manifest asks for a folder that is not
    /// the folder of a worktree.
    pub fn plan(
        &self,
        package: &GitPackage,
        projects: &[&GitProject],
        also_for_later_projects: bool,
    ) -> Result<GitPlan, String> {
        if package.folders != [FOLDER_PLACEHOLDER] {
            return Err(format!(
                "{EXTENSION_ID} {} asks for more than the folders of your Projects: nomux \
                 installs nothing",
                package.version
            ));
        }
        let mut folders: Vec<FolderGrant> = self
            .installed
            .iter()
            .flat_map(|installed| &installed.granted_folders)
            .map(|path| FolderGrant {
                path: path.clone(),
                is_new: false,
            })
            .collect();
        for path in projects.iter().flat_map(|project| project.folders()) {
            if !is_covered(folders.iter().map(|folder| &folder.path), path) {
                folders.push(FolderGrant {
                    path: path.clone(),
                    is_new: true,
                });
            }
        }
        Ok(GitPlan {
            version: package.version.clone(),
            replaces: self
                .installed
                .as_ref()
                .map(|installed| installed.version.clone()),
            folders,
            process: package.process.clone(),
            network: package.network,
            scopes: package.scopes.clone(),
            also_for_later_projects,
        })
    }
}
