//! The offer of the worktrees, the permissions that Apply gives, and the
//! saved choices.

use nomux_desktop_model::onboarding::{
    Choices, Flow, GitFacts, GitPackage, GitProject, InstalledGit, Offer, Onboarding, Subject,
};

fn project(name: &str) -> GitProject {
    GitProject {
        name: name.to_owned(),
        folder: format!("/home/user/{name}"),
        worktrees: Vec::new(),
    }
}

fn installed(version: &str, folders: &[&str]) -> Option<InstalledGit> {
    Some(InstalledGit {
        version: version.to_owned(),
        granted_folders: folders.iter().map(|folder| (*folder).to_owned()).collect(),
    })
}

fn package() -> GitPackage {
    GitPackage {
        version: "0.3.0".to_owned(),
        folders: vec!["${worktree}".to_owned()],
        process: vec!["git".to_owned()],
        network: false,
        scopes: Vec::new(),
    }
}

fn onboarding(installed: Option<InstalledGit>, names: &[&str], choices: &str) -> Onboarding {
    let mut onboarding = Onboarding::new(Choices::from_text(choices));
    onboarding.set_git_facts(GitFacts {
        installed,
        repositories: names.iter().map(|name| project(name)).collect(),
    });
    onboarding
}

fn label(onboarding: &Onboarding) -> Option<String> {
    onboarding.offer().map(|offer| offer.label())
}

#[test]
fn a_repository_without_the_extension_or_with_an_old_one_gets_the_offer() {
    let none = onboarding(None, &["acme"], "");
    let old = onboarding(installed("0.1.0", &["/home/user/acme"]), &["acme"], "");
    let without_count = onboarding(installed("0.2.0", &["/home/user/acme"]), &["acme"], "");
    assert_eq!(label(&none).as_deref(), Some("Show worktrees"));
    assert_eq!(label(&old).as_deref(), Some("Show worktrees"));
    assert_eq!(
        label(&without_count).as_deref(),
        Some("Show worktrees"),
        "0.2.0 has no count of changed files"
    );
    assert_eq!(label(&onboarding(None, &[], "")), None, "no repository");
}

#[test]
fn a_project_outside_the_granted_folders_gets_its_own_offer() {
    let covered = onboarding(installed("0.3.0", &["/home/user/acme"]), &["acme"], "");
    assert_eq!(label(&covered), None);

    let later = onboarding(
        installed("0.3.0", &["/home/user/acme"]),
        &["acme", "web"],
        "",
    );
    assert_eq!(label(&later).as_deref(), Some("Show worktrees of web"));

    let two = onboarding(
        installed("0.3.0", &["/home/user/acme"]),
        &["web", "api"],
        "",
    );
    assert_eq!(label(&two).as_deref(), Some("Show worktrees of 2 Projects"));
}

#[test]
fn a_granted_folder_covers_complete_path_components_only() {
    let parent = onboarding(installed("0.3.0", &["/home/user"]), &["acme"], "");
    assert_eq!(label(&parent), None, "a folder below a granted folder");

    let sibling = onboarding(installed("0.3.0", &["/home/user/acme"]), &["acme-two"], "");
    assert_eq!(
        label(&sibling).as_deref(),
        Some("Show worktrees of acme-two"),
        "a name that starts like a granted folder is another folder"
    );
}

#[test]
fn not_now_survives_a_restart_and_a_later_project_is_offered_again() {
    let mut first = onboarding(None, &["acme"], "");
    let saved = first.not_now_git().expect("a new choice");
    assert_eq!(first.not_now_git(), None, "saved only once");
    assert_eq!(label(&first), None);
    let restarted = onboarding(None, &["acme"], &saved);
    assert_eq!(label(&restarted), None);

    let mut later = onboarding(
        installed("0.3.0", &["/home/user/acme"]),
        &["acme", "web"],
        "",
    );
    let saved = later.not_now_git().expect("a new choice");
    assert_eq!(label(&later), None);
    let mut restarted = onboarding(
        installed("0.3.0", &["/home/user/acme"]),
        &["acme", "web", "api"],
        &saved,
    );
    assert_eq!(
        label(&restarted).as_deref(),
        Some("Show worktrees of api"),
        "only the dismissed Project stays quiet"
    );
    assert!(restarted.not_now_git().is_some());
}

#[test]
fn the_plan_lists_each_folder_and_keeps_the_old_grants() {
    let facts = GitFacts {
        installed: installed("0.1.0", &["/home/user/acme"]),
        repositories: vec![project("acme"), project("web")],
    };
    let web = project("web");
    let plan = facts.plan(&package(), &[&web], false).expect("a plan");

    assert_eq!(plan.replaces.as_deref(), Some("0.1.0"));
    assert_eq!(plan.version, "0.3.0");
    assert_eq!(
        plan.granted_folders(),
        ["/home/user/acme", "/home/user/web"]
    );
    assert_eq!(
        plan.folders
            .iter()
            .map(|folder| folder.is_new)
            .collect::<Vec<_>>(),
        [false, true]
    );
    assert_eq!(plan.process, ["git"]);
    assert!(!plan.network && plan.scopes.is_empty());
}

