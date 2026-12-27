//! A room's huddle: the header says one is live and opens huddle's view at the room, and the list
//! marks the room holding it.
use super::*;

const ME: u64 = 7;

fn live_in(cx: &TestAppContext, room: String) {
    live_with(cx, room, vec![2, 3]);
}

/// A huddle Ada started live in `room`, with `joined` in it.
fn live_with(cx: &TestAppContext, room: String, joined: Vec<u64>) {
    let call = huddle::Call {
        caller: 2,
        invited: Vec::new(),
        joined,
        declined: Vec::new(),
        started: 0,
        ended: None,
    };
    cx.host()
        .handle::<view::methods::Query<huddle::Huddle>>(move |asked| match asked {
            huddle::Query::InPlace { place } if place.channel == room && place.thread.is_none() => {
                Ok(huddle::Reply::Placed(Some(huddle::Placed {
                    call: "call-1".into(),
                    caller: 2,
                    joined: call.joined.len() as u64,
                    started: 0,
                })))
            }
            huddle::Query::InPlace { .. } => Ok(huddle::Reply::Placed(None)),
            huddle::Query::Call { id } if id == "call-1" => {
                Ok(huddle::Reply::Call(Some(call.clone())))
            }
            huddle::Query::InChannels { channels } => Ok(huddle::Reply::LiveChannels(
                channels
                    .into_iter()
                    .filter(|channel| *channel == room)
                    .collect(),
            )),
            _ => panic!("unexpected huddle question"),
        });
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
    (cx.host().stream::<view::methods::Changes<huddle::Huddle>>()).send(None);
    cx.run_until_parked();
    assert!(
        cx.has_text("A huddle is live \u{b7} 2 in it"),
        "{:?}",
        cx.texts()
    );
    assert!(cx.has_text("Join huddle \u{b7} 2"));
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
        let moved = |cx: &mut TestAppContext| {
            (cx.host().stream::<view::methods::Changes<huddle::Huddle>>()).send(None);
            cx.run_until_parked();
        };
        let press = |cx: &TestAppContext| match touch {
            true => (cx.interactivity("chat-room-huddle").aria.label.as_deref()).map(str::to_owned),
            false => ["Return to huddle", "Join huddle \u{b7} 2"]
                .into_iter()
                .find(|words| cx.has_text(words))
                .map(str::to_owned),
        };
        live_with(&cx, room.clone(), vec![2, ME]);
        moved(&mut cx);
        assert_eq!(press(&cx).as_deref(), Some("Return to huddle"));
        let line = "You're in this huddle \u{b7} 2 in it";
        assert!(cx.has_text(line), "{:?}", cx.texts());
        live_in(&cx, room);
        moved(&mut cx);
        assert_eq!(press(&cx).as_deref(), Some("Join huddle \u{b7} 2"));
        assert!(!cx.has_text(line), "{:?}", cx.texts());
    }
}

#[test]
fn a_reader_without_an_account_is_offered_no_huddle_to_start_or_join() {
    let (mut cx, view) = opened();
    let room = view.read(|chat| chat.room_id());
    live_in(&cx, room);
    (cx.host().stream::<view::methods::Changes<huddle::Huddle>>()).send(None);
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
fn huddles_show_and_are_asked_for_only_while_huddle_runs() {
    let (mut cx, view) = opened();
    let room = view.read(|chat| chat.room.as_ref().map(|room| room.id.clone()).unwrap());
    live_in(&cx, room);
    (cx.host().stream::<view::methods::Changes<huddle::Huddle>>()).send(None);
    cx.run_until_parked();
    assert!(cx.has_text("Join huddle \u{b7} 2"), "{:?}", cx.texts());
    cx.host().runs(&[]);
    cx.run_until_parked();
    let asked_before = huddle_asks(&cx);
    cx.update(&view, |_, _, cx| cx.notify());
    cx.run_until_parked();
    assert!(cx.find("chat-room-huddle").is_none(), "{:?}", cx.texts());
    assert!(cx.find("chat-room-huddle-live").is_none());
    assert_eq!(huddle_asks(&cx), asked_before);
    cx.host().runs(&[huddle::PROGRAM]);
    cx.run_until_parked();
    assert!(cx.has_text("Join huddle \u{b7} 2"), "{:?}", cx.texts());
}

fn huddle_asks(cx: &TestAppContext) -> usize {
    cx.host()
        .requests::<view::methods::Query<huddle::Huddle>>()
        .len()
}

#[test]
fn a_renamed_huddle_is_followed_and_opened_under_the_id_programs_answers() {
    const RENAMED: &str = "acme/huddle";
    let (mut cx, view) = opened();
    let (room, chain) = cx.update(&view, |chat, _, _| {
        let room = chat.room.as_ref().map(|room| room.id.clone()).unwrap();
        (room, chat.session.chain_id.clone())
    });
    cx.host()
        .handle::<Ask<programs::Programs>>(|asked| match asked {
            programs::Query::Program(name) if name == huddle::PROGRAM => {
                Ok(programs::Reply::Program {
                    height: 1,
                    entry: Some(programs::Entry {
                        code: abi::BlobId::Sha256([41; 32]),
                        program: RENAMED.to_owned(),
                        params: vec![],
                    }),
                })
            }
            _ => Err(view::host::Error::new("unsupported", "No preview query")),
        });
    (cx.host()
        .stream::<view::methods::Changes<programs::Programs>>())
    .send(None);
    cx.run_until_parked();
    assert!(cx.has_text("Huddle"), "{:?}", cx.texts());
    live_in(&cx, room.clone());
    cx.host().stand::<huddle::Huddle>().moved();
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
        ducklink::mint(&chain, RENAMED, &["place", &room])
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
