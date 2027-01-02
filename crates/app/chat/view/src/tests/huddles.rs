//! A room's huddle: the header says one is live and opens huddle's view at the room, and the list
//! marks the room holding it.
use super::*;

type Calls = view::methods::Query<calls_trait::Asked>;

const ME: u64 = 7;

pub(super) fn live_in(cx: &TestAppContext, room: String) {
    live_with(cx, room, vec![2, 3]);
}

/// A huddle live in `room`, with `joined` in it.
fn live_with(cx: &TestAppContext, room: String, joined: Vec<u64>) {
    cx.host()
        .handle::<Calls>(move |asked| Ok(held(asked, Some((room.as_str(), joined.as_slice())))));
    moved(cx);
}

/// What the program that keeps calls answers with one on in a room, or with none.
pub(super) fn held(asked: calls_trait::Query, on: Option<(&str, &[u64])>) -> calls_trait::Reply {
    let calls_trait::Query::At { places } = asked;
    let held = |at: calls_trait::Address| {
        let channel = at.resource.id.clone();
        let place = huddle::Place {
            thread: at.thread(),
            channel,
        };
        let joined = on.filter(|(room, _)| place.channel == **room && place.thread.is_none());
        Some(abi::open::Open::of(&calls_trait::Held {
            joined: joined.map_or_else(Vec::new, |(_, joined)| joined.to_vec()),
            path: place.path(),
        }))
    };
    calls_trait::Reply::At(places.into_iter().map(held).collect())
}

fn moved(cx: &TestAppContext) {
    cx.host().stand::<calls_trait::Asked>().moved();
}

#[test]
fn a_live_huddle_shows_in_the_header_and_the_list_and_opens_at_the_room() {
    let (mut cx, view) = opened();
    let (room, chain) = cx.update(&view, |chat, _, _| {
        let room = chat.room.as_ref().map(|room| room.id.clone()).unwrap();
        (room, chat.session.chain_id.clone())
    });
    assert!(cx.has_text("Huddle"), "{:?}", cx.texts());
    live_in(&cx, room.clone());
    cx.run_until_parked();
    assert!(
        cx.find("chat-room-huddle-live").is_none(),
        "the join button already names the count"
    );
    assert!(cx.has_text("Join huddle \u{b7} 2"));
    assert!(cx.style("chat-room-huddle").background.is_some());
    cx.simulate_resize(342., 640.);
    assert!(
        cx.has_text("Join huddle \u{b7} 2"),
        "a live huddle keeps its words"
    );
    cx.host().handle::<view::methods::LinkVisit>(|_| Ok(()));
    cx.simulate_click("chat-room-huddle");
    cx.run_until_parked();
    assert_eq!(
        cx.host()
            .visited(view::methods::LinkPlace::Window)
            .last()
            .cloned(),
        ducklink::mint(&chain, huddle::PROGRAM, &["place", &room])
    );
    home(&mut cx, &view);
    assert!(
        cx.find(&format!("chat-sidebar-channel-{room}-huddle"))
            .is_some()
    );
}

#[test]
fn the_huddle_the_reader_is_in_is_returned_to_and_not_joined() {
    for touch in [false, true] {
        let (mut cx, view) = opened();
        cx.simulate_touch(touch);
        let room = view.read(|chat| chat.room_id());
        let press = |cx: &TestAppContext| match touch {
            true => (cx.interactivity("chat-room-huddle").aria.label.as_deref()).map(str::to_owned),
            false => ["Return to huddle", "Join huddle \u{b7} 2"]
                .into_iter()
                .find(|words| cx.has_text(words))
                .map(str::to_owned),
        };
        live_with(&cx, room.clone(), vec![2, ME]);
        cx.run_until_parked();
        assert_eq!(press(&cx).as_deref(), Some("Return to huddle"));
        let line = "You're in this huddle \u{b7} 2 in it";
        assert!(cx.has_text(line), "{:?}", cx.texts());
        live_in(&cx, room);
        cx.run_until_parked();
        assert_eq!(press(&cx).as_deref(), Some("Join huddle \u{b7} 2"));
        assert!(!cx.has_text(line), "{:?}", cx.texts());
    }
}

#[test]
fn a_reader_without_an_account_is_offered_no_huddle_to_start_or_join() {
    let (mut cx, view) = opened();
    let room = view.read(|chat| chat.room_id());
    live_in(&cx, room);
    cx.run_until_parked();
    assert!(cx.find("chat-room-huddle").is_some());
    cx.host().stream::<HostSession>().send(Session {
        account: None,
        ..session()
    });
    cx.run_until_parked();
    assert!(cx.find("chat-room-huddle").is_none(), "{:?}", cx.texts());
}

