//! A sidebar row renders again only when its displayed values change: the
//! paints of each row for a sequence of events of the host.

use std::path::PathBuf;
use std::rc::Rc;

use gpui::{
    AppContext, Context, Entity, IntoElement, ParentElement, Render, Styled, TestAppContext,
    VisualTestContext, Window, div,
};
use nomux_client::{
    AgentRun, AgentState, AgentStatus, AgentTree, EventBody, HostEvent, Node, NodeKind, Session,
    SessionState, Sourced, StatusSource, Workspace, WorkspaceChange, WorkspaceTree,
};
use nomux_desktop_model::{
    HostId, HostState, Hosts, ProjectView, Selection, SessionRef, Tabs, sidebar,
};
use nomux_desktop_theme::DesktopTheme;
use nomux_sidebar::SidebarView;

struct Root {
    sidebar: Entity<SidebarView>,
}

impl Render for Root {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        // As in the window: the sidebar itself is not cached, its rows are.
        div().size_full().child(self.sidebar.clone())
    }
}

fn session(id: &str) -> Session {
    Session {
        id: id.to_owned(),
        name: None,
        state: SessionState::Running,
        pid: None,
        command: vec!["bash".to_owned()],
        working_directory: Some(PathBuf::from("/home/user/web")),
        resolved_working_directory: None,
        size: None,
        started_at: Some(1_000),
        epoch: Some(1),
        restore_policy: None,
        exit: None,
        damage: None,
        last_attached_at: None,
        attached_clients: 0,
        hibernation: None,
        pinned: false,
        sandbox: None,
    }
}

fn run(session_id: &str, state: AgentState, message: Option<&str>) -> AgentRun {
    let status = AgentStatus {
        state,
        source: StatusSource::Adapter,
        since_ms: 1_000_000,
        seen: false,
        message: message.map(|text| Sourced {
            value: text.to_owned(),
            source: StatusSource::Adapter,
        }),
        title: None,
        progress: None,
        tool: None,
    };
    AgentRun {
        session_id: session_id.to_owned(),
        aggregate: status.clone(),
        status,
        children: Vec::new(),
        details: None,
    }
}

fn event(body: EventBody) -> HostEvent {
    HostEvent {
        seq: 1,
        at_ms: 0,
        body,
    }
}

/// One Project, `web`, with the sessions `a`, `b` and `c`.
/// The state of the only host, to change it.
fn local(hosts: &mut Hosts) -> &mut HostState {
    &mut hosts.get_mut(&HostId::Local).expect("the local host").state
}

fn host() -> (Hosts, Selection) {
    let node = Node {
        id: "web".to_owned(),
        parent_id: None,
        name: "web".to_owned(),
        kind: NodeKind::Project {
            directory: PathBuf::from("/home/user/web"),
        },
    };
    let mut host = HostState::default();
    host.set_workspace(Workspace {
        revision: 1,
        tree: WorkspaceTree::from_nodes([node]).expect("a valid tree"),
    });
    host.set_sessions(vec![session("a"), session("b"), session("c")]);
    host.set_agent_tree(AgentTree {
        runs: vec![run("c", AgentState::Working, None)],
        attention: None,
    });
    let mut hosts = Hosts::default();
    local(&mut hosts).clone_from(&host);
    let mut selection = Selection::default();
    selection.select_project(
        HostId::Local,
        ProjectView::Project("web".to_owned()),
        &hosts,
    );
    (hosts, selection)
}

/// Gives the sidebar the content of `host` with the open `tabs`, draws a
/// frame and returns the paints of each row.
fn show_with_tabs(
    host: &Hosts,
    selection: &Selection,
    tabs: &Tabs,
    view: &Entity<SidebarView>,
    cx: &mut VisualTestContext,
) -> Vec<(String, u64)> {
    let content = sidebar::sidebar(host, selection, tabs, 1_000_000, None);
    view.update(cx, |view, cx| view.set_content(content.as_ref(), cx));
    draw(view, cx)
}

/// The same, with no open tab.
fn show(
    host: &Hosts,
    selection: &Selection,
    view: &Entity<SidebarView>,
    cx: &mut VisualTestContext,
) -> Vec<(String, u64)> {
    show_with_tabs(host, selection, &Tabs::default(), view, cx)
}

fn draw(view: &Entity<SidebarView>, cx: &mut VisualTestContext) -> Vec<(String, u64)> {
    cx.update(|window, cx| window.draw(cx).clear(cx));
    view.read_with(cx, |view, cx| {
        view.rows()
            .iter()
            .map(|row| {
                let row = row.read(cx);
                (row.row().session_id.clone(), row.paints())
            })
            .collect()
    })
}

