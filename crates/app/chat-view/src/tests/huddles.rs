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
