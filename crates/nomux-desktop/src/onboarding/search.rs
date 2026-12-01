//! Where a program and the adapter packages of the app are on this
//! computer.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

/// The directories that are searched after the `PATH`. An app that the user
/// starts from the desktop gets a short `PATH` without the directories where
/// the tools of a user usually are. A relative entry is below the home
/// directory.
const EXTRA_DIRECTORIES: &[&str] = &[
    ".local/bin",
    ".claude/local",
    ".cargo/bin",
    "/opt/homebrew/bin",
    "/usr/local/bin",
];

/// `true` if `program` is an executable file in a directory of `path` or in
/// one of the extra directories.
pub(super) fn is_on_search_path(program: &str, path: Option<&OsStr>, home: Option<&Path>) -> bool {
    let listed = path.map(std::env::split_paths).into_iter().flatten();
    let extra = EXTRA_DIRECTORIES.iter().filter_map(|directory| {
        let directory = Path::new(directory);
        if directory.is_absolute() {
            Some(directory.to_path_buf())
        } else {
            home.map(|home| home.join(directory))
        }
    });
    listed
        .chain(extra)
        .any(|directory| is_executable(&directory.join(program)))
}

fn is_executable(file: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(file)
        .is_ok_and(|metadata| metadata.is_file() && metadata.permissions().mode() & 0o111 != 0)
}

/// The directory of the adapter package `package` in the app that runs
/// `executable`: `extensions/<package>` next to the executable (the Linux
/// archive), or in `Resources` of the macOS bundle. `None` in a build that
/// has no package.
pub(super) fn bundled_package(package: &str, executable: &Path) -> Option<PathBuf> {
    let directory = executable.parent()?;
    [
        directory.join("extensions"),
        directory.join("../Resources/extensions"),
    ]
    .into_iter()
    .map(|extensions| extensions.join(package))
    .find(|candidate| candidate.join("extension.toml").is_file())
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    fn make_file(path: &Path, mode: u32) {
        std::fs::create_dir_all(path.parent().expect("a parent")).expect("a directory");
        std::fs::write(path, "").expect("a file");
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).expect("a mode");
    }

    #[test]
    fn a_program_is_found_in_the_path_and_in_the_extra_directories_of_the_home() {
        let root = tempfile_directory("search-found");
        make_file(&root.join("bin/claude"), 0o755);
        make_file(&root.join("home/.local/bin/other"), 0o755);

        let path = std::env::join_paths([root.join("bin")]).expect("a path");
        let home = root.join("home");
        assert!(is_on_search_path("claude", Some(&path), Some(&home)));
        assert!(is_on_search_path("other", None, Some(&home)));
        assert!(!is_on_search_path("missing", Some(&path), Some(&home)));
    }

    #[test]
    fn a_file_without_the_execute_bit_is_not_a_program() {
        let root = tempfile_directory("search-mode");
        make_file(&root.join("bin/claude"), 0o644);

        let path = std::env::join_paths([root.join("bin")]).expect("a path");
        assert!(!is_on_search_path("claude", Some(&path), None));
    }

    #[test]
    fn the_package_is_found_next_to_the_executable_and_in_the_resources_of_a_bundle() {
        let root = tempfile_directory("search-package");
        make_file(
            &root.join("linux/extensions/agent-claude/extension.toml"),
            0o644,
        );
        make_file(
            &root.join("Contents/Resources/extensions/agent-claude/extension.toml"),
            0o644,
        );
        std::fs::create_dir_all(root.join("Contents/MacOS")).expect("a directory");

        let linux = bundled_package("agent-claude", &root.join("linux/nomux-desktop"));
        let bundle = bundled_package("agent-claude", &root.join("Contents/MacOS/nomux-desktop"));
        assert_eq!(linux, Some(root.join("linux/extensions/agent-claude")));
        assert_eq!(
            bundle,
            Some(root.join("Contents/MacOS/../Resources/extensions/agent-claude"))
        );
        assert_eq!(
            bundled_package("agent-git", &root.join("linux/nomux-desktop")),
            None
        );
    }

    fn tempfile_directory(name: &str) -> PathBuf {
        let directory =
            std::env::temp_dir().join(format!("nomux-desktop-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(&directory).expect("a directory");
        directory
    }
}
