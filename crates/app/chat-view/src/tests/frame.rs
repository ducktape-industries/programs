//! The room conversations-view draws in chat's frame: what chat hands it and how chat answers
//! each ask from the room facts it owns.
use super::*;
use conversations::frame::{
    self as talk, Given, NamedRooms, POST, PostAsk, Posted, ROOMS, ROOMS_OFFERED, RoomsAsk,
    SEALED_OPEN, SHOWN, SealedOpen, SealedOpened, Shown, THREAD_FOLLOWED, THREAD_OPEN,
    ThreadFollowed, ThreadOpen, ThreadOpened,
};
use view::methods::{FrameAnswer, FrameAnswering};

const ROOM: &str = "chat-room-frame";
const THREAD: &str = "chat-thread-frame";
const PANE: &str = "chat-thread-pane";

fn at(channel: &str, root: Option<u64>) -> conversations::Address {
    crate::place::in_thread(channel, root)
}

pub(super) fn given(cx: &TestAppContext) -> Given {
    given_to(cx, ROOM)
}

fn given_to(cx: &TestAppContext, frame: &str) -> Given {
    let wire::Node::Embed {
        given, body: true, ..
    } = cx.node(frame)
    else {
        panic!("{frame} is no embed");
    };
    talk::decode::<Given>(given).expect("given decodes")
}

pub(super) fn answered(cx: &TestAppContext, ask: u64) -> Option<Vec<u8>> {
    let answers = cx.host().requests::<FrameAnswer>();
    let found = answers.into_iter().find(|answer| answer.ask == ask);
    found.map(|FrameAnswering { body, .. }| body)
}

pub(super) fn asked(
    cx: &mut TestAppContext,
    ask: u64,
    kind: &str,
    body: Vec<u8>,
) -> Option<Vec<u8>> {
    cx.simulate_frame_ask(ROOM, Some(ask), kind, body);
    cx.run_until_parked();
    answered(cx, ask)
}

pub(super) fn told(cx: &mut TestAppContext, kind: &str, body: Vec<u8>) {
    cx.simulate_frame_ask(ROOM, None, kind, body);
    cx.run_until_parked();
}

pub(super) fn thread_beside(cx: &mut TestAppContext, root: u64) {
    thread_asked(cx, root, None);
}

pub(super) fn thread_asked(cx: &mut TestAppContext, root: u64, seq: Option<u64>) {
    let pressed = opens(root);
    ask_thread(cx, ThreadOpen { seq, ..pressed });
}

pub(super) fn landing_in_thread(cx: &mut TestAppContext, root: u64, seq: Option<u64>) {
    let landing = ThreadOpen {
        seq,
        landing: true,
        ..opens(root)
    };
    ask_thread(cx, landing);
}

fn reply_asked(cx: &mut TestAppContext, root: u64) {
    let to_write = ThreadOpen {
        reply: true,
        ..opens(root)
    };
    ask_thread(cx, to_write);
}

fn opens(root: u64) -> ThreadOpen {
    ThreadOpen {
        at: at("general", None),
        root,
        seq: None,
        landing: false,
        reply: false,
        root_row: Vec::new(),
        unasked: false,
    }
}

pub(super) fn topic_offered(cx: &mut TestAppContext, root: u64) {
    let unasked = ThreadOpen {
        unasked: true,
        ..opens(root)
    };
    ask_thread(cx, unasked);
}

