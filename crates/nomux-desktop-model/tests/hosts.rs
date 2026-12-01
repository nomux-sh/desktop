//! Several hosts in one window: the host of a session, the attention list
//! across hosts, and a lost host that changes no other host.

mod sample;

use nomux_client::{AgentState, SessionState, Sourced, StatusSource};
use nomux_desktop_model::attention::attention;
use nomux_desktop_model::connection::Link;
use nomux_desktop_model::rail::{TileKind, TileTarget, rail};
use nomux_desktop_model::sidebar::sidebar;
use nomux_desktop_model::{GlyphState, HostId, Hosts, ProjectView, Selection, SessionRef, Tabs};

const DIRECTORY: &str = "/home/user/acme-web";

fn vps() -> HostId {
    HostId::remote("ada@vps").expect("a destination")
}

/// The local host and `ada@vps`. Both have a session `same`; the one on the
/// local host works, the one on the remote host needs the user.
fn two_hosts() -> Hosts {
    let mut hosts = sample::host(
        vec![sample::session(
            "same",
            DIRECTORY,
            "claude",
            SessionState::Running,
        )],
        vec![sample::run("same", AgentState::Working)],
    );
    hosts.add_remote(vps());
    let remote = hosts.get_mut(&vps()).expect("the remote host");
    remote.state = sample::host_state(
        vec![
            sample::session("same", DIRECTORY, "claude", SessionState::Running),
            sample::session("only-remote", DIRECTORY, "claude", SessionState::Running),
        ],
        vec![
            sample::run("same", AgentState::NeedsYou(None)),
            sample::run("only-remote", AgentState::Working),
        ],
    );
    remote.link = Link::Up;
    remote.loaded = true;
    hosts
}

#[test]
fn a_session_belongs_to_the_host_that_has_it() {
    let hosts = two_hosts();

    assert!(hosts.session(&SessionRef::local("same")).is_some());
    assert!(hosts.session(&SessionRef::on(vps(), "same")).is_some());
    assert!(hosts.session(&SessionRef::local("only-remote")).is_none());
    assert!(
        hosts
            .session(&SessionRef::on(vps(), "only-remote"))
            .is_some()
    );
}

#[test]
fn the_attention_list_orders_sessions_of_all_hosts_and_names_the_host() {
    let list = attention(&two_hosts());

    let order: Vec<(&HostId, &str, GlyphState)> = list
        .iter()
        .map(|item| (&item.session.host, item.session.id.as_str(), item.state))
        .collect();
    let vps = vps();
    assert_eq!(
        order,
        [
            (&vps, "same", GlyphState::NeedsYou),
            (&HostId::Local, "same", GlyphState::Working),
            (&vps, "only-remote", GlyphState::Working),
        ]
    );
}

#[test]
fn a_lost_host_changes_nothing_in_another_host() {
    let mut hosts = two_hosts();
    let selection = Selection::default();
    let local_before = rail(&hosts, &selection)
        .into_iter()
        .filter(|tile| matches!(&tile.target, TileTarget::Project(host, _) if host.is_local()))
        .collect::<Vec<_>>();
    let local_sessions_before = hosts.local().state.shown_sessions().count();

    hosts.get_mut(&vps()).expect("the remote host").link = Link::Down {
        reason: "the connection timed out".to_owned(),
    };

    assert_eq!(hosts.local().link, Link::Up);
    assert_eq!(
        hosts.local().state.shown_sessions().count(),
        local_sessions_before
    );
    let local_after = rail(&hosts, &selection)
        .into_iter()
        .filter(|tile| matches!(&tile.target, TileTarget::Project(host, _) if host.is_local()))
        .collect::<Vec<_>>();
    assert_eq!(local_after, local_before);
    let marks: Vec<(String, Option<GlyphState>)> = rail(&hosts, &selection)
        .into_iter()
        .filter_map(|tile| match tile.kind {
            TileKind::Host { state, .. } => Some((tile.name, state)),
            _ => None,
        })
        .collect();
    assert_eq!(
        marks,
        [
            ("This computer".to_owned(), Some(GlyphState::Working)),
            ("vps".to_owned(), Some(GlyphState::Error))
        ]
    );
}

#[test]
fn only_the_selected_host_is_open_and_a_renamed_host_keeps_its_tile() {
    let mut hosts = two_hosts();
    hosts.rename(&vps(), "build-box");
    let mut selection = Selection::default();
    selection.select_host(vps(), &hosts);

    let tiles = rail(&hosts, &selection);

    assert_eq!(tiles.len(), 2, "one tile for each host at the top level");
    let [local, remote] = &tiles[..] else {
        panic!("two tiles");
    };
    assert_eq!(remote.name, "build-box");
    match (&local.kind, &remote.kind) {
        (
            TileKind::Host {
                open: false,
                children: local_children,
                ..
            },
            TileKind::Host {
                open: true,
                label,
                address,
                children,
                ..
            },
        ) => {
            assert_eq!(address, "ada@vps");
            assert!(local_children.is_empty());
            assert_eq!(label, "BB");
            assert!(!children.is_empty());
        }
        other => panic!("unexpected tiles: {other:?}"),
    }
}

#[test]
fn the_rail_names_the_hosts_only_when_a_remote_host_exists() {
    let only_local = sample::host(vec![], vec![]);
    let with_remote = two_hosts();

    let has_label = |hosts: &Hosts| {
        rail(hosts, &Selection::default())
            .iter()
            .any(|tile| matches!(tile.kind, TileKind::Host { .. }))
    };

    assert!(!has_label(&only_local));
    assert!(has_label(&with_remote));
}

#[test]
fn removing_the_selected_host_selects_the_local_host() {
    let mut hosts = two_hosts();
    let mut selection = Selection::default();
    selection.select_host(vps(), &hosts);
    assert_eq!(selection.host(), &vps());

    hosts.remove(&vps());
    selection.reconcile(&hosts);

    assert!(selection.host().is_local());
}

#[test]
fn the_header_names_the_host_and_a_raw_state_uses_the_words_of_a_local_session() {
    let mut hosts = two_hosts();
    hosts.rename(&vps(), "build-box");
    let remote = hosts.get_mut(&vps()).expect("the remote host");
    let mut run = sample::run("same", AgentState::NeedsYou(None));
    run.status.message = Some(Sourced {
        value: "waiting-for-you".to_owned(),
        source: StatusSource::Adapter,
    });
    remote.state.set_agent_tree(nomux_client::AgentTree {
        runs: vec![run],
        attention: None,
    });
    let mut selection = Selection::default();
    selection.select_project(vps(), ProjectView::Project("web".to_owned()), &hosts);

    let content =
        sidebar(&hosts, &selection, &Tabs::default(), 2_000_000, None).expect("a selected Project");

    assert_eq!(content.title, "build-box / acme-web");
    let row = content
        .rows
        .iter()
        .find(|row| row.session_id == "same")
        .expect("the session of the remote host");
    assert_eq!(row.secondary.as_deref(), Some("Needs you"));
}