fn paints(rows: &[(String, u64)]) -> Vec<u64> {
    rows.iter().map(|(_, paints)| *paints).collect()
}

#[gpui::test]
fn a_row_paints_again_only_when_its_values_change(cx: &mut TestAppContext) {
    let theme = DesktopTheme::for_appearance(true);
    let sidebar = cx.new(|_| {
        SidebarView::new(
            theme,
            Rc::new(|_, _, _| {}),
            Rc::new(|_, _, _| {}),
            Rc::new(|_, _, _| {}),
        )
    });
    let root = sidebar.clone();
    let (_, cx) = cx.add_window_view(|_, _| Root { sidebar: root });
    let (mut host, selection) = host();

    let first = show(&host, &selection, &sidebar, cx);
    let ids: Vec<&str> = first.iter().map(|(id, _)| id.as_str()).collect();
    assert_eq!(ids, ["a", "b", "c"]);
    assert_eq!(paints(&first), [1, 1, 1]);

    // A load of the same sessions changes no row.
    local(&mut host).set_sessions(vec![session("a"), session("b"), session("c")]);
    assert_eq!(paints(&show(&host, &selection, &sidebar, cx)), [1, 1, 1]);

    // A new message of `c`: only `c` paints.
    local(&mut host).apply_event(&event(EventBody::AgentRunChanged(Box::new(run(
        "c",
        AgentState::Working,
        Some("running the tests"),
    )))));
    assert_eq!(paints(&show(&host, &selection, &sidebar, cx)), [1, 1, 2]);

    // A rename of the Project changes the header, not the rows.
    local(&mut host).apply_event(&event(EventBody::WorkspaceChanged {
        revision: 2,
        change: WorkspaceChange::Renamed {
            id: "web".to_owned(),
            name: "storefront".to_owned(),
        },
    }));
    assert_eq!(paints(&show(&host, &selection, &sidebar, cx)), [1, 1, 2]);

    // A tick of the clock paints the working glyph of `c` only.
    sidebar.update(cx, |view, cx| view.tick(cx));
    assert_eq!(paints(&draw(&sidebar, cx)), [1, 1, 3]);

    // A frame without a change paints nothing.
    assert_eq!(paints(&draw(&sidebar, cx)), [1, 1, 3]);
}

fn attention_paints(view: &Entity<SidebarView>, cx: &mut VisualTestContext) -> Vec<(String, u64)> {
    cx.update(|window, cx| window.draw(cx).clear(cx));
    view.read_with(cx, |view, cx| {
        view.attention_rows()
            .iter()
            .map(|row| {
                let row = row.read(cx);
                (row.row().session_id.clone(), row.paints())
            })
            .collect()
    })
}

#[gpui::test]
fn the_attention_list_paints_only_what_changes_and_hides_when_empty(cx: &mut TestAppContext) {
    let theme = DesktopTheme::for_appearance(true);
    let sidebar = cx.new(|_| {
        SidebarView::new(
            theme,
            Rc::new(|_, _, _| {}),
            Rc::new(|_, _, _| {}),
            Rc::new(|_, _, _| {}),
        )
    });
    let root = sidebar.clone();
    let (_, cx) = cx.add_window_view(|_, _| Root { sidebar: root });
    let (mut host, selection) = host();

    // `c` works: the list has one row, in the tree `c` too.
    show(&host, &selection, &sidebar, cx);
    assert_eq!(attention_paints(&sidebar, cx), [("c".to_owned(), 1)]);

    // A new message of `c` paints its two rows and no other row.
    local(&mut host).apply_event(&event(EventBody::AgentRunChanged(Box::new(run(
        "c",
        AgentState::Working,
        Some("running the tests"),
    )))));
    assert_eq!(paints(&show(&host, &selection, &sidebar, cx)), [1, 1, 2]);
    assert_eq!(attention_paints(&sidebar, cx), [("c".to_owned(), 2)]);

    // A frame without a change paints nothing.
    show(&host, &selection, &sidebar, cx);
    assert_eq!(paints(&draw(&sidebar, cx)), [1, 1, 2]);
    assert_eq!(attention_paints(&sidebar, cx), [("c".to_owned(), 2)]);

    // `c` is done and seen: the list is empty, the section goes away.
    let mut done = run("c", AgentState::Done, None);
    done.status.seen = true;
    local(&mut host).apply_event(&event(EventBody::AgentRunChanged(Box::new(done))));
    show(&host, &selection, &sidebar, cx);
    assert!(attention_paints(&sidebar, cx).is_empty());
}

