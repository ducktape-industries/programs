//! Human typing publications follow input events; explicit holds remain independent.
use super::*;
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Debug, PartialEq)]
enum Told {
    Posted(String),
    Broke(String, Option<u64>),
}

fn told(cx: &TestAppContext) -> Vec<Told> {
    cx.host()
        .requests::<Submit<::conversations::Conversations>>()
        .into_iter()
        .filter_map(|op| match op {
            conversations::Op::Post {
                at:
                    conversations::Address {
                        resource: conversations::Resource { id: channel_id, .. },
                        ..
                    },
                ..
            } => Some(Told::Posted(channel_id)),
            conversations::Op::Break {
                resource: conversations::Resource { id: channel_id, .. },
                thread,
                ..
            } => Some(Told::Broke(channel_id, thread)),
            _ => None,
        })
        .collect()
}

fn published(cx: &TestAppContext) -> Vec<(String, Option<u64>)> {
    cx.host()
        .requests::<LivePublishTrack>()
        .into_iter()
        .map(|ask| {
            let under = ask.track.name.rsplit('/').next().unwrap();
            let root = if under == "foot" {
                None
            } else {
                Some(under.parse().unwrap())
            };
            (ask.track.room, root)
        })
        .collect()
}

fn holder(principal: u64, kind: conversations::Holding, height: u64) -> conversations::Holder {
    conversations::Holder {
        principal: Principal::Account(principal),
        kind,
        height,
    }
}

type Held = Rc<RefCell<Vec<(Option<u64>, conversations::Holder)>>>;

fn busy_room(cx: &TestAppContext, owner: u64, busy: Held) {
    let mut room = rooms_alone(move |query| {
        Ok(match query {
            Asked::Chat(Query::Channels { .. }) => {
                let mut general = channel("general", "General", 3);
                general.channel.owner = Principal::Account(owner);
                Answer::Rooms(page(vec![general, channel("dm-7-8", "dm", 1)]))
            }
            query => chat_reply(query),
        })
    });
    answer_both(&cx.host(), move |query| match query {
        Asked::Talk(conversations::Query::Busy {
            resource: conversations::Resource { id: channel_id, .. },
            thread,
            for_account,
        }) => {
            assert_eq!((channel_id.as_str(), for_account), ("general", 7));
            let held = busy.borrow();
            let held = held.iter().find(|(at, _)| *at == thread);
            Ok(Answer::Talk(conversations::Reply::Busy(
                held.map(|(_, holder)| holder.clone()),
            )))
        }
        query => room(query),
    });
}

#[test]
fn a_held_foot_says_who_holds_it_since_when_and_its_writer_breaks_it() {
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    let held = Rc::new(RefCell::new(vec![(
        None,
        holder(8, conversations::Holding::Lease, 42),
    )]));
    busy_room(&cx, 7, held.clone());
    let _view = cx.open::<Chat>();
    seat(&mut cx);
    cx.simulate_click("chat-sidebar-channel-general");
    cx.run_until_parked();
    let asked = cx.host().requests::<Ask<::conversations::Conversations>>();
    let foot = conversations::Query::Busy {
        resource: ::chat::room("general"),
        thread: None,
        for_account: 7,
    };
    assert!(asked.contains(&foot), "{asked:?}");
    assert!(
        cx.has_text("reviewer is answering here since block 42"),
        "{:?}",
        cx.texts()
    );
    let line = cx.interactivity("chat-busy-timeline");
    assert_eq!(line.role, Some(view::Role::Status));
    cx.simulate_click("chat-busy-timeline-break");
    cx.run_until_parked();
    assert_eq!(told(&cx), vec![Told::Broke("general".into(), None)]);
    held.borrow_mut().clear();
    let ended = conversations::tables::LEASES.key(&(::chat::room("general").key(), None::<u64>));
    cx.host()
        .stream::<Changes<::conversations::Conversations>>()
        .send(block(4, vec![ended]));
    cx.run_until_parked();
    assert!(cx.find("chat-busy-timeline").is_none(), "{:?}", cx.texts());
    assert!(!cx.has_text("reviewer is answering here since block 42"));
}

#[test]
fn a_held_thread_says_so_and_breaks_under_its_root() {
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    let held = Rc::new(RefCell::new(vec![(
        Some(2),
        holder(10, conversations::Holding::Lease, 5),
    )]));
    busy_room(&cx, 7, held);
    let view = cx.open::<Chat>();
    seat(&mut cx);
    cx.simulate_click("chat-sidebar-channel-general");
    cx.run_until_parked();
    assert!(cx.find("chat-busy-timeline").is_none(), "the foot is free");
    thread(&mut cx, &view, 2);
    let asked = cx.host().requests::<Ask<::conversations::Conversations>>();
    let under = conversations::Query::Busy {
        resource: ::chat::room("general"),
        thread: Some(2),
        for_account: 7,
    };
    assert!(asked.contains(&under), "{asked:?}");
    assert!(cx.has_text("ada is answering here since block 5"));
    cx.simulate_click("chat-busy-thread-break");
    cx.run_until_parked();
    assert_eq!(told(&cx), vec![Told::Broke("general".into(), Some(2))]);
}

