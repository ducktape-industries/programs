//! Joining from the view: Join where the reader reads an open room they have not joined, Leave
//! in details, Browse channels with each room's count, and the ask before a send that mentions
//! someone the room has not seated.
use super::*;
use view::methods::{KeyState, WatchKey};

fn submitted(cx: &TestAppContext) -> Vec<Op> {
    cx.host().requests::<Submit<::chat::Chat>>()
}

#[test]
fn a_room_the_reader_has_not_joined_offers_join_and_join_takes_a_seat() {
    let (mut cx, _view) = opened();
    let join = "chat-room-reading-join";
    assert!(cx.find(join).is_none(), "seated: nothing to join");
    seats(&cx, &[]);
    cx.host().stand::<::chat::Chat>().moved();
    cx.run_until_parked();
    assert!(cx.find("chat-room-reading").is_some(), "{:?}", cx.texts());
    let offered = cx.texts().iter().filter(|text| *text == "Join").count();
    assert_eq!(offered, 1, "{:?}", cx.texts());
    cx.simulate_click(join);
    cx.run_until_parked();
    let join = Op::Join {
        channel_id: "general".into(),
        joined: true,
    };
    assert!(submitted(&cx).contains(&join), "{:?}", submitted(&cx));
}

/// The strip leaves as the reader's first post joins the room, which a conversation that rests at its
/// foot shows as a jump unless the strip stood over it.
#[test]
fn join_stands_over_the_conversation() {
    for touch in [false, true] {
        let (mut cx, _view) = opened();
        cx.simulate_touch(touch);
        seats(&cx, &[]);
        cx.host().stand::<::chat::Chat>().moved();
        cx.run_until_parked();
        let ids = drawn_in_order(cx.root());
        let place = |id: &str| ids.iter().position(|drawn| drawn == id);
        let (join, conversation) = (place("chat-room-reading"), place("chat-room-frame"));
        assert!(join.is_some() && conversation.is_some(), "{ids:?}");
        assert!(join < conversation, "touch {touch}: {ids:?}");
    }
}

#[test]
fn the_largest_letters_leave_join_first_and_the_explanation_a_line_of_its_own() {
    let (mut cx, _view) = super::phone::in_general();
    cx.simulate_resize(125., 271.);
    seats(&cx, &[]);
    cx.host().stand::<::chat::Chat>().moved();
    cx.run_until_parked();
    let join = "chat-room-reading-join";
    let page = cx.node("chat-room-page");
    let laid = view::testing::laid::laid_within(page, cx.styles(), (125., 271.));
    let band = laid.place("chat-room-over").unwrap();
    let button = laid.place(join).unwrap();
    let explanation = laid
        .said()
        .into_iter()
        .find(|text| text.says.starts_with("You’re reading #"))
        .unwrap();
    let scroll = cx.style("chat-room-over").overflow.y;
    assert_eq!(format!("{scroll:?}"), "Some(Scroll)");
    assert!(button.top >= band.top && button.bottom <= band.bottom);
    let frame = laid.place("chat-room-frame").unwrap();
    assert_eq!(frame.top, band.bottom);
    let body = frame.bottom - band.top;
    assert!(
        frame.height() >= (body * 0.65).floor(),
        "{frame:?} {band:?}"
    );
    assert!(explanation.drawn.top >= button.bottom);
    assert!(explanation.drawn.width() >= button.width());
    assert!(explanation.drawn.right <= 125.);
    cx.simulate_click(join);
    cx.run_until_parked();
    assert!(submitted(&cx).contains(&Op::Join {
        channel_id: "general".into(),
        joined: true,
    }));
}

fn drawn_in_order(node: &view::wire::Node) -> Vec<String> {
    let own = match node.identity() {
        Some(view::wire::ElementIdWire::Name(id)) => Some(id.to_string()),
        _ => None,
    };
    let within = node.children().iter().flat_map(drawn_in_order);
    own.into_iter().chain(within).collect()
}

