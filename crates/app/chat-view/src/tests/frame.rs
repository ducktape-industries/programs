//! The room conversations-view draws in chat's frame: what chat hands it and how chat answers
//! each ask from the room facts it owns.
use super::*;
use conversations::frame::{
    self as talk, Given, NOTES, NamedRooms, Notes, NotesAsk, POST, PostAsk, Posted, ROOMS,
    RoomsAsk, SEALED_OPEN, SEND_ASK, SHOWN, SealedOpen, SealedOpened, SendAsk, Shown, THREAD_OPEN,
    ThreadOpen, ThreadOpened,
};
use view::methods::{FrameAnswer, FrameAnswering};

const ROOM: &str = "chat-room-frame";

fn at(channel: &str, root: Option<u64>) -> conversations::Address {
    crate::place::in_thread(channel, root)
}

pub(super) fn given(cx: &TestAppContext) -> Given {
    let wire::Node::Embed {
        given, body: true, ..
    } = cx.node(ROOM)
    else {
        panic!("the room is no embed");
    };
    talk::decode::<Given>(given).expect("given decodes")
}

fn answered(cx: &TestAppContext, ask: u64) -> Option<Vec<u8>> {
    let answers = cx.host().requests::<FrameAnswer>();
    let found = answers.into_iter().find(|answer| answer.ask == ask);
    found.map(|FrameAnswering { body, .. }| body)
}

fn asked(cx: &mut TestAppContext, ask: u64, kind: &str, body: Vec<u8>) -> Option<Vec<u8>> {
    cx.simulate_frame_ask(ROOM, Some(ask), kind, body);
    cx.run_until_parked();
    answered(cx, ask)
}

pub(super) fn thread_beside(cx: &mut TestAppContext, root: u64) {
    let open = talk::encode(&ThreadOpen {
        at: at("general", None),
        root,
    });
    cx.simulate_frame_ask(ROOM, Some(1000 + root), THREAD_OPEN, open);
    cx.run_until_parked();
}

pub(super) fn shown(cx: &mut TestAppContext, channel: &str, read_to: u64) {
    let shown = talk::encode(&Shown {
        at: at(channel, None),
        read_to: Some(read_to),
        threads: Vec::new(),
    });
    cx.simulate_frame_ask(ROOM, None, SHOWN, shown);
    cx.run_until_parked();
}

#[test]
fn the_room_is_conversations_view_at_the_room_and_hands_it_the_room_facts() {
    let (cx, view) = opened();
    let wire::Node::Embed { link, .. } = cx.node(ROOM) else {
        panic!("the room is no embed");
    };
    let path = conversations::link::path(&at("general", None), None);
    let path: Vec<&str> = path.iter().map(String::as_str).collect();
    let minted = ducklink::mint("testnet#0a1b2c3d", conversations::PROGRAM, &path);
    assert_eq!(Some(link.clone()), minted);
    let given = given(&cx);
    let fold = view.read(|chat| chat.folds.on);
    assert_eq!(given.fold, fold);
    assert_eq!(given.tag, None);
    assert!(
        !given.posts,
        "an open room posts through conversations-view itself"
    );
    assert!(!given.inline);
}

#[test]
fn the_rooms_hash_names_are_chats_channels_with_their_links_and_no_direct_room() {
    let (mut cx, _view) = opened();
    assert!(
        given(&cx).rooms > 0,
        "the room list landed, so chat names rooms"
    );
    let ask = talk::encode(&RoomsAsk {
        at: at("general", None),
    });
    let body = asked(&mut cx, 77, ROOMS, ask).expect("chat answers the rooms");
    let named = talk::decode::<NamedRooms>(&body).expect("the rooms decode");
    let general = crate::links::channel_link("testnet#0a1b2c3d", "general", None);
    let found = named
        .rooms
        .iter()
        .find(|room| Some(&room.link) == general.as_ref());
    assert!(found.is_some_and(|room| room.offered), "{named:?}");
    let direct = named.rooms.iter().any(|room| room.link.contains("dm-"));
    assert!(!direct, "{named:?}");
}

#[test]
fn a_link_to_a_message_lands_the_room_on_it() {
    let (mut cx, view) = opened();
    cx.update(&view, |chat, _, cx| chat.open_at("general".into(), 2, cx));
    cx.run_until_parked();
    let wire::Node::Embed { link, .. } = cx.node(ROOM) else {
        panic!("the room is no embed");
    };
    let minted = view.read(|chat| chat.frame_link("general", None, Some(2)));
    assert_eq!(Some(link.clone()), minted);
}

#[test]
fn a_dm_hands_its_posts_to_chat() {
    let (mut cx, view) = opened();
    home(&mut cx, &view);
    cx.simulate_click("chat-sidebar-dm-8");
    cx.run_until_parked();
    assert!(given(&cx).posts, "a DM's posts are chat's to route");
}

#[test]
fn a_thread_opens_beside_the_room_until_the_reader_sets_them_below() {
    let (mut cx, view) = opened();
    let open = talk::encode(&ThreadOpen {
        at: at("general", None),
        root: 2,
    });
    let opened = asked(&mut cx, 1, THREAD_OPEN, open.clone()).expect("answered");
    assert_eq!(
        talk::decode::<ThreadOpened>(&opened),
        Some(ThreadOpened::Opened)
    );
    assert_eq!(view.read(|chat| chat.thread_beside()), Some(2));
    let wire::Node::Embed { link, .. } = cx.node("chat-thread-frame") else {
        panic!("the thread beside is no embed");
    };
    let minted = view.read(|chat| chat.frame_link("general", Some(2), None));
    assert_eq!(Some(link.clone()), minted);
    cx.update(&view, |chat, _, cx| {
        chat.threads_open.open = crate::threads_open::ThreadsOpen::BelowTheirMessage;
        chat.close_thread_beside(cx);
    });
    cx.run_until_parked();
    let below = asked(&mut cx, 2, THREAD_OPEN, open).expect("answered");
    assert_eq!(
        talk::decode::<ThreadOpened>(&below),
        Some(ThreadOpened::Below)
    );
    assert_eq!(view.read(|chat| chat.thread_beside()), None);
}

