//! A linked network's pond room is listed like any room its reader sits in.
use super::*;

#[test]
fn a_pond_room_is_listed_like_any_room_its_reader_sits_in() {
    let rooms = vec![
        channel("general", "General", 3),
        channel("pond@1", "pond/testpond-c2540a0d", 1),
    ];
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    answer_both(
        &cx.host(),
        rooms_alone(move |query| {
            Ok(match query {
                Asked::Chat(Query::Channels { .. }) => Answer::Rooms(page(rooms.clone())),
                query => chat_reply(query),
            })
        }),
    );
    let view = cx.open::<Chat>();
    seat(&mut cx);
    cx.run_until_parked();
    let listed = view.read(|chat| chat.room_list().ids());
    assert!(listed.contains(&"pond@1".to_owned()), "{listed:?}");
    assert!(listed.contains(&"general".to_owned()), "{listed:?}");
}
