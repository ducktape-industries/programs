//! The same room on Desk under a pointer and a finger, from its first visit on this device
//! through a new reply while the reader was away. A notice has a light of its own.
use std::cell::Cell;

use messaging_trait::{Address, Places, Query, Resource};
use view::methods::{
    HostVisible, PartRead, ReadPart, ReadPlace, ReadPlaces, TellShown, Unseen, WatchReadParts,
    WatchReadPlaces, WatchSlotUnread, refusal,
};

use super::*;

pub(super) fn without_origins(cx: &TestAppContext) {
    cx.host()
        .refuse::<WatchReadParts>(refusal::UNKNOWN_REQUEST, "no display starts");
}

fn visit(cx: &mut TestAppContext, touch: bool) {
    let row = phone::row("notes");
    if touch {
        phone::tap(cx, &row);
        cx.host().stream::<HostVisible>().send(false);
        cx.simulate_drawn(false);
    } else {
        cx.simulate_click(&row);
    }
    cx.run_until_parked();
}

fn back(cx: &mut TestAppContext, touch: bool) {
    if touch {
        cx.simulate_drawn(true);
        cx.host().stream::<HostVisible>().send(true);
    }
    cx.run_until_parked();
}

fn dotted(cx: &TestAppContext) -> bool {
    cx.find(&format!("unread-{}", open_key("chat", "notes")))
        .is_some()
}

#[test]
fn opening_a_room_never_lights_an_old_reply_and_one_press_reads_a_new_one() {
    for touch in [false, true] {
        let mut cx = TestAppContext::new();
        workspace_host(&cx, &Rc::new(Tree::default()));
        if touch {
            cx.simulate_touch(true);
            cx.simulate_resize(390., 844.);
        }
        let reply = Rc::new(Cell::new(7));
        let root = Rc::new(Cell::new(8));
        let (thread, post) = (reply.clone(), root.clone());
        let answering = Rc::new(Cell::new(false));
        let has_head = answering.clone();
        cx.host().fills(
            messaging_trait::NAME,
            Some("ducktape-industries/conversations"),
        );
        cx.host().handle::<TellShown>(|_| Ok(()));
        (cx.host()).handle_or_hold::<Asked<messaging_trait::Asked>>(move |query| {
            let answer = match query {
                Query::Heads {
                    of: Places::Unread(read),
                    ..
                } => {
                    let [(at, position)] = read.as_slice() else {
                        panic!("expected just the room on Desk");
                    };
                    if (position.timeline, position.since) == (12, 8) {
                        return None;
                    }
                    let new_root = post.get() > position.timeline.max(position.since);
                    let new_reply = thread.get() > position.since;
                    are_at((new_root | new_reply).then(|| at.clone()).into_iter())
                }
                Query::Heads {
                    of: Places::HeardBy(_),
                    ..
                } => hears(&[]),
                other if has_head.get() => newest_is(other, thread.get().max(post.get())),
                _ => return None,
            };
            Some(Ok(answer))
        });
        called(&cx, |id| Some(id.to_owned()));
        let talk = cx.host().stand::<messaging_trait::Asked>();
        let rail = cx.host().stream::<WatchSlotRail>();
        let places = cx.host().stream::<WatchReadPlaces>();
        let parts = cx.host().stream::<WatchReadParts>();
        let centre = cx.host().stream::<WatchSlotUnread>();
        let openings = seated(&mut cx);
        rail.send(wearing(&[("chat", "icons/messages-square.svg")]));
        openings.send(opened(0, "chat", "notes", "#notes"));
        cx.run_until_parked();
        assert!(!dotted(&cx));
        visit(&mut cx, touch);
        let room = Address::of(Resource::new("chat", "room", "notes"));
        let conversation = messaging_trait::link::path(&room, None).join("/");
        let timeline = |read_to| ReadPlaces {
            places: vec![ReadPlace {
                conversation: conversation.clone(),
                read_to,
                ..ReadPlace::default()
            }],
        };
        places.send(timeline(8));
        cx.run_until_parked();
        if !touch {
            assert!(!dotted(&cx), "nothing lights before the start arrives");
        }
        let asked = ReadPart {
            conversation: conversation.clone(),
            thread: None,
        };
        assert_eq!(cx.host().requests::<WatchReadParts>(), [vec![asked]]);
        parts.send(vec![PartRead {
            read_to: Some(8),
            display_after: Some(8),
            ..PartRead::default()
        }]);
        cx.run_until_parked();
        if !touch {
            assert!(!dotted(&cx), "old replies leave the open room unmarked");
        }
        root.set(10);
        talk.moved();
        cx.run_until_parked();
        places.send(timeline(10));
        back(&mut cx, touch);
        assert!(!dotted(&cx), "a new root read in the room");
        assert!(cx.host().requests::<TellShown>().is_empty());

        reply.set(11);
        talk.moved();
        cx.run_until_parked();
        assert!(dotted(&cx), "a new reply away from the room");
        visit(&mut cx, touch);
        root.set(12);
        places.send(timeline(12));
        cx.run_until_parked();
        let queries = cx.host().requests::<Asked<messaging_trait::Asked>>();
        let still_out = queries.iter().any(|query| match query {
            Query::Heads {
                of: Places::Unread(read),
                ..
            } => read.iter().any(|(_, p)| (p.timeline, p.since) == (12, 8)),
            _ => false,
        });
        assert!(still_out, "reading a root does not pass the reply");
        answering.set(true);
        cx.host().answer_held::<Asked<messaging_trait::Asked>>();
        cx.run_until_parked();
        let told = cx.host().requests::<TellShown>();
        assert_eq!(told.len(), 1);
        assert_eq!(told[0].conversation, conversation);
        assert_eq!(told[0].since, 12);
        assert_eq!(told[0].read_to, 12);
        assert_eq!(told[0].unseen, Unseen::through(12));
        places.send(ReadPlaces { places: told });
        cx.run_until_parked();
        back(&mut cx, touch);
        assert!(
            !dotted(&cx),
            "the old timeline question cannot hold the dot"
        );
        centre.send(unread(&[("chat", "notes", 1)]));
        cx.run_until_parked();
        assert!(dotted(&cx), "the centre still names this room");
    }
}