fn with_worktrees(name: &str, worktrees: &[&str]) -> GitProject {
    GitProject {
        worktrees: worktrees.iter().map(|path| (*path).to_owned()).collect(),
        ..project(name)
    }
}

#[test]
fn a_worktree_outside_the_granted_folders_is_offered_and_listed_as_new() {
    let acme = with_worktrees("acme", &["/home/user/acme/inside", "/home/user/acme-fix"]);
    let facts = GitFacts {
        installed: installed("0.3.0", &["/home/user/acme"]),
        repositories: vec![acme.clone()],
    };
    assert_eq!(facts.without_worktrees(), [&acme], "the sibling is outside");

    let plan = facts.plan(&package(), &[&acme], false).expect("a plan");
    assert_eq!(
        plan.granted_folders(),
        ["/home/user/acme", "/home/user/acme-fix"],
        "the folder inside the Project is covered and not listed"
    );
    assert_eq!(
        plan.folders
            .iter()
            .map(|folder| folder.is_new)
            .collect::<Vec<_>>(),
        [false, true]
    );

    let covered = GitFacts {
        installed: installed("0.3.0", &["/home/user/acme", "/home/user/acme-fix"]),
        repositories: vec![acme],
    };
    assert!(covered.without_worktrees().is_empty());
}

#[test]
fn a_package_that_asks_for_another_folder_gets_no_plan() {
    let facts = GitFacts::default();
    for folders in [vec!["/etc"], vec!["${worktree}", "/etc"], vec![]] {
        let mut asking = package();
        asking.folders = folders.into_iter().map(str::to_owned).collect();
        assert!(facts.plan(&asking, &[], false).is_err());
    }
}

#[test]
fn nothing_is_granted_before_apply_and_cancel_keeps_the_offer() {
    let mut onboarding = onboarding(None, &["acme"], "");
    assert_eq!(onboarding.apply(), None, "no review yet");

    onboarding.open_git();
    assert_eq!(onboarding.flow(), &Flow::Intro(Subject::Git));
    assert_eq!(onboarding.apply(), None, "the introduction grants nothing");
    assert_eq!(onboarding.confirm(), Some(Subject::Git));
    assert_eq!(onboarding.apply(), None, "the plan is not read yet");

    let (facts, projects, later) = onboarding.git_request();
    assert!(!later);
    let refs: Vec<&GitProject> = projects.iter().collect();
    let plan = facts.plan(&package(), &refs, later).expect("a plan");
    onboarding.review_git(plan);
    onboarding.cancel();

    assert_eq!(onboarding.flow(), &Flow::Idle);
    assert!(matches!(onboarding.offer(), Some(Offer::Git { .. })));
}

#[test]
fn the_choice_for_later_projects_is_saved_with_apply_and_not_with_cancel() {
    let mut onboarding = onboarding(None, &["acme"], "claude\n");
    let review = |onboarding: &mut Onboarding| {
        onboarding.open_git();
        onboarding.confirm();
        let (facts, projects, later) = onboarding.git_request();
        let refs: Vec<&GitProject> = projects.iter().collect();
        onboarding.review_git(facts.plan(&package(), &refs, later).expect("a plan"));
        onboarding.toggle_also_for_later_projects();
    };

    review(&mut onboarding);
    onboarding.cancel();
    assert_eq!(
        onboarding.choices_text(),
        "claude\n",
        "cancel saves nothing"
    );

    review(&mut onboarding);
    assert_eq!(onboarding.apply(), Some(Subject::Git));
    assert_eq!(onboarding.choices_text(), "claude\ngit-later\n");
    let Flow::Working(Subject::Git) = onboarding.flow() else {
        panic!("Apply starts the work: {:?}", onboarding.flow());
    };
}

#[test]
fn a_project_added_later_is_granted_at_once_only_with_the_choice_and_one_time() {
    let granted = installed("0.3.0", &["/home/user/acme"]);
    let mut without = onboarding(granted.clone(), &["acme", "web"], "");
    assert!(!without.automatic_grant_due(), "no choice: no silent grant");

    let mut with = onboarding(granted, &["acme", "web"], "git-later\n");
    assert_eq!(label(&with), None, "no line: the choice grants it");
    assert!(with.automatic_grant_due());
    assert!(!with.automatic_grant_due(), "one try for the same Projects");
    let folders: Vec<String> = with
        .automatic_projects()
        .into_iter()
        .map(|project| project.folder)
        .collect();
    assert_eq!(folders, ["/home/user/web"]);

    let mut missing = onboarding(None, &["acme"], "git-later\n");
    assert!(
        !missing.automatic_grant_due(),
        "no extension: the dialog first"
    );
}
