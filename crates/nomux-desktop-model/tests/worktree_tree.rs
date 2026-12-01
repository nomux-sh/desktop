//! The tree Project > worktree > session: which worktree holds a session,
//! and what the sidebar shows for it.

mod sample;

use nomux_client::{
    AgentState, ProjectWorktrees, SessionState, Worktree, WorktreeFlag, WorktreeState,
};
use nomux_desktop_model::sidebar::sidebar;
use nomux_desktop_model::tree::{owner, place};
use nomux_desktop_model::{GlyphState, HostId, HostState, ProjectView, Selection, Tabs};

const NOW_MS: u64 = 1_000_000;
// The Project directory is `/home/user/acme-web`. The linked worktree
// `OTHER` is outside it.
const MAIN: &str = "/home/user/acme-web/main";
const LINKED: &str = "/home/user/acme-web/main/.worktrees/login";
const OTHER: &str = "/home/user/acme-web-checkout";
const LOOSE: &str = "/home/user/acme-web/notes";

fn worktree(path: &str, branch: &str, is_main: bool) -> Worktree {
    Worktree {
        path: path.to_owned(),
        branch: Some(branch.to_owned()),
        head: None,
        is_main,
        is_bare: false,
        state: WorktreeState::Idle,
        flags: Vec::new(),
        session_ids: Vec::new(),
        size: None,
        last_activity_at_ms: None,
        merged_by: nomux_client::MergedBy::None,
        unpushed_commits: 0,
        refusals: Vec::new(),
        ignored_user_paths: Vec::new(),
        locked_reason: None,
        facts_unavailable_reason: None,
        tool: None,
        mark: nomux_client::Mark::None,
        trash_id: None,
        changed_files: None,
    }
}

fn three() -> Vec<Worktree> {
    vec![
        worktree(MAIN, "main", true),
        worktree(LINKED, "login", false),
        worktree(OTHER, "checkout", false),
    ]
}

fn listed(worktrees: Vec<Worktree>) -> Vec<ProjectWorktrees> {
    vec![ProjectWorktrees {
        project_id: "web".to_owned(),
        unavailable_reason: None,
        base_branch: None,
        last_fetch_at_ms: None,
        free_bytes: None,
        file_system_bytes: None,
        worktrees,
    }]
}

fn host_with(worktrees: Vec<Worktree>) -> HostState {
    let mut host = sample::host_state(
        vec![
            sample::session("m", MAIN, "bash", SessionState::Running),
            sample::session("l", &format!("{LINKED}/src"), "bash", SessionState::Running),
            sample::session("o", OTHER, "bash", SessionState::Running),
            sample::session("x", LOOSE, "bash", SessionState::Running),
        ],
        vec![sample::run("l", AgentState::NeedsYou(None))],
    );
    host.set_worktrees(listed(worktrees));
    host
}

fn selection(host: &HostState) -> Selection {
    let mut selection = Selection::default();
    selection.select_project(
        HostId::Local,
        ProjectView::Project("web".to_owned()),
        &sample::local(host.clone()),
    );
    selection
}

#[test]
fn the_longest_path_holds_a_session_and_a_sibling_prefix_does_not() {
    let worktrees = three();
    let directory = |path: &str| owner(&worktrees, std::path::Path::new(path));
    assert_eq!(directory(MAIN), Some(0));
    assert_eq!(directory("/home/user/acme-web/main/src"), Some(0));
    // The linked worktree is inside the main one: the deeper path wins.
    assert_eq!(
        directory("/home/user/acme-web/main/.worktrees/login/src"),
        Some(1)
    );
    // `main-two` is not inside `main`.
    assert_eq!(directory("/home/user/acme-web/main-two"), None);
    assert_eq!(directory(OTHER), Some(2));
    assert_eq!(directory(LOOSE), None);
}

#[test]
fn a_session_of_a_removed_worktree_goes_to_its_parent_worktree_or_the_project() {
    let host = host_with(three());
    let sessions: Vec<_> = host.shown_sessions().collect();
    let kept = place(&three()[..1], sessions.clone());
    // `l` was in the linked worktree: now the main worktree holds it.
    let held: Vec<&str> = kept.held[0].iter().map(|s| s.id.as_str()).collect();
    assert_eq!(held, ["m", "l"]);
    // The worktree of `o` is gone: the session stays in the Project, loose.
    let ids = |list: &[&nomux_client::Session]| -> Vec<String> {
        list.iter().map(|s| s.id.clone()).collect()
    };
    assert_eq!(ids(&kept.loose), ["o", "x"]);
}

#[test]
fn the_sidebar_shows_a_row_for_each_worktree_and_the_sessions_below_it() {
    let host = host_with(three());
    let content = sidebar(
        &sample::local(host.clone()),
        &selection(&host),
        &Tabs::default(),
        NOW_MS,
        None,
    )
    .expect("a selected Project");
    let names: Vec<(&str, Option<&str>)> = content
        .worktrees
        .iter()
        .map(|row| (row.name.as_str(), row.branch.as_deref()))
        .collect();
    assert_eq!(
        names,
        [
            ("main", Some("main")),
            ("login", Some("login")),
            ("acme-web-checkout", Some("checkout")),
        ]
    );
    let placed: Vec<(&str, u8, Option<&str>)> = content
        .rows
        .iter()
        .map(|row| (row.session_id.as_str(), row.level, row.worktree.as_deref()))
        .collect();
    assert_eq!(
        placed,
        [
            ("x", 0, None),
            ("m", 1, Some(MAIN)),
            ("l", 1, Some(LINKED)),
            ("o", 1, Some(OTHER)),
        ]
    );
    assert_eq!(content.needs_you, 1);
}

