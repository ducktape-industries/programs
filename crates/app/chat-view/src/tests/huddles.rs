//! A room's huddle: the header says one is live and opens huddle's view at the room, and the list
//! marks the room holding it.
use super::*;

fn live_in(cx: &TestAppContext, room: String) {
    cx.host()
        .handle::<view::methods::Query<huddle::Huddle>>(move |asked| match asked {
            huddle::Query::InPlace { place } if place.channel == room && place.thread.is_none() => {
                Ok(huddle::Reply::Placed(Some(huddle::Placed {
                    call: "call-1".into(),
                    caller: 2,
                    joined: 2,
                    started: 0,
                })))
            }
            huddle::Query::InPlace { .. } => Ok(huddle::Reply::Placed(None)),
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
    cx.update(&view, |chat, _, cx| {
        chat.huddles = Default::default();
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
    assert!(
        cx.has_text("A huddle is live \u{b7} 2 in it"),
        "{:?}",
        cx.texts()
    );
    assert!(cx.has_text("Join huddle \u{b7} 2"));
    cx.host().handle::<view::methods::LinkWindow>(|_| Ok(()));
    cx.simulate_click("chat-room-huddle");
    cx.run_until_parked();
    assert_eq!(
        cx.host()
            .requests::<view::methods::LinkWindow>()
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
fn a_network_without_huddle_shows_no_huddle_control_and_never_asks_huddle() {
    let (mut cx, view) = opened();
    cx.host()
        .handle::<Ask<programs::Programs>>(|asked| match asked {
            programs::Query::Program(name) => Ok(programs::Reply::Program {
                height: 1,
                entry: (name != huddle::PROGRAM).then(|| programs::Entry {
                    code: abi::BlobId::Sha256([41; 32]),
                    program: name,
                    params: vec![],
                }),
            }),
            _ => panic!("unexpected programs question"),
        });
    let asked_before = huddle_asks(&cx);
    cx.update(&view, |chat, _, cx| {
        chat.huddles = Default::default();
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.find("chat-room-huddle").is_none(), "{:?}", cx.texts());
    assert!(cx.find("chat-room-huddle-live").is_none());
    assert_eq!(huddle_asks(&cx), asked_before);
}

fn huddle_asks(cx: &TestAppContext) -> usize {
    cx.host()
        .requests::<view::methods::Query<huddle::Huddle>>()
        .len()
}

#[test]
fn a_refused_question_about_huddle_shows_no_huddle_control() {
    let (mut cx, view) = opened();
    cx.host()
        .refuse::<Ask<programs::Programs>>("unavailable", "programs did not answer");
    cx.update(&view, |chat, _, cx| {
        chat.huddles = Default::default();
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.find("chat-room-huddle").is_none(), "{:?}", cx.texts());
}

#[test]
fn a_renamed_huddle_is_followed_and_opened_under_the_id_programs_answers() {
    const RENAMED: &str = "ducktape-industries/huddle";
    let (mut cx, view) = opened();
    let (room, chain) = cx.update(&view, |chat, _, _| {
        let room = chat.room.as_ref().map(|room| room.id.clone()).unwrap();
        (room, chat.session.chain_id.clone())
    });
    live_in(&cx, room.clone());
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
    cx.update(&view, |chat, _, cx| {
        chat.huddles = Default::default();
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
    let followed = cx.host().requests::<view::methods::NamedChanges>();
    assert_eq!(followed.last().map(String::as_str), Some(RENAMED));
    assert!(cx.has_text("Join huddle \u{b7} 2"), "{:?}", cx.texts());
    cx.host().handle::<view::methods::LinkWindow>(|_| Ok(()));
    cx.simulate_click("chat-room-huddle");
    cx.run_until_parked();
    assert_eq!(
        cx.host()
            .requests::<view::methods::LinkWindow>()
            .last()
            .cloned(),
        ducklink::mint(&chain, RENAMED, &["place", &room])
    );
}
