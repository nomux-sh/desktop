//! The sessions that need the user, across all Projects and all hosts: the
//! order of the attention list and the jump to the next session that needs
//! the user.

use crate::glyph_state::GlyphState;
use crate::hosts::{Hosts, SessionRef};

/// One session of the attention list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attention {
    /// The session and its host.
    pub session: SessionRef,
    /// The state of the session: needs you, done and not seen, or working.
    pub state: GlyphState,
    /// When the daemon saw the state for the first time: milliseconds after
    /// the Unix epoch.
    pub since_ms: u64,
}

/// The place of a state in the list, `None` for a state that is not in it.
fn rank(state: GlyphState) -> Option<u8> {
    match state {
        GlyphState::NeedsYou => Some(0),
        GlyphState::DoneUnseen => Some(1),
        GlyphState::Working => Some(2),
        GlyphState::Error | GlyphState::Idle | GlyphState::NoProcess => None,
    }
}

/// The attention list: the sessions that need the user, then the sessions
/// that are done and not seen, then the sessions that work. In each group
/// the state that is oldest comes first: the one that waits longest. The
/// host and the identifier break a tie, thus the order does not depend on
/// the input. A session in another state is not in the list.
#[must_use]
pub fn attention_order(mut items: Vec<Attention>) -> Vec<Attention> {
    items.retain(|item| rank(item.state).is_some());
    items.sort_by(|a, b| {
        (rank(a.state), a.since_ms, &a.session).cmp(&(rank(b.state), b.since_ms, &b.session))
    });
    items
}

/// The attention list of all shown sessions of all hosts. A host whose link
/// is down still lists its sessions: the state is the last one that the
/// client saw.
#[must_use]
pub fn attention(hosts: &Hosts) -> Vec<Attention> {
    let items = hosts
        .iter()
        .flat_map(|entry| {
            entry.state.shown_sessions().filter_map(|session| {
                let run = entry.state.run(&session.id)?;
                Some(Attention {
                    session: SessionRef::on(entry.id.clone(), &session.id),
                    state: GlyphState::of_session(session, Some(run)),
                    since_ms: run.status.since_ms,
                })
            })
        })
        .collect();
    attention_order(items)
}

/// The session that the jump key goes to: the session that needs the user
/// after `current` in the list, and the first one when `current` is not one
/// of them. The sequence wraps around. `None` if no session needs the user.
#[must_use]
pub fn next_needing_you<'a>(
    list: &'a [Attention],
    current: Option<&SessionRef>,
) -> Option<&'a SessionRef> {
    let waiting: Vec<&Attention> = list
        .iter()
        .filter(|item| item.state == GlyphState::NeedsYou)
        .collect();
    let after = current
        .and_then(|session| waiting.iter().position(|item| &item.session == session))
        .map_or(0, |index| (index + 1) % waiting.len());
    waiting.get(after).map(|item| &item.session)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hosts::HostId;

    fn item(host: HostId, id: &str, state: GlyphState, since_ms: u64) -> Attention {
        Attention {
            session: SessionRef::on(host, id),
            state,
            since_ms,
        }
    }

    fn vps() -> HostId {
        HostId::remote("ada@vps").unwrap()
    }

    #[test]
    fn the_longest_wait_comes_first_across_hosts() {
        let list = attention_order(vec![
            item(vps(), "a", GlyphState::NeedsYou, 300),
            item(HostId::Local, "b", GlyphState::Working, 100),
            item(HostId::Local, "c", GlyphState::NeedsYou, 200),
            item(vps(), "d", GlyphState::DoneUnseen, 50),
            item(vps(), "e", GlyphState::Idle, 1),
        ]);

        let order: Vec<_> = list.iter().map(|item| item.session.id.as_str()).collect();
        assert_eq!(order, ["c", "a", "d", "b"]);
    }

    #[test]
    fn the_host_breaks_a_tie_and_the_input_order_does_not_matter() {
        let local = item(HostId::Local, "same", GlyphState::NeedsYou, 10);
        let remote = item(vps(), "same", GlyphState::NeedsYou, 10);

        let forward = attention_order(vec![local.clone(), remote.clone()]);
        let backward = attention_order(vec![remote, local]);

        assert_eq!(forward, backward);
        assert!(forward[0].session.host.is_local());
    }

    #[test]
    fn the_jump_goes_through_the_hosts_and_wraps() {
        let list = attention_order(vec![
            item(HostId::Local, "a", GlyphState::NeedsYou, 1),
            item(vps(), "b", GlyphState::NeedsYou, 2),
        ]);
        let local = SessionRef::local("a");
        let remote = SessionRef::on(vps(), "b");

        assert_eq!(next_needing_you(&list, None), Some(&local));
        assert_eq!(next_needing_you(&list, Some(&local)), Some(&remote));
        assert_eq!(next_needing_you(&list, Some(&remote)), Some(&local));
        assert_eq!(next_needing_you(&[], None), None);
    }

    #[test]
    fn the_same_identifier_on_another_host_is_another_session() {
        let list = attention_order(vec![
            item(HostId::Local, "same", GlyphState::NeedsYou, 1),
            item(vps(), "same", GlyphState::NeedsYou, 2),
        ]);

        let after_local = next_needing_you(&list, Some(&SessionRef::local("same")));

        assert_eq!(after_local, Some(&SessionRef::on(vps(), "same")));
    }
}