#[test]
fn a_closed_worktree_hides_its_sessions_and_shows_the_most_urgent_state_and_the_count() {
    let host = host_with(three());
    let mut selection = selection(&host);
    selection.toggle_worktree(&HostId::Local, LINKED);
    selection.toggle_worktree(&HostId::Local, MAIN);
    let content = sidebar(
        &sample::local(host.clone()),
        &selection,
        &Tabs::default(),
        NOW_MS,
        None,
    )
    .expect("a selected Project");
    let ids: Vec<&str> = content.rows.iter().map(|r| r.session_id.as_str()).collect();
    assert_eq!(ids, ["x", "o"]);
    let closed: Vec<_> = content.worktrees.iter().map(|row| row.closed).collect();
    assert_eq!(
        closed,
        [
            Some((GlyphState::Idle, 1)),
            Some((GlyphState::NeedsYou, 1)),
            None
        ]
    );
    // The header counts a session that a closed worktree hides.
    assert_eq!(content.needs_you, 1);
    selection.toggle_worktree(&HostId::Local, LINKED);
    assert!(selection.is_worktree_open(&HostId::Local, LINKED));
}

#[test]
fn a_project_with_one_worktree_or_none_has_no_worktree_row() {
    for worktrees in [vec![], vec![worktree(MAIN, "main", true)]] {
        let host = host_with(worktrees);
        let content = sidebar(
            &sample::local(host.clone()),
            &selection(&host),
            &Tabs::default(),
            NOW_MS,
            None,
        )
        .expect("a selected Project");
        assert!(content.worktrees.is_empty());
        // `o` is in a worktree outside the Project that the daemon did not list.
        assert_eq!(content.rows.len(), 3);
        assert!(
            content
                .rows
                .iter()
                .all(|row| row.level == 1 && row.worktree.is_none())
        );
    }
}

#[test]
fn a_project_that_is_not_a_repository_has_no_worktrees() {
    let mut host = host_with(three());
    let mut unavailable = listed(three());
    unavailable[0].unavailable_reason = Some("not a git repository".to_owned());
    host.set_worktrees(unavailable);
    assert!(host.worktrees_of("web").is_empty());
}

#[test]
fn a_dirty_worktree_and_a_detached_head_show_in_the_row() {
    let mut dirty = worktree(LINKED, "login", false);
    dirty.flags = vec![WorktreeFlag::Dirty];
    let mut detached = worktree(OTHER, "checkout", false);
    detached.branch = None;
    let host = host_with(vec![worktree(MAIN, "main", true), dirty, detached]);
    let content = sidebar(
        &sample::local(host.clone()),
        &selection(&host),
        &Tabs::default(),
        NOW_MS,
        None,
    )
    .expect("a selected Project");
    let rows = &content.worktrees;
    assert_eq!(rows[0].changes, None);
    assert_eq!(rows[1].changes.as_deref(), Some("changes"), "no count");
    assert_eq!(rows[2].branch, None);
}

#[test]
fn the_row_says_the_number_of_changed_files() {
    let changes = |files: Option<u32>, flags: Vec<WorktreeFlag>| {
        let mut changed = worktree(LINKED, "login", false);
        changed.changed_files = files;
        changed.flags = flags;
        let host = host_with(vec![worktree(MAIN, "main", true), changed]);
        let content = sidebar(
            &sample::local(host.clone()),
            &selection(&host),
            &Tabs::default(),
            NOW_MS,
            None,
        )
        .expect("a selected Project");
        content.worktrees[1].changes.clone()
    };
    let dirty = || vec![WorktreeFlag::Dirty];

    assert_eq!(changes(Some(3), dirty()).as_deref(), Some("3 changes"));
    assert_eq!(changes(Some(1), dirty()).as_deref(), Some("1 change"));
    assert_eq!(changes(Some(0), dirty()), None, "a count of 0 says nothing");
    assert_eq!(changes(Some(0), Vec::new()), None);
    assert_eq!(changes(Some(2), Vec::new()).as_deref(), Some("2 changes"));
    assert_eq!(changes(None, dirty()).as_deref(), Some("changes"));
    assert_eq!(changes(None, Vec::new()), None);
}

#[test]
fn a_bare_entry_and_a_worktree_in_the_trash_are_not_shown() {
    let mut bare = worktree("/home/user/acme-web.git", "main", false);
    bare.is_bare = true;
    let mut trashed = worktree(OTHER, "checkout", false);
    trashed.trash_id = Some("t1".to_owned());
    let mut host = host_with(three());
    host.set_worktrees(listed(vec![bare, worktree(MAIN, "main", true), trashed]));
    assert_eq!(host.worktrees_of("web").len(), 1);
}