#[test]
fn another_devices_preference_changes_the_next_open_not_the_pane_being_read() {
    use view::methods::{StoreChanges, StorePersonal, StoreScan};
    let (mut cx, view) = opened_with(|cx| {
        cx.host().handle::<StorePersonal>(|_| Ok(()));
        cx.host().handle::<StoreScan>(|_| Ok((Vec::new(), None)));
    });
    thread_beside(&mut cx, 2);
    assert_eq!(view.read(|chat| chat.thread_beside()), Some(2));
    cx.host().keep("threads-below", &true);
    cx.host()
        .stream::<StoreChanges>()
        .send("threads-below".into());
    cx.run_until_parked();
    assert_eq!(view.read(|chat| chat.thread_beside()), Some(2));
    assert!(cx.find("chat-thread-frame").is_some());
    let open = talk::encode(&ThreadOpen {
        at: at("general", None),
        root: 3,
    });
    let answer = asked(&mut cx, 1, THREAD_OPEN, open).expect("answered");
    assert_eq!(
        talk::decode::<ThreadOpened>(&answer),
        Some(ThreadOpened::Below)
    );
    assert_eq!(view.read(|chat| chat.thread_beside()), Some(2));
}

#[test]
fn a_send_mentioning_no_one_missing_goes_at_once() {
    let (mut cx, _view) = opened();
    let send = talk::encode(&SendAsk {
        at: at("general", None),
        mentions: vec![7],
    });
    assert_eq!(asked(&mut cx, 3, SEND_ASK, send), Some(Vec::new()));
}

#[test]
fn a_send_mentioning_someone_unseated_waits_for_the_invite_answer() {
    let (mut cx, view) = opened();
    let send = talk::encode(&SendAsk {
        at: at("general", None),
        mentions: vec![9],
    });
    assert_eq!(asked(&mut cx, 4, SEND_ASK, send), None, "the send waits");
    assert!(cx.find("chat-invite-ask").is_some());
    cx.simulate_click("chat-invite-and-send");
    cx.run_until_parked();
    assert_eq!(answered(&cx, 4), Some(Vec::new()));
    assert!(cx.find("chat-invite-ask").is_none());
    let seated = cx.host().requests::<Submit<::chat::Chat>>();
    let invited = seated.iter().any(|op| {
        matches!(op, Op::SetMembership { channel_id, principal: Principal::Account(9), member: true }
            if channel_id == "general")
    });
    assert!(invited, "{seated:?}");
    view.read(|chat| assert!(chat.invite_ask.is_none()));
}

#[test]
fn notes_of_a_room_with_no_linked_peer_answer_none() {
    let (mut cx, _view) = opened();
    let notes = talk::encode(&NotesAsk {
        at: at("general", None),
        messages: vec!["m1".into()],
    });
    let answer = asked(&mut cx, 5, NOTES, notes).expect("answered");
    assert_eq!(talk::decode::<Notes>(&answer), Some(Notes::default()));
}

#[test]
fn sealed_rows_of_a_room_with_no_seal_answer_each_unopened_once_its_seal_is_read() {
    let (mut cx, _view) = opened();
    let open = talk::encode(&SealedOpen {
        at: at("general", None),
        seqs: vec![1],
    });
    let answer = asked(&mut cx, 6, SEALED_OPEN, open).expect("answered");
    let unopened = SealedOpened {
        rows: vec![(1, None)],
    };
    assert_eq!(talk::decode::<SealedOpened>(&answer), Some(unopened));
    assert_eq!(given(&cx).seal, 0, "no seal was read, so none moved");
}

#[test]
fn a_post_handed_to_chat_lands_through_conversations() {
    let (mut cx, _view) = opened();
    let blocks = vec![conversations::Block::paragraph("hello")];
    let post = talk::encode(&PostAsk {
        at: at("general", None),
        message_id: "m2".into(),
        blocks: blocks.clone(),
        in_timeline: true,
    });
    let answer = asked(&mut cx, 7, POST, post).expect("answered");
    assert_eq!(talk::decode::<Posted>(&answer), Some(Posted::Taken));
    let sent = cx
        .host()
        .requests::<Submit<::conversations::Conversations>>();
    let posted = sent.iter().any(|op| {
        matches!(op, conversations::Op::Post { message_id, blocks: sent, .. }
            if message_id == "m2" && *sent == blocks)
    });
    assert!(posted, "{sent:?}");
}

#[test]
fn a_refused_post_answers_why() {
    let (mut cx, _view) = opened();
    cx.host()
        .refuse::<Submit<::conversations::Conversations>>("refused", "No seat");
    let post = talk::encode(&PostAsk {
        at: at("general", None),
        message_id: "m3".into(),
        blocks: vec![conversations::Block::paragraph("hello")],
        in_timeline: true,
    });
    let answer = asked(&mut cx, 8, POST, post).expect("answered");
    let refused = matches!(talk::decode::<Posted>(&answer), Some(Posted::Refused(_)));
    assert!(refused);
}

#[test]
fn what_the_room_shows_advances_its_read_cursor() {
    let (mut cx, view) = opened();
    shown(&mut cx, "general", 3);
    view.read(|chat| assert_eq!(chat.reads.cursors.get("general"), Some(&3)));
}