fn seats(cx: &TestAppContext, seated: &'static [&'static str]) {
    rooms_seated(cx, &["general"], seated);
}

fn rooms_seated(
    cx: &TestAppContext,
    rooms: &'static [&'static str],
    seated: &'static [&'static str],
) {
    answer_both(&cx.host(), move |query| {
        Ok(match query {
            Asked::Chat(Query::Rooms { .. }) => {
                let rooms = rooms.iter().map(|id| ChannelInfo {
                    seated: seated.contains(id),
                    ..channel(id, id, 3)
                });
                Answer::Rooms(page(rooms.collect()))
            }
            query => chat_reply(query),
        })
    });
}

fn unjoined() -> (TestAppContext, Entity<Chat>) {
    let (mut cx, view) = opened();
    seats(&cx, &[]);
    cx.host().stand::<::chat::Chat>().moved();
    cx.run_until_parked();
    assert!(cx.find("chat-room-reading").is_some(), "{:?}", cx.texts());
    (cx, view)
}

#[test]
fn a_seat_the_reader_takes_elsewhere_takes_join_away() {
    let (mut cx, _view) = unjoined();
    seats(&cx, &["general"]);
    cx.host().stand::<::chat::Chat>().moved();
    cx.run_until_parked();
    assert!(cx.find("chat-room-reading").is_none(), "{:?}", cx.texts());
}

#[test]
fn a_joined_room_shows_no_join_while_the_room_list_is_answered_again() {
    let (mut cx, _view) = opened();
    cx.host().never::<Ask<::chat::Chat>>();
    cx.host().stand::<::chat::Chat>().moved();
    cx.run_until_parked();
    assert!(cx.has_text("#General"), "{:?}", cx.texts());
    assert!(cx.find("chat-room-reading").is_none(), "{:?}", cx.texts());
}