fn ask_thread(cx: &mut TestAppContext, open: ThreadOpen) {
    let ask = Some(1000 + open.root);
    cx.simulate_frame_ask(ROOM, ask, THREAD_OPEN, talk::encode(&open));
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
fn what_a_hash_offers_is_read_as_each_is_typed() {
    let (mut cx, _view) = opened();
    let spoken = |cx: &TestAppContext| {
        let asked = cx.host().requests::<Ask<::conversations::Conversations>>();
        let asked = asked.into_iter();
        let asked = asked.filter(|query| matches!(query, conversations::Query::SpokenAt { .. }));
        asked.count()
    };
    let before = spoken(&cx);
    for hash in 1..=2 {
        let ask = talk::encode(&RoomsAsk {
            at: at("general", None),
        });
        let body = asked(&mut cx, 80 + hash, ROOMS_OFFERED, ask).expect("chat answers the rooms");
        let named = talk::decode::<NamedRooms>(&body).expect("the rooms decode");
        assert!(named.rooms.iter().any(|room| room.offered), "{named:?}");
        assert_eq!(spoken(&cx), before + hash as usize);
    }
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
    let open = talk::encode(&opens(2));
    let opened = asked(&mut cx, 1, THREAD_OPEN, open.clone()).expect("answered");
    assert_eq!(
        talk::decode::<ThreadOpened>(&opened),
        Some(ThreadOpened::Opened)
    );
    assert_eq!(beside(&mut cx, &view), Some(2));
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
    assert_eq!(beside(&mut cx, &view), None);
}

#[test]
fn threads_set_below_their_message_at_a_desktop_open_on_a_page_of_their_own_on_a_phone() {
    for (touch, opens_it) in [(false, ThreadOpened::Below), (true, ThreadOpened::Opened)] {
        let (mut cx, view) = opened_with(|cx| {
            let below = super::folds::chosen("threads-below", true);
            cx.host().keep("files-settings/values", &below);
        });
        cx.simulate_touch(touch);
        if touch {
            cx.simulate_resize(390., 844.);
        }
        cx.run_until_parked();
        let to_write = talk::encode(&ThreadOpen {
            reply: true,
            ..opens(2)
        });
        let answer = asked(&mut cx, 1, THREAD_OPEN, to_write).expect("answered");
        assert_eq!(talk::decode::<ThreadOpened>(&answer), Some(opens_it));
        assert_eq!(beside(&mut cx, &view), touch.then_some(2));
        assert_eq!(cx.find("chat-thread-page").is_some(), touch);
        if touch {
            let write = given_to(&cx, THREAD).write.expect("asked to write");
            assert_eq!(write.at, at("general", Some(2)));
        }
        let is_set = view.read(|chat| chat.threads_open.below());
        assert!(is_set, "the choice stands for the reader's desktops");
    }
}

#[test]
fn a_thread_beside_the_room_is_handed_the_message_the_room_opened_it_from() {
    let (mut cx, view) = opened();
    for landing in [false, true] {
        if landing {
            cx.update(&view, |chat, _, cx| chat.open_at("general".into(), 2, cx));
            cx.run_until_parked();
        }
        let row = vec![7, u8::from(landing)];
        let from_its_message = ThreadOpen {
            landing,
            root_row: row.clone(),
            ..opens(2)
        };
        ask_thread(&mut cx, from_its_message);
        assert_eq!(given_to(&cx, THREAD).root_row, row, "as it was handed");
        assert!(given(&cx).root_row.is_empty(), "the room shows it already");
    }
    thread_beside(&mut cx, 3);
    assert!(
        given_to(&cx, THREAD).root_row.is_empty(),
        "of another thread"
    );
}

fn followed(cx: &mut TestAppContext, root: u64, followed: bool) {
    let told = ThreadFollowed {
        at: at("general", None),
        root,
        followed,
    };
    cx.simulate_frame_ask(THREAD, None, THREAD_FOLLOWED, talk::encode(&told));
    cx.run_until_parked();
}

#[test]
fn the_room_is_told_which_thread_its_reader_follows_beside_it_until_they_close_it() {
    let (mut cx, view) = opened();
    thread_beside(&mut cx, 2);
    assert_eq!(
        given(&cx).followed_beside,
        None,
        "its frame told nothing yet"
    );
    followed(&mut cx, 2, true);
    assert_eq!(given(&cx).followed_beside, Some(2));
    assert_eq!(given_to(&cx, THREAD).followed_beside, None);
    thread_beside(&mut cx, 2);
    assert_eq!(given(&cx).followed_beside, Some(2), "it was open already");
    followed(&mut cx, 2, false);
    assert_eq!(given(&cx).followed_beside, None, "its reader went up in it");
    followed(&mut cx, 2, true);
    thread_beside(&mut cx, 3);
    assert_eq!(given(&cx).followed_beside, None, "another stands there now");
    followed(&mut cx, 2, true);
    assert_eq!(
        given(&cx).followed_beside,
        None,
        "the one that went tells late"
    );
    followed(&mut cx, 3, true);
    assert_eq!(given(&cx).followed_beside, Some(3));
    cx.update(&view, |chat, _, cx| chat.close_thread_beside(cx));
    cx.run_until_parked();
    assert_eq!(given(&cx).followed_beside, None);
}

pub(super) fn holds_the_keys(cx: &TestAppContext) -> Option<&str> {
    cx.focused().and_then(wire::Node::key)
}

#[test]
fn a_thread_a_press_opens_has_the_keys_and_each_press_to_reply_asks_its_frame_to_write() {
    let (mut cx, _view) = opened();
    cx.simulate_resize(1280., 800.);
    landing_in_thread(&mut cx, 2, None);
    assert_ne!(holds_the_keys(&cx), Some(PANE), "no press asked for it");
    thread_beside(&mut cx, 2);
    assert_eq!(holds_the_keys(&cx), Some(PANE));
    assert_eq!(given_to(&cx, THREAD).write, None, "opened to be read");
    let mut presses = Vec::new();
    for _ in 0..2 {
        cx.simulate_focus("chat-room-details");
        reply_asked(&mut cx, 2);
        assert_eq!(holds_the_keys(&cx), Some(PANE));
        let write = given_to(&cx, THREAD).write.expect("asked to write");
        assert_eq!(write.at, at("general", Some(2)));
        presses.push(write.press);
    }
    assert!(
        presses[0] < presses[1],
        "each press has a number of its own"
    );
    thread_beside(&mut cx, 2);
    assert_eq!(given_to(&cx, THREAD).write, None, "opened again to be read");
}

#[test]
fn a_thread_pressed_to_reply_over_a_narrow_room_has_the_keys_too() {
    let (mut cx, view) = opened();
    cx.simulate_resize(560., 480.);
    reply_asked(&mut cx, 2);
    assert_eq!(holds_the_keys(&cx), Some(PANE));
    cx.simulate_dismiss("chat-side-over");
    assert_eq!(beside(&mut cx, &view), None);
}

#[test]
fn escape_closes_a_thread_beside_the_room_and_the_rooms_composer_is_asked_to_write() {
    for (width, height) in [(1280., 800.), (560., 480.)] {
        let (mut cx, view) = opened();
        cx.simulate_resize(width, height);
        reply_asked(&mut cx, 2);
        cx.simulate_key_down(PANE, "escape");
        cx.run_until_parked();
        assert_eq!(beside(&mut cx, &view), None);
        let write = given(&cx).write.expect("asked to write");
        assert_eq!(write.at, at("general", None));
    }
}

#[test]
fn a_send_ask_from_an_older_frame_is_answered_at_once_whoever_it_mentions() {
    let (mut cx, _view) = opened();
    let older_send_ask = talk::encode(&(at("general", None), vec![9u64]));
    assert_eq!(
        asked(&mut cx, 4, "conversations.send.ask", older_send_ask),
        Some(Vec::new())
    );
    assert!(cx.find("chat-invite-ask").is_none());
    let submitted = cx.host().requests::<Submit<::chat::Chat>>();
    let seated = submitted
        .iter()
        .any(|op| matches!(op, Op::SetMembership { .. }));
    assert!(!seated, "{submitted:?}");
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
        files: Default::default(),
    };
    assert_eq!(talk::decode::<SealedOpened>(&answer), Some(unopened));
    assert_eq!(given(&cx).seal, 0, "no seal was read, so none moved");
}

