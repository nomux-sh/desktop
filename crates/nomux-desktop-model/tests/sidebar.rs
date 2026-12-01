//! The rows of the sidebar, their sequence, their states and the selection.

mod sample;

use nomux_client::{AgentState, SessionState, Sourced, StatusSource};
use nomux_desktop_model::sidebar::{SessionKind, sidebar};
use nomux_desktop_model::{GlyphState, HostId, Hosts, ProjectView, Selection, SessionRef, Tabs};

const NOW_MS: u64 = 1_000_000 + 5 * 60_000;

#[test]
fn rows_that_need_the_user_come_first_and_the_others_keep_their_sequence() {
    let directory = "/home/user/acme-web";
    let started = |id: &str, started_at: u64| {
        let mut session = sample::session(id, directory, "bash", SessionState::Running);
        session.started_at = Some(started_at);
        session
    };
    // The daemon lists by identifier; the start time is the sequence.
    let host = sample::host(
        vec![
            started("a", 30),
            started("b", 10),
            started("c", 40),
            started("d", 20),
        ],
        vec![
            sample::run("c", AgentState::NeedsYou(None)),
            sample::run("b", AgentState::Working),
        ],
    );
    let mut selection = Selection::default();
    selection.reconcile(&host);
    let content =
        sidebar(&host, &selection, &Tabs::default(), NOW_MS, None).expect("a selected Project");
    let order: Vec<&str> = content
        .rows
        .iter()
        .map(|row| row.session_id.as_str())
        .collect();
    assert_eq!(order, ["c", "b", "d", "a"]);
    assert_eq!(content.needs_you, 1);
    assert_eq!(content.title, "acme-web");
    // The first row is selected when nothing was.
    assert!(content.rows[0].selected);
}

#[test]
fn a_seen_result_is_idle_and_an_unseen_one_is_the_check() {
    let mut done = sample::status(AgentState::Done, false, StatusSource::Adapter);
    assert_eq!(GlyphState::of_status(&done), GlyphState::DoneUnseen);
    done.seen = true;
    assert_eq!(GlyphState::of_status(&done), GlyphState::Idle);
}

#[test]
fn the_priority_is_the_sequence_of_the_specification() {
    let states = [
        GlyphState::NoProcess,
        GlyphState::Idle,
        GlyphState::DoneUnseen,
        GlyphState::Working,
        GlyphState::Error,
    ];
    assert_eq!(GlyphState::most_urgent(states), Some(GlyphState::Error));
    assert_eq!(
        GlyphState::most_urgent([GlyphState::Idle, GlyphState::NoProcess]),
        Some(GlyphState::Idle)
    );
}

#[test]
fn an_agent_row_and_a_dormant_shell_row() {
    let directory = "/home/user/acme-web";
    let mut agent = sample::run("agent", AgentState::Working);
    agent.status.title = Some(Sourced {
        value: "Refactor".to_owned(),
        source: StatusSource::Adapter,
    });
    agent.status.message = Some(Sourced {
        value: "editing parser.rs".to_owned(),
        source: StatusSource::Adapter,
    });
    agent.children = vec![
        sample::child("search", AgentState::Done),
        sample::child("tests", AgentState::Error),
    ];
    let mut shell = sample::session(
        "shell",
        &format!("{directory}/src"),
        "/bin/bash",
        SessionState::Dormant,
    );
    shell.started_at = None;
    let host = sample::host(
        vec![
            sample::session("agent", directory, "claude", SessionState::Running),
            shell,
        ],
        vec![agent],
    );
    let mut selection = Selection::default();
    selection.select_project(HostId::Local, ProjectView::Project("web".to_owned()), &host);
    let content =
        sidebar(&host, &selection, &Tabs::default(), NOW_MS, None).expect("a selected Project");
    let agent_row = &content.rows[0];
    assert_eq!(agent_row.kind, SessionKind::Agent);
    assert_eq!(agent_row.name, "Refactor");
    assert_eq!(agent_row.secondary.as_deref(), Some("editing parser.rs"));
    assert_eq!(agent_row.children, Some((GlyphState::Error, 2)));
    assert_eq!(agent_row.age.as_deref(), Some("5m"));
    let shell_row = &content.rows[1];
    assert_eq!(shell_row.kind, SessionKind::Shell);
    assert_eq!(shell_row.name, "src");
    assert_eq!(shell_row.state, GlyphState::NoProcess);
    assert_eq!(
        shell_row.secondary.as_deref(),
        Some("dormant · restores on open")
    );
    assert_eq!(shell_row.age, None);
}

#[test]
fn a_removed_session_gives_the_selection_to_the_first_row() {
    let directory = "/home/user/acme-web";
    let mut host = sample::host(
        vec![
            sample::session("a", directory, "bash", SessionState::Running),
            sample::session("b", directory, "bash", SessionState::Running),
        ],
        vec![],
    );
    let mut selection = Selection::default();
    selection.reconcile(&host);
    selection.select_session("b");
    host.get_mut(&HostId::Local)
        .expect("the local host")
        .state
        .set_sessions(vec![
            sample::session("a", directory, "bash", SessionState::Running),
            sample::session("b", directory, "bash", SessionState::Ended),
        ]);
    selection.reconcile(&host);
    assert_eq!(selection.session(), Some("a"));
}

