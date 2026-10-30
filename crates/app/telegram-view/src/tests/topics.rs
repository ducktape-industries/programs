use super::{
    chats::{dialog, message, peer},
    login,
    server::{self, Boxed, Server},
};
use crate::auth::decode;
use grammers_tl_types::{self as tl, Identifiable, Serializable};

const FORUM: i64 = 77;

fn forum_peer() -> tl::enums::Peer {
    tl::enums::Peer::Channel(tl::types::PeerChannel { channel_id: FORUM })
}

fn forum() -> tl::enums::Chat {
    let mut bytes = tl::types::Channel::CONSTRUCTOR_ID.to_le_bytes().to_vec();
    ((1u32 << 30) | (1 << 13) | (1 << 8) | 1).serialize(&mut bytes);
    0u32.serialize(&mut bytes);
    FORUM.serialize(&mut bytes);
    777i64.serialize(&mut bytes);
    "Runners".to_owned().serialize(&mut bytes);
    tl::enums::ChatPhoto::Empty.serialize(&mut bytes);
    0i32.serialize(&mut bytes);
    decode(&bytes).unwrap()
}

fn in_topic(id: i32, topic: i32, text: &str) -> tl::enums::Message {
    let mut row = message(id, forum_peer(), peer(8), server::UNIX as i32, text);
    if let tl::enums::Message::Message(row) = &mut row {
        row.reply_to = Some(tl::enums::MessageReplyHeader::Header(
            tl::types::MessageReplyHeader {
                reply_to_scheduled: false,
                forum_topic: true,
                quote: false,
                reply_to_ephemeral: false,
                reply_to_msg_id: Some(topic),
                reply_to_peer_id: None,
                reply_from: None,
                reply_media: None,
                reply_to_top_id: None,
                quote_text: None,
                quote_entities: None,
                quote_offset: None,
                todo_item_id: None,
                poll_option: None,
            },
        ));
    }
    row
}

fn topic(id: i32, title: &str, top: i32, unread: i32) -> tl::enums::ForumTopic {
    tl::enums::ForumTopic::Topic(tl::types::ForumTopic {
        my: false,
        closed: false,
        pinned: id == 1,
        short: false,
        hidden: false,
        title_missing: false,
        id,
        date: server::UNIX as i32,
        peer: forum_peer(),
        title: title.into(),
        icon_color: 0x8EEE98,
        icon_emoji_id: None,
        top_message: top,
        read_inbox_max_id: top - unread,
        read_outbox_max_id: 0,
        unread_count: unread,
        unread_mentions_count: 0,
        unread_reactions_count: 0,
        unread_poll_votes_count: 0,
        from_id: peer(8),
        notify_settings: decode(
            &[
                tl::types::PeerNotifySettings::CONSTRUCTOR_ID.to_le_bytes(),
                [0; 4],
            ]
            .concat(),
        )
        .unwrap(),
        draft: None,
    })
}

fn updates() -> Vec<u8> {
    tl::types::Updates {
        updates: vec![],
        users: vec![],
        chats: vec![],
        date: server::UNIX as i32,
        seq: 0,
    }
    .boxed()
}

pub(super) fn topic_opened(cx: &mut view::testing::TestAppContext, server: &mut Server) {
    cx.simulate_click("topic-20");
    server.pump(cx);
    let (id, _) = server.take::<tl::functions::messages::GetReplies>();
    server.reply(
        cx,
        id,
        tl::types::messages::ChannelMessages {
            inexact: false,
            pts: 1,
            count: 1,
            offset_id_offset: None,
            messages: vec![in_topic(30, 20, "Long run on Sunday")],
            topics: vec![],
            chats: vec![forum()],
            users: vec![login::user(8, "Bob", 88)],
        }
        .boxed(),
    );
}

pub(super) fn forum_open() -> (view::testing::TestAppContext, Server) {
    let mut cx = Server::context();
    let mut server = Server::default();
    server.open(&mut cx);
    login::sign_in(&mut cx, &mut server);
    let (id, _) = server.take::<tl::functions::messages::GetDialogs>();
    server.reply(
        &mut cx,
        id,
        tl::types::messages::Dialogs {
            dialogs: vec![dialog(forum_peer(), 30)],
            messages: vec![in_topic(30, 20, "Long run on Sunday")],
            chats: vec![forum()],
            users: vec![login::user(8, "Bob", 88)],
        }
        .boxed(),
    );
    cx.simulate_click("chat-c77");
    server.pump(&mut cx);
    let (id, request) = server.take::<tl::functions::messages::GetForumTopics>();
    assert_eq!(
        request.peer,
        tl::enums::InputPeer::Channel(tl::types::InputPeerChannel {
            channel_id: FORUM,
            access_hash: 777
        })
    );
    assert_eq!((request.offset_id, request.offset_topic), (0, 0));
    server.reply(
        &mut cx,
        id,
        tl::types::messages::ForumTopics {
            order_by_create_date: false,
            count: 2,
            topics: vec![topic(1, "General", 5, 0), topic(20, "Long runs", 30, 1)],
            messages: vec![in_topic(30, 20, "Long run on Sunday")],
            chats: vec![forum()],
            users: vec![login::user(8, "Bob", 88)],
            pts: 1,
        }
        .boxed(),
    );
    (cx, server)
}

