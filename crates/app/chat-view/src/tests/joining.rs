//! Joining from the view: Join where the reader reads an open room they have not joined, Leave
//! in details, Browse channels with each room's count, and the ask before a send that mentions
//! someone the room has not seated.
use super::*;

fn talk_sent(cx: &TestAppContext) -> Vec<conversations::Op> {
    cx.host()
        .requests::<Submit<::conversations::Conversations>>()
}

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

#[test]
fn a_mention_of_a_non_member_asks_and_invite_seats_them_then_sends() {
    let (mut cx, view) = opened();
    cx.host().handle::<HostId>(|kind| Ok(format!("{kind}-1")));
    let target = crate::composer::Target::Post {
        channel: "general".into(),
        thread: None,
    };
    let send = crate::composer::Send {
        body: "<@10> look".into(),
        quote: None,
        to_channel: false,
    };
    cx.update(&view, |chat, _, cx| chat.post_draft(target, send, cx));
    cx.run_until_parked();
    assert!(cx.find("chat-invite-ask").is_some(), "{:?}", cx.texts());
    let posted = |cx: &TestAppContext| {
        (talk_sent(cx).iter()).any(|op| matches!(op, conversations::Op::Post { .. }))
    };
    assert!(!posted(&cx), "held until answered");
    cx.simulate_click("chat-invite-and-send");
    cx.run_until_parked();
    let invite = Op::SetMembership {
        channel_id: "general".into(),
        principal: Principal::Account(10),
        member: true,
    };
    assert!(submitted(&cx).contains(&invite), "{:?}", submitted(&cx));
    assert!(posted(&cx), "sent after the invite");
    assert!(cx.find("chat-invite-ask").is_none());
}
