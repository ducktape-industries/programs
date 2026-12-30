//! Navigation is an explicit user action. These functions only construct a
//! route; arriving near a resident never creates a room or posts a message.
use messaging_trait::Address;
use rooms_trait::direct;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Talk {
    /// The caller's own direct room with this agent.
    Direct(u64),
    /// The room one of the agent's open conversations is held for.
    Room(Address),
}

impl Talk {
    /// Mint at click time from the current session, not from a captured link
    /// that may belong to the previous account or network. `rooms` is the program that keeps rooms.
    pub fn link(&self, chain: &str, me: Option<u64>, rooms: &str) -> Option<String> {
        let me = me.filter(|me| *me != 0)?;
        match self {
            Self::Direct(agent) if *agent != 0 && *agent != me => {
                ducklink::mint(chain, rooms, &[&direct::between(me, *agent)])
            }
            Self::Room(at) if opens_to(at, me, rooms) => {
                let thread = at.thread().map(|root| root.to_string());
                let room = std::iter::once(at.resource.id.as_str());
                let path: Vec<&str> = room.chain(thread.as_deref()).collect();
                ducklink::mint(chain, rooms, &path)
            }
            Self::Direct(_) | Self::Room(_) => None,
        }
    }
}

/// Whether `me` may open what stands at `at`: a room of the program that keeps them, and no direct room
/// of others.
pub fn opens_to(at: &Address, me: u64, rooms: &str) -> bool {
    let id = &at.resource.id;
    let across = direct::peers_across(id).is_some_and(|(mine, ..)| mine == me);
    let is_mine = across || direct::peer_of(id, me).is_some();
    let is_a_room = at.resource == rooms_trait::room(rooms, id);
    is_a_room && (is_mine || !direct::is_direct(id))
}

#[cfg(test)]
mod tests {
    use super::*;
    use messaging_trait::Resource;

    const CHAIN: &str = "duckpond#725bcad1";
    const ROOMS: &str = "acme/rooms";

    fn at(room: &str, thread: Option<u64>) -> Address {
        Address::in_thread(rooms_trait::room(ROOMS, room), thread)
    }

    fn opened(talk: Talk, me: Option<u64>) -> Option<Vec<String>> {
        let link = talk.link(CHAIN, me, ROOMS)?;
        let link = ducklink::Link::parse(&link).unwrap();
        assert_eq!(link.program, ROOMS);
        Some(link.tail)
    }

    #[test]
    fn singleton_talk_opens_the_callers_own_dm() {
        for (me, room) in [(18, "dm-17-18"), (98, "dm-17-98")] {
            let tail = opened(Talk::Direct(17), Some(me));
            assert_eq!(tail, Some(vec![room.to_owned()]));
        }
    }

    #[test]
    fn missing_or_self_identity_has_no_talk_action() {
        for me in [None, Some(0), Some(17)] {
            assert!(opened(Talk::Direct(17), me).is_none());
        }
        assert!(opened(Talk::Direct(0), Some(18)).is_none());
        assert!(Talk::Direct(17).link("", Some(18), ROOMS).is_none());
    }

    #[test]
    fn a_room_opens_at_its_thread_under_the_program_that_keeps_it() {
        for (place, tail) in [
            (at("j-785", Some(14)), vec!["j-785", "14"]),
            (at("forge:programs:5", None), vec!["forge:programs:5"]),
            (at("보고서 #1", None), vec!["보고서 #1"]),
            (at("dm-17-18", None), vec!["dm-17-18"]),
        ] {
            let opened = opened(Talk::Room(place), Some(18));
            let tail = tail.into_iter().map(str::to_owned).collect();
            assert_eq!(opened, Some(tail));
        }
    }

    #[test]
    fn nothing_but_a_room_and_no_direct_room_of_others_is_opened() {
        let elsewhere = |program: &str, kind: &str| Address::of(Resource::new(program, kind, "x"));
        for place in [
            at("dm-17-98", None),
            at("dm-17-98@4", None),
            elsewhere("acme/files", rooms_trait::ROOM),
            elsewhere(ROOMS, "page"),
        ] {
            assert_eq!(
                opened(Talk::Room(place.clone()), Some(18)),
                None,
                "{place:?}"
            );
        }
    }

    #[test]
    fn new_network_is_used_at_action_time() {
        let link = Talk::Direct(17).link("other#11223344", Some(18), ROOMS);
        let link = link.expect("the caller's own room");
        assert!(link.starts_with("duck://other-11223344/"), "{link}");
    }
}