#[test]
fn a_forum_opens_to_its_topics_and_a_topic_reads_and_sends_in_its_thread() {
    let (mut cx, mut server) = forum_open();
    assert!(cx.has_text("General"));
    assert!(cx.has_text("Long runs"));
    assert!(cx.has_text("Long run on Sunday"));
    assert!(
        server
            .find::<tl::functions::messages::GetHistory>()
            .is_none()
    );
    cx.simulate_click("topic-20");
    server.pump(&mut cx);
    let (id, request) = server.take::<tl::functions::messages::GetReplies>();
    assert_eq!((request.msg_id, request.offset_id), (20, 0));
    server.reply(
        &mut cx,
        id,
        tl::types::messages::ChannelMessages {
            inexact: false,
            pts: 1,
            count: 1,
            offset_id_offset: None,
            messages: vec![in_topic(30, 20, "Long run on Sunday")],
            topics: vec![],
            chats: vec![forum()],
            users: vec![login::user(8, "Bob", 88)],
        }
        .boxed(),
    );
    let (_, read) = server.take::<tl::functions::messages::ReadDiscussion>();
    assert_eq!((read.msg_id, read.read_max_id), (20, 30));
    assert!(
        server
            .find::<tl::functions::channels::ReadHistory>()
            .is_none()
    );
    cx.simulate_input("compose", "See you at eight");
    cx.simulate_click("send");
    server.pump(&mut cx);
    let (_, sent) = server.take::<tl::functions::messages::SendMessage>();
    let Some(tl::enums::InputReplyTo::Message(reply_to)) = sent.reply_to else {
        panic!("a topic's message names its topic");
    };
    assert_eq!(
        (reply_to.reply_to_msg_id, reply_to.top_msg_id),
        (20, Some(20))
    );
}

#[test]
fn the_general_topic_sends_without_a_reply_and_only_its_messages_show() {
    let (mut cx, mut server) = forum_open();
    cx.simulate_click("topic-1");
    server.pump(&mut cx);
    let (id, request) = server.take::<tl::functions::messages::GetReplies>();
    assert_eq!(request.msg_id, 1);
    server.reply(
        &mut cx,
        id,
        tl::types::messages::ChannelMessages {
            inexact: false,
            pts: 1,
            count: 1,
            offset_id_offset: None,
            messages: vec![
                message(5, forum_peer(), peer(8), server::UNIX as i32, "Welcome"),
                in_topic(30, 20, "Long run on Sunday"),
            ],
            topics: vec![],
            chats: vec![forum()],
            users: vec![login::user(8, "Bob", 88)],
        }
        .boxed(),
    );
    assert!(cx.has_text("Welcome"));
    assert!(
        !cx.has_text("Long run on Sunday"),
        "the other topic's message stays out of General"
    );
    cx.simulate_input("compose", "Hi all");
    cx.simulate_click("send");
    server.pump(&mut cx);
    let (_, sent) = server.take::<tl::functions::messages::SendMessage>();
    assert!(sent.reply_to.is_none());
}