#[test]
fn on_a_phone_a_held_foot_says_so_too() {
    let (mut cx, _view) = super::phone::phone();
    let held = Rc::new(RefCell::new(vec![(
        None,
        holder(8, conversations::Holding::Lease, 42),
    )]));
    busy_room(&cx, 7, held);
    cx.simulate_click("chat-rooms-channel-general");
    cx.run_until_parked();
    assert!(
        cx.has_text("reviewer is answering here since block 42"),
        "{:?}",
        cx.texts()
    );
    assert!(cx.find("chat-busy-timeline-break").is_some());
}

#[test]
fn typing_publishes_once_and_emptying_drops_the_track() {
    let (mut cx, _view) = opened();
    let track = cx.host().stream::<LivePublishTrack>();
    cx.simulate_input("draft-general/editor", "h");
    cx.run_until_parked();
    assert_eq!(
        published(&cx),
        [(conversations::typing_room("general"), None)]
    );
    assert!(track.subscribed());
    cx.simulate_input("draft-general/editor", "hello");
    cx.run_until_parked();
    assert_eq!(published(&cx).len(), 1);
    cx.simulate_input("draft-general/editor", "");
    cx.run_until_parked();
    assert!(!track.subscribed());
    assert!(told(&cx).is_empty());
}

#[test]
fn leaving_keeps_words_but_drops_publication_and_returning_does_not_publish() {
    let (mut cx, view) = opened();
    let track = cx.host().stream::<LivePublishTrack>();
    cx.simulate_input("draft-general/editor", "half a thought");
    cx.run_until_parked();
    assert!(track.subscribed());
    home(&mut cx, &view);
    cx.simulate_click("chat-sidebar-dm-8");
    cx.run_until_parked();
    assert!(!track.subscribed());
    home(&mut cx, &view);
    cx.simulate_click("chat-sidebar-channel-general");
    cx.run_until_parked();
    assert_eq!(published(&cx).len(), 1);
    view.read(|chat| assert_eq!(chat.drafts["draft-general"].body(), "half a thought"));
}

#[test]
fn sending_drops_publication_and_new_input_begins_another() {
    let (mut cx, _view) = opened();
    cx.host().handle::<HostId>(|kind| Ok(format!("{kind}-1")));
    let track = cx.host().stream::<LivePublishTrack>();
    cx.simulate_focus("draft-general/editor");
    cx.simulate_input("draft-general/editor", "mine");
    cx.run_until_parked();
    assert!(track.subscribed());
    cx.simulate_field_key("draft-general/editor", "enter");
    cx.run_until_parked();
    assert!(!track.subscribed());
    assert_eq!(told(&cx), [Told::Posted("general".into())]);
    cx.simulate_input("draft-general/editor", "next");
    cx.run_until_parked();
    assert!(track.subscribed());
    assert_eq!(published(&cx).len(), 2);
}

#[test]
fn restoring_cached_words_never_publishes_them() {
    let (mut cx, _view) = opened();
    cx.simulate_input("draft-general/editor", "saved words");
    cx.run_until_parked();
    let (restored, view) = restored(&cx);
    view.read(|chat| assert_eq!(chat.drafts["draft-general"].body(), "saved words"));
    assert!(published(&restored).is_empty());
}

#[test]
fn the_last_composer_typed_from_empty_owns_the_single_publication() {
    let (mut cx, view) = opened();
    thread(&mut cx, &view, 2);
    cx.simulate_input("draft-general/2/editor", "reply");
    cx.run_until_parked();
    cx.simulate_input("draft-general/editor", "post");
    cx.run_until_parked();
    assert_eq!(
        published(&cx),
        [
            (conversations::typing_room("general"), Some(2)),
            (conversations::typing_room("general"), None),
        ]
    );
    cx.simulate_input("draft-general/editor", "");
    cx.run_until_parked();
    assert!(!cx.host().stream::<LivePublishTrack>().subscribed());
}

#[test]
fn revoked_typing_reopens_and_waits_for_authorized_grants() {
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    let watches = Rc::new(std::cell::Cell::new(0));
    let called = watches.clone();
    cx.host().ends::<LiveTracks>(move |_| {
        let n = called.get();
        called.set(n + 1);
        if n == 0 {
            Err(Error::new("not_granted", "revoked"))
        } else {
            Ok(Watching::Waiting)
        }
    });
    let publications = Rc::new(std::cell::Cell::new(0));
    let called = publications.clone();
    cx.host().ends::<LivePublishTrack>(move |_| {
        let n = called.get();
        called.set(n + 1);
        if n == 0 {
            Err(Error::new("not_granted", "revoked"))
        } else {
            Ok(Publishing::Waiting)
        }
    });
    let view = cx.open::<Chat>();
    cx.run_until_parked();
    seat(&mut cx);
    cx.simulate_click("chat-sidebar-channel-general");
    cx.run_until_parked();
    cx.simulate_input("draft-general/editor", "words");
    cx.run_until_parked();
    assert_eq!(watches.get(), 2);
    assert_eq!(publications.get(), 2);
    view.read(|chat| assert!(chat.typists().is_empty()));
    assert!(
        cx.host()
            .requests::<Submit<::conversations::Conversations>>()
            .contains(&conversations::Op::PrepareLive {
                resource: ::chat::room("general")
            })
    );
    cx.host()
        .stream::<Changes<::conversations::Conversations>>()
        .send(block(5, posted("general")));
    cx.run_until_parked();
    assert_eq!(watches.get(), 2);
    assert_eq!(publications.get(), 2);
}