#[test]
fn a_room_opened_before_it_is_listed_shows_no_join_until_it_is_answered() {
    let (mut cx, view) = opened();
    cx.host().never::<Ask<::chat::Chat>>();
    cx.update(&view, |chat, _, cx| chat.open("launch".into(), cx));
    cx.run_until_parked();
    assert!(cx.find("chat-room-reading").is_none(), "{:?}", cx.texts());
    rooms_seated(&cx, &["general", "launch"], &["general"]);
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
fn browse_lists_open_rooms_with_their_counts_and_leaves_one_by_its_own_button() {
    let (mut cx, view) = opened();
    answer_both(&cx.host(), |query| {
        Ok(match query {
            Asked::Chat(Query::MemberCounts { channel_ids }) => {
                Answer::Chat(Reply::MemberCounts(channel_ids.iter().map(|_| 4).collect()))
            }
            query => chat_reply(query),
        })
    });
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
    assert!(cx.find("chat-browse-nobody").is_none());
    assert!(cx.has_text("Joined"), "{:?}", cx.texts());
    assert!(cx.find("chat-browse-general-join").is_none());
    cx.simulate_click("chat-browse-general-leave");
    cx.run_until_parked();
    let leave = Op::Join {
        channel_id: "general".into(),
        joined: false,
    };
    assert!(
        submitted(&cx).contains(&leave),
        "Leave leaves: {:?}",
        submitted(&cx)
    );
}

#[test]
fn a_browsed_room_holds_the_line_of_its_count_before_it_is_read() {
    let (mut cx, view) = opened();
    cx.host().never::<Ask<::chat::Chat>>();
    cx.update(&view, |chat, _, cx| {
        cx.notify();
        chat.begin_browse(cx)
    });
    cx.run_until_parked();
    assert!(cx.find("chat-browse-general").is_some(), "{:?}", cx.texts());
    assert!(cx.has_text("\u{a0}"), "{:?}", cx.texts());
    answer_both(&cx.host(), |query| {
        Ok(match query {
            Asked::Chat(Query::MemberCounts { channel_ids }) => {
                Answer::Chat(Reply::MemberCounts(channel_ids.iter().map(|_| 4).collect()))
            }
            query => chat_reply(query),
        })
    });
    cx.host().answer_held::<Ask<::chat::Chat>>();
    cx.run_until_parked();
    assert!(cx.has_text("4 members"), "{:?}", cx.texts());
    assert!(!cx.has_text("\u{a0}"), "{:?}", cx.texts());
}

#[test]
fn browse_says_what_is_first_where_nobody_can_join() {
    let (mut cx, view) = opened();
    cx.host()
        .stream::<WatchKey>()
        .send(KeyState::Open("0102".into()));
    cx.host().stream::<HostSession>().send(Session {
        account: None,
        ..session()
    });
    cx.run_until_parked();
    cx.update(&view, |chat, _, cx| {
        cx.notify();
        chat.begin_browse(cx)
    });
    cx.run_until_parked();
    let first = |state: &str| format!("{state} to join a channel");
    assert!(cx.has_text(&first("Create an account")), "{:?}", cx.texts());
    let join = cx.interactivity("chat-browse-general-join");
    assert_eq!(join.aria.disabled, Some(true));
    cx.host().stream::<WatchKey>().send(KeyState::Locked);
    cx.run_until_parked();
    let unlock = first("Unlock this device's key");
    assert!(cx.has_text(&unlock), "{:?}", cx.texts());
}

#[test]
fn where_no_key_opens_the_rooms_are_looked_through_and_none_is_made_or_joined() {
    let (mut cx, view) = opened();
    cx.host().stream::<WatchKey>().send(KeyState::Absent);
    cx.host().stream::<HostSession>().send(Session {
        account: None,
        ..session()
    });
    home(&mut cx, &view);
    assert!(cx.find("chat-sidebar-browse").is_some());
    for makes in ["chat-sidebar-new-channel", "chat-sidebar-new-dm"] {
        assert!(cx.find(makes).is_none(), "{makes}");
    }
    cx.update(&view, |chat, _, cx| {
        cx.notify();
        chat.begin_browse(cx)
    });
    cx.run_until_parked();
    assert!(cx.find("chat-browse-general-open").is_some());
    for asks in ["chat-browse-general-join", "chat-browse-nobody"] {
        assert!(cx.find(asks).is_none(), "{asks}");
    }
}

#[test]
fn a_seat_asked_for_shows_on_its_button_until_the_room_says_it_or_it_is_refused() {
    let (mut cx, view) = opened();
    cx.update(&view, |chat, _, cx| {
        cx.notify();
        chat.begin_browse(cx)
    });
    cx.run_until_parked();
    let leave = "chat-browse-general-leave";
    let is_on_its_way = |cx: &TestAppContext, id: &str| cx.interactivity(id).aria.busy;
    assert!(!is_on_its_way(&cx, leave));

    cx.host().never::<Submit<::chat::Chat>>();
    cx.simulate_click(leave);
    cx.run_until_parked();
    assert!(is_on_its_way(&cx, leave));
    cx.host()
        .handle::<Submit<::chat::Chat>>(|_| Err(view::host::Error::new("refused", "No seat")));
    cx.host().answer_held::<Submit<::chat::Chat>>();
    cx.run_until_parked();
    assert!(!is_on_its_way(&cx, leave), "it was refused");

    cx.host()
        .handle::<Submit<::chat::Chat>>(|_| Ok(view::testing::applied(Vec::new())));
    cx.simulate_click(leave);
    cx.run_until_parked();
    assert!(is_on_its_way(&cx, leave), "the room says the seat still");
    seats(&cx, &[]);
    cx.host().stand::<::chat::Chat>().moved();
    cx.run_until_parked();
    assert!(cx.find(leave).is_none(), "{:?}", cx.texts());
    assert!(!is_on_its_way(&cx, "chat-browse-general-join"));
}
