//! Chat's `duck://` links: a room or a message to open, and the route the app hands back when one
//! is opened.

/// `duck://<chain>/chat/<channel>[/<seq>]`: chat's own tail, the channel
/// percent-encoded by `ducklink` like any segment (`forge:web:3` →
/// `forge%3Aweb%3A3`); none without a chain.
pub fn channel_link(chain: &str, channel: &str, seq: Option<u64>) -> Option<String> {
    let seq = seq.map(|seq| seq.to_string());
    let mut tail = vec![channel];
    tail.extend(seq.as_deref());
    ducklink::mint(chain, ::chat_contract::PROGRAM, &tail)
}

pub fn route_target(route: &str) -> Option<(String, u64)> {
    let opened = in_chat(route)?;
    Some((opened.place, opened.seq))
}

fn in_chat(route: &str) -> Option<Opened> {
    let opens = |place, thread: Option<u64>, seq| Opened {
        place,
        thread: thread.filter(|_| seq > 0),
        seq,
        framed: false,
    };
    let path: Vec<&str> = route.split('/').collect();
    if let Some((at, seq)) =
        conversations_contract::link::of_chat(conversations_contract::link::CHAT_AT, &path)
    {
        let place = crate::place::of_root_key(&at.root_key());
        return Some(opens(place, at.thread(), seq));
    }
    let taken = view::wire::manifest::Taken::of_taken(route, ::chat_contract::ROOM)?;
    let seq = taken.seq.unwrap_or(0);
    if taken.anchor.is_empty() {
        return Some(opens(taken.id, None, seq));
    }
    let anchor = (taken.anchor.iter())
        .map(|(kind, id)| conversations_contract::Part::new(kind, id))
        .collect();
    let at = conversations_contract::Address::at(::chat_contract::room(&taken.id), anchor);
    Some(opens(::chat_contract::place(&at), at.thread(), seq))
}

/// A route the host handed: the place it opens, the seq it lands on, the thread that message is in where
/// the link says it, and whether a frame embeds it.
pub struct Opened {
    pub place: String,
    pub thread: Option<u64>,
    pub seq: u64,
    pub framed: bool,
}

pub fn opened(route: &str) -> Option<Opened> {
    let path: Vec<&str> = route.split('/').collect();
    let embedded =
        conversations_contract::link::of_chat(conversations_contract::link::CHAT_EMBEDDED, &path);
    if let Some((at, seq)) = embedded {
        let place = crate::place::of_root_key(&at.root_key());
        return Some(Opened {
            place,
            thread: None,
            seq,
            framed: true,
        });
    }
    in_chat(route)
}

/// A pressed mention (an account number) becomes `duck://<chain>/identity/<n>`,
/// the link the app opens; any other link is already one and passes through.
/// None when no link can be minted (no chain yet).
pub fn pressed_link(link: String, chain: &str) -> Option<String> {
    match link.parse::<u64>() {
        Ok(account) => ducklink::mint(chain, identity_contract::PROGRAM, &[&account.to_string()]),
        Err(_) => Some(link),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_embedded_route_opens_its_place_framed_and_its_chat_link_unframed() {
        let key = "ducktape-industries/pages page 7\0block:5";
        let at = conversations::Address::of_root_key(key).unwrap();
        let embedded = ::chat::embedded_path(&at, 3).join("/");
        let in_chat = ::chat::conversation_path(&at, 3).join("/");
        assert_eq!(
            embedded,
            "embed/@ducktape-industries/pages/page/7/block:5/3"
        );
        let framed = opened(&embedded).unwrap();
        assert_eq!(framed.place, crate::place::of_root_key(key));
        assert_eq!((framed.seq, framed.framed), (3, true));
        let unframed = opened(&in_chat).unwrap();
        assert_eq!(unframed.place, crate::place::of_root_key(key));
        assert_eq!((unframed.seq, unframed.framed), (3, false));
        let room = opened("embed/12").unwrap();
        assert_eq!(
            (room.place.as_str(), room.seq, room.framed),
            ("embed", 12, false)
        );
        let embedded: Vec<&str> = embedded.split('/').collect();
        assert!(conversations::link::of_chat(conversations::link::CHAT_AT, &embedded).is_none());
    }

    #[test]
    fn a_channel_link_round_trips_through_the_apps_route() {
        let long = format!("forge:{}:{}", "r".repeat(37), u64::MAX);
        for channel in [
            "general",
            "dm-3-5",
            "forge:big-history:3",
            "forge:my.lib:12",
            "a.2E",
            "보고서 #1",
            "50% off?",
            long.as_str(),
        ] {
            let link = channel_link("testnet#0a1b2c3d", channel, Some(42)).unwrap();
            let route = ducklink::Link::parse(&link).unwrap().tail.join("/");
            assert_eq!(route_target(&route), Some((channel.to_owned(), 42)));
        }
        assert_eq!(
            channel_link("testnet#0a1b2c3d", "forge:web:3", None).as_deref(),
            Some("duck://testnet-0a1b2c3d/@ducktape-industries/chat/forge%3Aweb%3A3")
        );
        assert_eq!(route_target("design"), Some(("design".into(), 0)));
        assert_eq!(
            route_target("forge:web:3/7"),
            Some(("forge:web:3".into(), 7))
        );
    }

    #[test]
    fn a_taken_route_opens_its_room_or_its_anchored_place_at_its_message() {
        let route = |anchor: Vec<(String, String)>, seq: Option<u64>| {
            let id = "forge:web:3".to_owned();
            view::wire::manifest::Taken { id, anchor, seq }.route()
        };
        let room = "forge:web:3".to_owned();
        assert_eq!(
            route_target(&route(Vec::new(), Some(9))),
            Some((room.clone(), 9))
        );
        assert_eq!(route_target(&route(Vec::new(), None)), Some((room, 0)));
        let message = conversations::address::MESSAGE;
        let at = conversations::Address::at(
            ::chat::room("forge:web:3"),
            vec![conversations::Part::new(message, "7")],
        );
        let thread = vec![(message.to_owned(), "7".to_owned())];
        assert_eq!(
            route_target(&route(thread, Some(9))),
            Some((::chat::place(&at), 9))
        );
        assert_eq!(route_target("forge:web:3/x"), None);
        let marked = |anchor: Vec<(String, String)>, seq: Option<u64>| {
            let id = "forge:web:3".to_owned();
            view::wire::manifest::Taken { id, anchor, seq }.marked_route(::chat::ROOM)
        };
        let threaded = |root: &str, seq: Option<u64>| {
            let anchor = vec![(message.to_owned(), root.to_owned())];
            opened(&route(anchor, seq)).and_then(|opened| opened.thread)
        };
        assert_eq!(threaded("7", Some(9)), Some(7));
        assert_eq!(threaded("7", None), None, "it names no message");
        let room = ("forge:web:3".to_owned(), 9);
        assert_eq!(route_target(&marked(Vec::new(), Some(9))), Some(room));
        let thread = vec![(message.to_owned(), "7".to_owned())];
        assert_eq!(
            route_target(&marked(thread, Some(9))),
            Some((::chat::place(&at), 9))
        );
        assert_eq!(
            <crate::Chat as view::View>::TAKES,
            [view::wire::manifest::taken_type(
                ::chat::PROGRAM,
                ::chat::ROOM
            )]
        );
    }
}