#[test]
fn posts_this_device_opened_before_are_answered_before_the_rooms_seal_is_read() {
    use mls_view::mls_keys::{self, Call};
    use view::methods::KeyMls;
    let (mut cx, view) = opened();
    let blocks = vec![conversations::Block::paragraph("Lunch at noon?")];
    let kept = borsh::to_vec(&blocks).unwrap();
    cx.host().keep("mls/post/general/1", &kept);
    cx.host()
        .handle::<KeyMls>(|ask| match mls_keys::read(&ask.call)? {
            Call::Open { sealed, .. } => Ok(borsh::to_vec(&Some(sealed)).unwrap()),
            _ => Err(view::host::Error::new("wrong_state", "only opens")),
        });
    let open = talk::encode(&SealedOpen {
        at: at("general", None),
        seqs: vec![1],
    });
    let answer = asked(&mut cx, 6, SEALED_OPEN, open).expect("answered");
    let opened = SealedOpened {
        rows: vec![(1, Some(blocks))],
        files: Default::default(),
    };
    assert_eq!(talk::decode::<SealedOpened>(&answer), Some(opened));
    view.read(|chat| {
        assert!(chat.frames.opens.is_empty(), "no ask waits for the seal");
        assert!(!chat.seals.rooms.contains_key("general"));
    });
}