#[test]
fn sessions_outside_each_project_have_their_own_view() {
    let host = sample::host(
        vec![sample::session(
            "home",
            "/tmp",
            "bash",
            SessionState::Running,
        )],
        vec![],
    );
    let mut selection = Selection::default();
    selection.reconcile(&host);
    assert_eq!(selection.project(), Some(&ProjectView::Unassigned));
    assert_eq!(selection.session(), Some("home"));
}

/// The names that the rows show, in the sequence of the rows.
fn row_names(host: &Hosts, home: Option<&std::path::Path>) -> Vec<String> {
    let mut selection = Selection::default();
    selection.reconcile(host);
    sidebar(host, &selection, &Tabs::default(), NOW_MS, home)
        .expect("a selected Project")
        .rows
        .into_iter()
        .map(|row| row.name)
        .collect()
}

#[test]
fn a_row_shows_the_session_name_else_the_directory() {
    let directory = "/home/user/acme-web";
    let mut named = sample::session("a", directory, "/bin/zsh", SessionState::Running);
    named.name = Some("dev".to_owned());
    let mut unnamed = sample::session("b", directory, "/bin/zsh", SessionState::Running);
    unnamed.started_at = Some(2_000);
    let mut deeper = sample::session(
        "c",
        &format!("{directory}/crates"),
        "/bin/zsh",
        SessionState::Running,
    );
    deeper.started_at = Some(3_000);
    let mut agent = sample::session("d", directory, "/bin/zsh", SessionState::Running);
    agent.name = Some("deploy".to_owned());
    agent.started_at = Some(4_000);
    let host = sample::host(
        vec![named, unnamed, deeper, agent],
        vec![sample::run("d", AgentState::Working)],
    );
    assert_eq!(
        row_names(&host, None),
        ["dev", "acme-web", "crates", "deploy"]
    );
}

#[test]
fn a_session_in_the_home_directory_shows_a_tilde_not_the_account_name() {
    let host = sample::host(
        vec![sample::session(
            "a",
            "/home/user/acme-web",
            "/bin/zsh",
            SessionState::Running,
        )],
        vec![],
    );
    let home = std::path::Path::new("/home/user/acme-web");
    assert_eq!(row_names(&host, Some(home)), ["~"]);
    assert_eq!(row_names(&host, None), ["acme-web"]);
}

#[test]
fn a_shell_row_shows_the_program_that_the_daemon_reports_else_its_own() {
    let directory = "/home/user/acme-web";
    let mut shell = sample::session("a", directory, "/bin/zsh", SessionState::Running);
    shell.started_at = Some(1_000);
    let mut busy = sample::session("b", directory, "/bin/zsh", SessionState::Running);
    busy.started_at = Some(2_000);
    let mut run = sample::run("b", AgentState::Working);
    run.status.source = StatusSource::ForegroundProgram;
    run.status.tool = Some(Sourced {
        value: "vim".to_owned(),
        source: StatusSource::ForegroundProgram,
    });
    let host = sample::host(vec![shell, busy], vec![run]);
    let mut selection = Selection::default();
    selection.reconcile(&host);
    let content =
        sidebar(&host, &selection, &Tabs::default(), NOW_MS, None).expect("a selected Project");
    let secondary: Vec<Option<&str>> = content
        .rows
        .iter()
        .map(|row| row.secondary.as_deref())
        .collect();
    assert_eq!(secondary, [Some("zsh"), Some("vim")]);
}

#[test]
fn an_agent_without_a_title_shows_its_tool() {
    let directory = "/home/user/acme-web";
    let mut run = sample::run("a", AgentState::Working);
    run.status.tool = Some(Sourced {
        value: "claude".to_owned(),
        source: StatusSource::Adapter,
    });
    let host = sample::host(
        vec![sample::session(
            "a",
            directory,
            "/bin/zsh",
            SessionState::Running,
        )],
        vec![run],
    );
    assert_eq!(row_names(&host, None), ["claude"]);
}

#[test]
fn a_row_with_an_open_tab_has_the_mark() {
    let directory = "/home/user/acme-web";
    let host = sample::host(
        vec![
            sample::session("a", directory, "/bin/zsh", SessionState::Running),
            sample::session("b", directory, "/bin/zsh", SessionState::Running),
        ],
        vec![],
    );
    let mut selection = Selection::default();
    selection.reconcile(&host);
    let mut tabs = Tabs::default();
    tabs.open(&SessionRef::local("b"));
    let content = sidebar(&host, &selection, &tabs, NOW_MS, None).expect("a selected Project");
    let marks: Vec<(&str, bool)> = content
        .rows
        .iter()
        .map(|row| (row.session_id.as_str(), row.has_tab))
        .collect();
    assert_eq!(marks, [("a", false), ("b", true)]);
}