#[test]
fn an_admin_closes_reopens_pins_and_creates_topics() {
    let (mut cx, mut server) = forum_open();
    cx.simulate_click("topic-20");
    server.pump(&mut cx);
    let (id, _) = server.take::<tl::functions::messages::GetReplies>();
    server.reply(
        &mut cx,
        id,
        tl::types::messages::ChannelMessages {
            inexact: false,
            pts: 1,
            count: 0,
            offset_id_offset: None,
            messages: vec![],
            topics: vec![],
            chats: vec![],
            users: vec![],
        }
        .boxed(),
    );
    cx.simulate_click("topic-menu");
    cx.simulate_click("topic-menu/close");
    server.pump(&mut cx);
    let (id, edit) = server.take::<tl::functions::messages::EditForumTopic>();
    assert_eq!(
        (edit.topic_id, edit.closed, edit.title),
        (20, Some(true), None)
    );
    server.reply(&mut cx, id, updates());
    let (id, _) = server.take::<tl::functions::messages::GetForumTopics>();
    let mut closed = topic(20, "Long runs", 30, 0);
    let tl::enums::ForumTopic::Topic(row) = &mut closed else {
        unreachable!()
    };
    row.closed = true;
    server.reply(
        &mut cx,
        id,
        tl::types::messages::ForumTopics {
            order_by_create_date: false,
            count: 2,
            topics: vec![topic(1, "General", 5, 0), closed],
            messages: vec![],
            chats: vec![],
            users: vec![],
            pts: 1,
        }
        .boxed(),
    );
    assert!(cx.has_text(crate::words::TOPIC_IS_CLOSED));
    cx.simulate_click("topic-reopen");
    server.pump(&mut cx);
    let (_, reopen) = server.take::<tl::functions::messages::EditForumTopic>();
    assert_eq!((reopen.topic_id, reopen.closed), (20, Some(false)));
    cx.simulate_click("topic-menu");
    cx.simulate_click("topic-menu/pin");
    server.pump(&mut cx);
    let (_, pin) = server.take::<tl::functions::messages::UpdatePinnedForumTopic>();
    assert_eq!((pin.topic_id, pin.pinned), (20, true));
    cx.simulate_click("back");
    cx.simulate_click("topic-new");
    cx.simulate_input("topic-title", "Races");
    cx.simulate_click("topic-color-Violet");
    cx.simulate_click("topic-save");
    server.pump(&mut cx);
    let (_, created) = server.take::<tl::functions::messages::CreateForumTopic>();
    assert_eq!(
        (
            created.title.as_str(),
            created.icon_color,
            created.icon_emoji_id
        ),
        ("Races", Some(0xCB86DB), None)
    );
}

#[test]
fn a_message_names_its_topic_by_the_forum_reply_header() {
    let me = Some(9);
    let chat = crate::chats::Peer::Channel(FORUM);
    let row = crate::history::Message::parse(&in_topic(31, 20, "Tempo"), me, chat);
    assert_eq!(row.topic, Some(20));
    assert!(row.reply_to.is_none());
    let plain = crate::history::Message::parse(
        &message(
            32,
            forum_peer(),
            peer(8),
            server::UNIX as i32,
            "General chat",
        ),
        me,
        chat,
    );
    assert_eq!(plain.topic, None);
}

#[test]
fn a_refused_topic_read_brings_its_unread_count_back_and_reopening_retries_it() {
    let (mut cx, mut server) = forum_open();
    topic_opened(&mut cx, &mut server);
    let (id, _) = server.take::<tl::functions::messages::ReadDiscussion>();
    server.reply(
        &mut cx,
        id,
        tl::types::RpcError {
            error_code: 400,
            error_message: "READ_FAILED".into(),
        }
        .boxed(),
    );
    assert!(cx.has_text(crate::words::READ_REFUSED), "{:?}", cx.texts());
    cx.simulate_click("back");
    assert!(cx.has_text("1"), "{:?}", cx.texts());
    topic_opened(&mut cx, &mut server);
    let (_, read) = server.take::<tl::functions::messages::ReadDiscussion>();
    assert_eq!((read.msg_id, read.read_max_id), (20, 30));
}

#[test]
fn a_topic_delete_that_needs_more_pages_continues_in_its_own_forum() {
    let (mut cx, mut server) = forum_open();
    topic_opened(&mut cx, &mut server);
    cx.simulate_click("topic-menu");
    cx.simulate_click("topic-menu/delete");
    server.pump(&mut cx);
    let (id, first) = server.take::<tl::functions::messages::DeleteTopicHistory>();
    assert_eq!(first.top_msg_id, 20);
    cx.simulate_click("back");
    cx.simulate_click("topics-back");
    server.reply(
        &mut cx,
        id,
        tl::types::messages::AffectedHistory {
            pts: 2,
            pts_count: 1,
            offset: 1,
        }
        .boxed(),
    );
    let (_, next) = server.take::<tl::functions::messages::DeleteTopicHistory>();
    assert_eq!(
        (next.peer, next.top_msg_id),
        (
            tl::enums::InputPeer::Channel(tl::types::InputPeerChannel {
                channel_id: FORUM,
                access_hash: 777
            }),
            20
        )
    );
}

#[test]
fn a_back_swipe_climbs_from_a_topic_to_its_topics_to_the_chat_list() {
    let (mut cx, mut server) = forum_open();
    topic_opened(&mut cx, &mut server);
    assert!(cx.has_text("Long run on Sunday"));
    cx.simulate_back();
    assert!(cx.has_text("General"), "{:?}", cx.texts());
    assert!(cx.has_text(crate::words::TOPICS), "{:?}", cx.texts());
    cx.simulate_back();
    assert!(cx.has_text(crate::words::CHAT_LIST), "{:?}", cx.texts());
    assert!(!cx.has_text(crate::words::TOPICS), "{:?}", cx.texts());
}