#[test]
fn a_page_opened_with_one_readers_keys_is_never_answered_to_the_next() {
    use mls_view::mls_keys::{self, Call};
    use view::methods::KeyMls;
    let (mut cx, _view) = opened();
    let lunch = vec![conversations::Block::paragraph("Lunch at noon?")];
    let kept = borsh::to_vec(&lunch).unwrap();
    cx.host().keep("mls/post/general/1", &kept);
    cx.host().never::<KeyMls>();
    let open = talk::encode(&SealedOpen {
        at: at("general", None),
        seqs: vec![1],
    });
    let answer = asked(&mut cx, 6, SEALED_OPEN, open);
    assert_eq!(answer, None, "its key is still out");
    cx.host().stream::<HostSession>().send(Session {
        signer: "0a0b".into(),
        account: Some(10),
        ..session()
    });
    cx.run_until_parked();
    let theirs = vec![conversations::Block::paragraph("What the next one opened")];
    let kept = borsh::to_vec(&theirs).unwrap();
    cx.host().keep("mls/post/general/1", &kept);
    cx.host()
        .handle::<KeyMls>(|ask| match mls_keys::read(&ask.call)? {
            Call::Open { sealed, .. } => Ok(borsh::to_vec(&Some(sealed)).unwrap()),
            _ => Err(view::host::Error::new("wrong_state", "only opens")),
        });
    cx.host().answer_held::<KeyMls>();
    cx.run_until_parked();
    let answer = answered(&cx, 6).expect("the page is read again for the next reader");
    let opened = talk::decode::<SealedOpened>(&answer).unwrap();
    assert_ne!(opened.rows, vec![(1, Some(lunch))]);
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
        files: Default::default(),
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
        files: Default::default(),
    });
    let answer = asked(&mut cx, 8, POST, post).expect("answered");
    let refused = matches!(talk::decode::<Posted>(&answer), Some(Posted::Refused(_)));
    assert!(refused);
}

#[test]
fn a_frames_own_report_to_the_centre_is_not_echoed_by_chat() {
    let (mut cx, _view) = opened();
    let entry = given(&cx).entry;
    shown(&mut cx, "general", 3);
    assert_eq!(given(&cx).entry, entry);
    assert!(cx.host().requests::<view::methods::TellShown>().is_empty());
}

fn unjoined(chat: &Chat, channel: &str) -> chat_sealed::RoomSeal<crate::member::InApp> {
    chat_sealed::RoomSeal {
        slot: chat.seals.slot.clone(),
        channel: channel.into(),
        me: 7,
        group: Some(conversations::Group {
            group_id: Vec::new(),
            epoch: 0,
            leaves: Vec::new(),
            behind: false,
            seated: Vec::new(),
        }),
        there: false,
        afar: None,
        standing: Default::default(),
        keys: Default::default(),
    }
}

#[test]
fn a_send_in_a_sealed_room_waits_for_this_device_to_enter_its_account() {
    let (mut cx, view) = opened();
    let locked = "the key store is locked";
    cx.host()
        .refuse::<view::methods::KeyMls>("wrong_state", locked);
    cx.host()
        .refuse::<view::methods::KeyMlsTurn>("wrong_state", locked);
    cx.update(&view, |chat, _, _| {
        let seal = std::rc::Rc::new(std::cell::RefCell::new(unjoined(chat, "general")));
        chat.seals.rooms.insert("general".into(), seal);
        chat.seals.device = crate::sealing::Entering::Waiting;
        assert!(
            chat.route("general", false).entering.is_none(),
            "a held post sent again is no press"
        );
        assert!(chat.route("general", true).entering.is_some());
    });
    let post = talk::encode(&PostAsk {
        at: at("general", None),
        message_id: "m3".into(),
        blocks: vec![conversations::Block::paragraph("hello")],
        in_timeline: true,
        files: Default::default(),
    });
    let answer = asked(&mut cx, 9, POST, post).expect("answered");
    let Some(Posted::Refused(said)) = talk::decode::<Posted>(&answer) else {
        panic!("the entry was refused, so the post is");
    };
    let reason = said.to_lowercase();
    assert!(reason.contains("key store is locked"), "{said}");
    view.read(|chat| {
        assert_eq!(
            chat.seals.device,
            crate::sealing::Entering::Refused(said.clone()),
            "the room's header says it too"
        );
    });
}

