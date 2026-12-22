//! Joining from the view: Join where the reader reads an open room they have not joined, Leave
//! in details, Browse channels with each room's count, and the ask before a send that mentions
//! someone the room has not seated.
use super::*;

fn submitted(cx: &TestAppContext) -> Vec<Op> {
    cx.host().requests::<Submit<::chat::Chat>>()
}

#[test]
fn a_room_the_reader_has_not_joined_offers_join_and_join_takes_a_seat() {
    let (mut cx, view) = opened();
    assert!(
        cx.find("chat-room-join").is_none(),
        "seated: nothing to join"
    );
    answer_both(
        &cx.host(),
        rooms_alone(|query| {
            Ok(match query {
                Asked::Chat(Query::Seated { .. }) => Answer::Chat(Reply::Seated(Vec::new())),
                query => chat_reply(query),
            })
        }),
    );
    cx.update(&view, |chat, _, cx| chat.load_seated(true, cx));
    cx.run_until_parked();
    assert!(cx.find("chat-room-reading").is_some(), "{:?}", cx.texts());
    cx.simulate_click("chat-room-join");
    cx.run_until_parked();
    let join = Op::Join {
        channel_id: "general".into(),
        joined: true,
    };
    assert!(submitted(&cx).contains(&join), "{:?}", submitted(&cx));
}

fn seats(cx: &TestAppContext, seated: &'static [&'static str]) {
    answer_both(
        &cx.host(),
        rooms_alone(move |query| {
            Ok(match query {
                Asked::Chat(Query::Seated { channel_ids, .. }) => Answer::Chat(Reply::Seated(
                    (channel_ids.into_iter())
                        .filter(|id| seated.contains(&id.as_str()))
                        .collect(),
                )),
                query => chat_reply(query),
            })
        }),
    );
}

fn unjoined() -> (TestAppContext, Entity<Chat>) {
    let (mut cx, view) = opened();
    seats(&cx, &[]);
    cx.update(&view, |chat, _, cx| chat.load_seated(true, cx));
    cx.run_until_parked();
    assert!(cx.find("chat-room-reading").is_some(), "{:?}", cx.texts());
    (cx, view)
}

#[test]
fn the_seat_a_block_writes_for_the_reader_takes_join_away() {
    let (mut cx, _view) = unjoined();
    let changes = cx.host().stream::<Changes<::chat::Chat>>();
    seats(&cx, &["general"]);
    let seat = chat::tables::MEMBERS.key(&("general".to_owned(), ::chat::Principal::Account(7)));
    changes.send(block(9, vec![seat]));
    cx.run_until_parked();
    assert!(cx.find("chat-room-reading").is_none(), "{:?}", cx.texts());
}

#[test]
fn a_seat_taken_while_the_view_was_away_takes_join_away_when_it_comes_back() {
    let (mut cx, _view) = unjoined();
    let changes = cx.host().stream::<Changes<::chat::Chat>>();
    seats(&cx, &["general"]);
    changes.send(None);
    cx.run_until_parked();
    assert!(cx.find("chat-room-reading").is_none(), "{:?}", cx.texts());
}

#[test]
fn a_joined_room_shows_no_join_while_the_room_list_and_its_seats_are_read_again() {
    let (mut cx, view) = opened();
    assert!(cx.find("chat-room-reading").is_none(), "{:?}", cx.texts());
    cx.host().never::<Ask<::chat::Chat>>();
    cx.update(&view, |chat, _, cx| chat.load_channels(cx));
    cx.run_until_parked();
    answer_both(&cx.host(), |query| Ok(chat_reply(query)));
    cx.host().answer_held::<Ask<::chat::Chat>>();
    cx.host().never::<Ask<::chat::Chat>>();
    cx.run_until_parked();
    let listed = cx.update(&view, |chat, _, _| chat.channels.ready().is_some());
    assert!(listed, "the room list is read again: {:?}", cx.texts());
    assert!(
        cx.find("chat-room-reading").is_none(),
        "the list is back and its seats are out: {:?}",
        cx.texts()
    );
    answer_both(&cx.host(), |query| Ok(chat_reply(query)));
    cx.host().answer_held::<Ask<::chat::Chat>>();
    cx.run_until_parked();
    assert!(cx.find("chat-room-reading").is_none(), "{:?}", cx.texts());
}

#[test]
fn a_room_listed_since_the_seats_were_read_shows_no_join_until_its_seat_is_read() {
    let (mut cx, view) = opened();
    cx.host().never::<Ask<::chat::Chat>>();
    cx.update(&view, |chat, _, cx| {
        let mut rooms = chat.channels.ready().cloned().expect("the rooms are read");
        rooms.push(channel("launch", "Launch", 1));
        chat.channels_landed(crate::notifier::ListRead::Every(rooms), cx);
        chat.open("launch".into(), cx);
    });
    cx.run_until_parked();
    assert!(
        cx.find("chat-room-reading").is_none(),
        "launch's seat is out: {:?}",
        cx.texts()
    );
    seats(&cx, &[]);
    cx.host().answer_held::<Ask<::chat::Chat>>();
    cx.run_until_parked();
    assert!(cx.find("chat-room-reading").is_some(), "{:?}", cx.texts());
}

#[test]
fn details_offer_leave_where_the_reader_sits() {
    let (mut cx, view) = opened();
    cx.update(&view, |chat, _, cx| chat.toggle_details(cx));
    cx.run_until_parked();
    cx.simulate_click("chat-details-leave");
    cx.run_until_parked();
    let leave = Op::Join {
        channel_id: "general".into(),
        joined: false,
    };
    assert!(submitted(&cx).contains(&leave), "{:?}", submitted(&cx));
}

#[test]
fn browse_lists_open_rooms_with_their_counts_and_joined_leaves() {
    let (mut cx, view) = opened();
    answer_both(
        &cx.host(),
        rooms_alone(|query| {
            Ok(match query {
                Asked::Chat(Query::MemberCounts { channel_ids }) => {
                    Answer::Chat(Reply::MemberCounts(channel_ids.iter().map(|_| 4).collect()))
                }
                query => chat_reply(query),
            })
        }),
    );
    cx.update(&view, |chat, _, cx| {
        cx.notify();
        chat.begin_browse(cx)
    });
    cx.run_until_parked();
    assert!(cx.find("chat-browse-general").is_some(), "{:?}", cx.texts());
    assert!(
        cx.find("chat-browse-dm-7-8").is_none(),
        "a direct room is no channel"
    );
    assert!(cx.has_text("4 members"), "{:?}", cx.texts());
    cx.simulate_click("chat-browse-general-join");
    cx.run_until_parked();
    let leave = Op::Join {
        channel_id: "general".into(),
        joined: false,
    };
    assert!(
        submitted(&cx).contains(&leave),
        "Joined leaves: {:?}",
        submitted(&cx)
    );
}
