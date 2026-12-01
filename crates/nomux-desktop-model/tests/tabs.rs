//! The rules of the terminal tabs and of their saved state.

mod sample;

use nomux_client::SessionState;
use nomux_desktop_model::{SessionRef, Tabs};

fn local(id: &str) -> SessionRef {
    SessionRef::local(id)
}

fn ids(tabs: &Tabs) -> Vec<&str> {
    tabs.sessions()
        .iter()
        .map(|session| session.id.as_str())
        .collect()
}

fn active(tabs: &Tabs) -> Option<&str> {
    tabs.active().map(|session| session.id.as_str())
}

fn tabs(sessions: &[&str], active_id: &str) -> Tabs {
    let mut tabs = Tabs::default();
    for id in sessions {
        tabs.open(&local(id));
    }
    tabs.show(&local(active_id));
    tabs
}

#[test]
fn a_click_shows_the_session_in_the_active_tab_and_a_new_tab_goes_after_it() {
    let mut tabs = tabs(&["a", "b"], "a");
    // The active tab shows `c` now: `a` is detached.
    assert_eq!(tabs.show(&local("c")), Some(local("a")));
    assert_eq!(ids(&tabs), ["c", "b"]);
    // A session that has a tab is activated, not shown twice.
    assert_eq!(tabs.show(&local("b")), None);
    assert_eq!(active(&tabs), Some("b"));
    tabs.activate(0);
    tabs.open(&local("d"));
    assert_eq!(ids(&tabs), ["c", "d", "b"]);
    assert_eq!(active(&tabs), Some("d"));
}

#[test]
fn closing_the_active_tab_activates_its_right_neighbour_else_its_left_one() {
    let mut tabs = tabs(&["a", "b", "c"], "b");
    assert_eq!(tabs.close_active(), Some(local("b")));
    assert_eq!(active(&tabs), Some("c"));
    tabs.close_active();
    assert_eq!(active(&tabs), Some("a"));
    tabs.close_active();
    assert_eq!(active(&tabs), None);
    assert_eq!(tabs.close_active(), None);
}

#[test]
fn closing_another_tab_keeps_the_active_one() {
    let mut tabs = tabs(&["a", "b", "c"], "c");
    assert!(tabs.close(&local("a")));
    assert_eq!(active(&tabs), Some("c"));
    assert!(!tabs.close(&local("x")));
}

#[test]
fn the_next_tab_wraps_and_a_moved_tab_stops_at_the_edge() {
    let mut tabs = tabs(&["a", "b", "c"], "c");
    tabs.activate_next(1);
    assert_eq!(active(&tabs), Some("a"));
    tabs.activate_next(-1);
    assert_eq!(active(&tabs), Some("c"));
    tabs.move_active(1);
    assert_eq!(ids(&tabs), ["a", "b", "c"]);
    tabs.move_active(-1);
    assert_eq!(ids(&tabs), ["a", "c", "b"]);
    assert_eq!(active(&tabs), Some("c"));
    tabs.activate(7);
    assert_eq!(active(&tabs), Some("c"));
    tabs.activate_last();
    assert_eq!(active(&tabs), Some("b"));
}

#[test]
fn the_tab_of_a_removed_session_closes() {
    let host = sample::host(
        vec![
            sample::session("a", "/home/user/acme-web", "bash", SessionState::Running),
            sample::session("c", "/home/user/acme-web", "bash", SessionState::Running),
        ],
        vec![],
    );
    let mut tabs = tabs(&["a", "b", "c"], "b");
    tabs.retain_existing(&host);
    assert_eq!(ids(&tabs), ["a", "c"]);
    assert_eq!(active(&tabs), Some("c"));
}

#[test]
fn the_saved_state_gives_the_same_tabs_and_ignores_damaged_lines() {
    let tabs = tabs(&["a1", "b2", "c3"], "b2");
    assert_eq!(tabs.to_text(), "a1\n* b2\nc3\n");
    assert_eq!(Tabs::from_text(&tabs.to_text()), tabs);
    let damaged = Tabs::from_text("a1\n../etc\n\n* a1\nb2\n");
    assert_eq!(ids(&damaged), ["a1", "b2"]);
    assert_eq!(active(&damaged), Some("a1"));
}

#[test]
fn closing_the_other_tabs_keeps_one_tab_and_says_which_ones_closed() {
    let mut tabs = tabs(&["a", "b", "c"], "a");
    assert_eq!(
        tabs.close_others(&local("b")),
        Some(vec![local("a"), local("c")])
    );
    assert_eq!(ids(&tabs), ["b"]);
    assert_eq!(active(&tabs), Some("b"));
    // A session without a tab closes nothing.
    assert_eq!(tabs.close_others(&local("x")), None);
    assert_eq!(ids(&tabs), ["b"]);
}