fn held(ask: u64, room: &str) -> crate::frame::Waits {
    let post = PostAsk {
        at: at(room, None),
        message_id: "m4".into(),
        blocks: vec![conversations::Block::paragraph("hello")],
        in_timeline: true,
        files: Default::default(),
    };
    crate::frame::Waits {
        asks: vec![ask],
        post,
        awaits: chat_sealed::Awaits::TheirDevice,
    }
}

#[test]
fn a_post_held_once_its_room_was_left_waits_under_that_rooms_seal_and_never_for_another_reader() {
    let (mut cx, view) = opened();
    cx.update(&view, |chat, _, cx| {
        assert!(!chat.seals.following.contains_key("dm-7-10"));
        chat.hold_post(held(12, "dm-7-10"), (false, 0), cx);
        assert!(chat.seals.following.contains_key("dm-7-10"));
    });
    cx.run_until_parked();
    assert_eq!(answered(&cx, 12), None, "it waits");
    cx.host().stream::<HostSession>().send(Session {
        signer: "0a0b".into(),
        account: Some(10),
        ..session()
    });
    cx.run_until_parked();
    view.read(|chat| assert!(chat.frames.posts.is_empty() && chat.seals.following.len() <= 1));
}

#[test]
fn a_post_held_waits_while_no_account_is_told_for_the_one_that_wrote_it() {
    let (mut cx, view) = opened();
    cx.update(&view, |chat, _, cx| {
        chat.hold_post(held(12, "dm-7-10"), (false, 0), cx);
    });
    let sessions = cx.host().stream::<HostSession>();
    sessions.send(Session {
        account: None,
        ..session()
    });
    cx.run_until_parked();
    assert_eq!(answered(&cx, 12), None, "nobody else is here");
    sessions.send(session());
    cx.run_until_parked();
    assert_eq!(answered(&cx, 12), None, "its writer is back");
    view.read(|chat| {
        assert!(chat.frames.posts.contains_key("dm-7-10"));
        assert!(chat.seals.following.contains_key("dm-7-10"));
    });
}

#[test]
fn what_one_reader_opened_of_a_sealed_room_does_not_stand_for_the_next() {
    let (mut cx, view) = opened();
    cx.update(&view, |chat, _, _| {
        let seal = std::rc::Rc::new(std::cell::RefCell::new(unjoined(chat, "general")));
        chat.seals.rooms.insert("general".into(), seal);
        chat.frames
            .opens
            .insert("general".into(), vec![(14, vec![1])]);
    });
    cx.host().stream::<HostSession>().send(Session {
        signer: "0a0b".into(),
        account: Some(10),
        ..session()
    });
    cx.run_until_parked();
    assert!(!view.read(|chat| chat.sealed("general")));
    let unopened = SealedOpened {
        rows: vec![(1, None)],
        files: Default::default(),
    };
    let answer = answered(&cx, 14).expect("the wait ends with the reader");
    assert_eq!(talk::decode::<SealedOpened>(&answer), Some(unopened));
}

#[test]
fn a_room_that_reads_as_sealed_is_entered_once_whichever_way_it_was_opened() {
    use crate::sealing::Read;
    use chat_sealed::Direct;
    let (mut cx, view) = opened();
    cx.update(&view, |chat, _, cx| {
        chat.seals.device = crate::sealing::Entering::Waiting;
        chat.follow_route("dm-7-8".into(), None, 0, cx);
        assert_eq!(chat.seals.opened.as_deref(), Some("dm-7-8"));
        let unsealed = Read::Open {
            sealable: false,
            peer_live: false,
            offered: Default::default(),
            direct: Some(Direct {
                sealed_only: true,
                afar: None,
            }),
        };
        chat.seal_read("dm-7-8".into(), Ok(unsealed), cx);
        assert!(chat.seals.opened.is_some(), "an open room enters nothing");
        let sealed = Read::Sealed(unjoined(chat, "dm-7-8"));
        chat.seal_read("dm-7-8".into(), Ok(sealed), cx);
        assert_eq!(chat.seals.opened, None, "a sealed one enters");
        chat.choose("general".into(), cx);
        assert_eq!(chat.seals.opened.as_deref(), Some("general"));
    });
}