#[test]
fn huddles_show_and_are_asked_for_only_while_a_program_keeps_calls() {
    let (mut cx, view) = opened();
    let room = view.read(|chat| chat.room.as_ref().map(|room| room.id.clone()).unwrap());
    live_in(&cx, room);
    cx.run_until_parked();
    assert!(cx.has_text("Join huddle \u{b7} 2"), "{:?}", cx.texts());
    cx.host().fills(calls_trait::NAME, None);
    cx.run_until_parked();
    let asked_before = huddle_asks(&cx);
    cx.update(&view, |_, _, cx| cx.notify());
    cx.run_until_parked();
    assert!(cx.find("chat-room-huddle").is_none(), "{:?}", cx.texts());
    assert!(cx.find("chat-room-huddle-live").is_none());
    assert_eq!(huddle_asks(&cx), asked_before);
    cx.host().fills(calls_trait::NAME, Some(huddle::PROGRAM));
    cx.run_until_parked();
    assert!(cx.has_text("Join huddle \u{b7} 2"), "{:?}", cx.texts());
}

fn huddle_asks(cx: &TestAppContext) -> usize {
    cx.host().requests::<Calls>().len()
}

#[test]
fn another_program_that_takes_calls_over_is_followed_and_opened() {
    const OTHER: &str = "acme/huddle";
    let (mut cx, view) = opened();
    let (room, chain) = cx.update(&view, |chat, _, _| {
        let room = chat.room.as_ref().map(|room| room.id.clone()).unwrap();
        (room, chat.session.chain_id.clone())
    });
    cx.host().fills(calls_trait::NAME, Some(OTHER));
    cx.run_until_parked();
    assert!(cx.has_text("Huddle"), "{:?}", cx.texts());
    live_in(&cx, room.clone());
    cx.run_until_parked();
    assert!(cx.has_text("Join huddle \u{b7} 2"), "{:?}", cx.texts());
    cx.host().handle::<view::methods::LinkVisit>(|_| Ok(()));
    cx.simulate_click("chat-room-huddle");
    cx.run_until_parked();
    assert_eq!(
        cx.host()
            .visited(view::methods::LinkPlace::Window)
            .last()
            .cloned(),
        ducklink::mint(&chain, OTHER, &["place", &room])
    );
}

#[test]
fn a_huddle_of_the_thread_is_named_apart_from_the_rooms() {
    let (mut cx, _view) = opened();
    cx.simulate_resize(1200., 800.);
    super::frame::thread_beside(&mut cx, 210);
    let named = |key: &str| {
        let label = cx.interactivity(key).aria.label.as_deref();
        label.map(str::to_owned)
    };
    assert!(cx.has_text("Huddle"), "{:?}", cx.texts());
    assert_eq!(
        named("chat-thread-huddle").as_deref(),
        Some("Huddle in this thread")
    );
    assert_ne!(named("chat-room-huddle"), named("chat-thread-huddle"));
}

#[test]
fn a_huddle_in_a_new_direct_room_opens_the_room_first() {
    let (mut cx, view) = opened();
    home(&mut cx, &view);
    cx.simulate_click("chat-sidebar-new-dm");
    cx.simulate_click("chat-dm-pick-10");
    cx.run_until_parked();
    cx.host().handle::<view::methods::LinkVisit>(|_| Ok(()));
    let windows = |cx: &TestAppContext| cx.host().visited(view::methods::LinkPlace::Window).len();
    let before = windows(&cx);

    cx.host().handle::<Submit<::chat::Chat>>(|_| {
        Ok(Submitted::Refused {
            frame: [0; 32],
            until: 0,
            refusal: view::host::Error::new("unauthorized", "ada takes no messages from you"),
        })
    });
    cx.simulate_click("chat-room-huddle");
    cx.run_until_parked();
    assert_eq!(
        windows(&cx),
        before,
        "no window over a room that is not there"
    );
    view.read(|chat| assert!(chat.notice.contains("ada takes no messages from you")));
    assert!(cx.lies_over_content("chat-room-notice"));

    cx.host()
        .handle::<Submit<::chat::Chat>>(|_| Ok(view::testing::applied(Vec::new())));
    cx.simulate_click("chat-room-huddle");
    cx.run_until_parked();
    assert!(matches!(
        cx.host().requests::<Submit<::chat::Chat>>().last(),
        Some(Op::CreateDmChannel {
            counterpart: 10,
            ..
        })
    ));
    assert_eq!(windows(&cx), before + 1);
    view.read(|chat| assert!(chat.notice.is_empty()));
}