#[gpui::test]
fn opening_and_closing_a_tab_paints_only_its_row(cx: &mut TestAppContext) {
    let theme = DesktopTheme::for_appearance(true);
    let sidebar = cx.new(|_| {
        SidebarView::new(
            theme,
            Rc::new(|_, _, _| {}),
            Rc::new(|_, _, _| {}),
            Rc::new(|_, _, _| {}),
        )
    });
    let root = sidebar.clone();
    let (_, cx) = cx.add_window_view(|_, _| Root { sidebar: root });
    let (host, selection) = host();
    let mut tabs = Tabs::default();
    assert_eq!(
        paints(&show_with_tabs(&host, &selection, &tabs, &sidebar, cx)),
        [1, 1, 1]
    );

    // The row `b` gets the mark of an open tab: only `b` paints.
    tabs.open(&SessionRef::local("b"));
    assert_eq!(
        paints(&show_with_tabs(&host, &selection, &tabs, &sidebar, cx)),
        [1, 2, 1]
    );

    // The same tabs change no row.
    assert_eq!(
        paints(&show_with_tabs(&host, &selection, &tabs, &sidebar, cx)),
        [1, 2, 1]
    );

    // The tab closes: only `b` paints, and the mark is gone.
    tabs.close(&SessionRef::local("b"));
    assert_eq!(
        paints(&show_with_tabs(&host, &selection, &tabs, &sidebar, cx)),
        [1, 3, 1]
    );
    assert!(sidebar.read_with(cx, |view, cx| {
        view.rows().iter().all(|row| !row.read(cx).row().has_tab)
    }));
}

fn worktree(path: &str) -> nomux_client::Worktree {
    nomux_client::Worktree {
        path: path.to_owned(),
        branch: Some("main".to_owned()),
        head: None,
        is_main: false,
        is_bare: false,
        state: nomux_client::WorktreeState::Idle,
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

/// The sessions `a` and `b` in the worktree `one`, `c` in the worktree
/// `two`.
fn host_with_worktrees() -> (Hosts, Selection) {
    let (mut host, selection) = host();
    let mut sessions = vec![session("a"), session("b"), session("c")];
    sessions[0].working_directory = Some(PathBuf::from("/home/user/web/one"));
    sessions[1].working_directory = Some(PathBuf::from("/home/user/web/one/src"));
    sessions[2].working_directory = Some(PathBuf::from("/home/user/web/two"));
    local(&mut host).set_sessions(sessions);
    local(&mut host).set_worktrees(vec![nomux_client::ProjectWorktrees {
        project_id: "web".to_owned(),
        unavailable_reason: None,
        base_branch: None,
        last_fetch_at_ms: None,
        free_bytes: None,
        file_system_bytes: None,
        worktrees: vec![
            worktree("/home/user/web/one"),
            worktree("/home/user/web/two"),
        ],
    }]);
    (host, selection)
}

fn worktree_paints(view: &Entity<SidebarView>, cx: &mut VisualTestContext) -> Vec<u64> {
    view.read_with(cx, |view, cx| {
        view.worktree_rows()
            .iter()
            .map(|row| row.read(cx).paints())
            .collect()
    })
}

#[gpui::test]
fn closing_and_opening_a_worktree_paints_only_its_row(cx: &mut TestAppContext) {
    let theme = DesktopTheme::for_appearance(true);
    let sidebar = cx.new(|_| {
        SidebarView::new(
            theme,
            Rc::new(|_, _, _| {}),
            Rc::new(|_, _, _| {}),
            Rc::new(|_, _, _| {}),
        )
    });
    let root = sidebar.clone();
    let (_, cx) = cx.add_window_view(|_, _| Root { sidebar: root });
    let (host, mut selection) = host_with_worktrees();

    let first = show(&host, &selection, &sidebar, cx);
    let ids: Vec<&str> = first.iter().map(|(id, _)| id.as_str()).collect();
    assert_eq!(ids, ["a", "b", "c"]);
    assert_eq!(paints(&first), [1, 1, 1]);
    assert_eq!(worktree_paints(&sidebar, cx), [1, 1]);

    // `two` closes: its row paints and `c` goes. The rows above do not move
    // and do not paint.
    selection.toggle_worktree(&HostId::Local, "/home/user/web/two");
    assert_eq!(paints(&show(&host, &selection, &sidebar, cx)), [1, 1]);
    assert_eq!(worktree_paints(&sidebar, cx), [1, 2]);

    // A frame without a change paints nothing.
    assert_eq!(paints(&draw(&sidebar, cx)), [1, 1]);
    assert_eq!(worktree_paints(&sidebar, cx), [1, 2]);

    // `two` opens: its row paints and `c` comes back; the rows above do not
    // paint.
    selection.toggle_worktree(&HostId::Local, "/home/user/web/two");
    assert_eq!(paints(&show(&host, &selection, &sidebar, cx)), [1, 1, 1]);
    assert_eq!(worktree_paints(&sidebar, cx), [1, 3]);
}
