use super::{
    chats::{dialog, listed, message, peer},
    history::history_commands,
    login,
    server::{self, Boxed, Server},
};
use crate::auth::decode;
use grammers_tl_types::{self as tl, Identifiable, Serializable};
use view::wire::ListCommand;

const HALF: i32 = crate::chats::LOCAL_FIRST_PAGE_SIZE / 2;
const NEWS: i64 = 50;
const TALK: i64 = 51;
const ROOT: i32 = 900;

fn header(to: i32) -> tl::enums::MessageReplyHeader {
    tl::enums::MessageReplyHeader::Header(tl::types::MessageReplyHeader {
        reply_to_scheduled: false,
        forum_topic: false,
        quote: false,
        reply_to_ephemeral: false,
        reply_to_msg_id: Some(to),
        reply_to_peer_id: None,
        reply_from: None,
        reply_media: None,
        reply_to_top_id: None,
        quote_text: None,
        quote_entities: None,
        quote_offset: None,
        todo_item_id: None,
        poll_option: None,
    })
}

fn said(id: i32, text: &str) -> tl::enums::Message {
    message(id, peer(8), peer(8), server::UNIX as i32 - 1000 + id, text)
}

fn quoting(id: i32, quoted: i32, text: &str) -> tl::enums::Message {
    let mut row = said(id, text);
    if let tl::enums::Message::Message(row) = &mut row {
        row.reply_to = Some(header(quoted));
    }
    row
}

fn page(messages: Vec<tl::enums::Message>, count: i32) -> Vec<u8> {
    tl::types::messages::MessagesSlice {
        inexact: false,
        count,
        next_rate: None,
        offset_id_offset: None,
        search_flood: None,
        messages,
        topics: vec![],
        chats: vec![],
        users: vec![],
    }
    .boxed()
}

fn numbered(ids: impl DoubleEndedIterator<Item = i32>) -> Vec<tl::enums::Message> {
    ids.rev()
        .map(|id| said(id, &format!("Message {id}")))
        .collect()
}

fn opened_with_quotes() -> (view::testing::TestAppContext, Server) {
    let (mut cx, mut server) = listed();
    cx.simulate_click("chat-u8");
    server.pump(&mut cx);
    let (id, _) = server.take::<tl::functions::messages::GetHistory>();
    server.reply(
        &mut cx,
        id,
        page(
            vec![
                quoting(300, 299, "Agreed"),
                quoting(299, 120, "Same plan as before?"),
            ],
            300,
        ),
    );
    (cx, server)
}

#[test]
fn a_loaded_quote_is_revealed_in_place() {
    let (mut cx, mut server) = opened_with_quotes();
    cx.simulate_click("quote-300");
    server.pump(&mut cx);
    assert!(
        server
            .find::<tl::functions::messages::GetHistory>()
            .is_none()
    );
    let commands = history_commands(&cx);
    assert!(
        commands.contains(&ListCommand::ScrollToRevealItem(0)),
        "{commands:?}"
    );
}

#[test]
fn a_quote_beyond_the_loaded_messages_reads_its_page_and_newer_pages_follow() {
    let (mut cx, mut server) = opened_with_quotes();
    cx.simulate_click("quote-299");
    server.pump(&mut cx);
    let (id, request) = server.take::<tl::functions::messages::GetHistory>();
    assert_eq!(
        (request.offset_id, request.add_offset, request.limit),
        (120, -HALF, 2 * HALF)
    );
    server.reply(&mut cx, id, page(numbered(120 - HALF..120 + HALF), 300));
    let commands = history_commands(&cx);
    assert!(
        commands.contains(&ListCommand::ScrollToRevealItem(HALF as usize)),
        "{commands:?}"
    );
    cx.simulate_range("history", 0..(2 * HALF) as usize);
    assert!(cx.has_text("Message 120"));
    assert!(
        !cx.has_text("Agreed"),
        "the page around the quote stands in for the loaded messages"
    );
    let newest = 120 + HALF - 1;
    cx.simulate_bounds(&format!("history-last-{newest}"), (0., 0.), (400., 26.));
    server.pump(&mut cx);
    let (id, request) = server.take::<tl::functions::messages::GetHistory>();
    assert_eq!((request.offset_id, request.add_offset), (newest, -2 * HALF));
    server.reply(&mut cx, id, page(numbered(newest + 1..newest + 5), 300));
    cx.simulate_range("history", 0..(2 * HALF + 4) as usize);
    assert!(cx.has_text("Message 148"));
    assert!(
        cx.find(&format!("history-last-{}", newest + 4)).is_none(),
        "a short page of newer messages reached the end"
    );
}

fn channel_peer(id: i64) -> tl::enums::Peer {
    tl::enums::Peer::Channel(tl::types::PeerChannel { channel_id: id })
}

fn input_channel(id: i64) -> tl::enums::InputPeer {
    tl::enums::InputPeer::Channel(tl::types::InputPeerChannel {
        channel_id: id,
        access_hash: id * 10,
    })
}

fn channel(id: i64, kind: u32, title: &str) -> tl::enums::Chat {
    let mut bytes = tl::types::Channel::CONSTRUCTOR_ID.to_le_bytes().to_vec();
    ((1u32 << 13) | kind).serialize(&mut bytes);
    0u32.serialize(&mut bytes);
    id.serialize(&mut bytes);
    (id * 10).serialize(&mut bytes);
    title.to_owned().serialize(&mut bytes);
    tl::enums::ChatPhoto::Empty.serialize(&mut bytes);
    0i32.serialize(&mut bytes);
    decode(&bytes).unwrap()
}

fn news() -> tl::enums::Chat {
    channel(NEWS, 1 << 5, "Morning Brief")
}

fn talk() -> tl::enums::Chat {
    channel(TALK, 1 << 8, "Morning Brief Chat")
}

fn post(id: i32, text: &str, comments: i32) -> tl::enums::Message {
    let mut row = message(
        id,
        channel_peer(NEWS),
        channel_peer(NEWS),
        server::UNIX as i32,
        text,
    );
    if let tl::enums::Message::Message(row) = &mut row {
        row.replies = Some(tl::enums::MessageReplies::Replies(
            tl::types::MessageReplies {
                comments: true,
                replies: comments,
                replies_pts: 1,
                recent_repliers: Some(vec![peer(8)]),
                channel_id: Some(TALK),
                max_id: None,
                read_max_id: None,
            },
        ));
    }
    row
}

fn comment(id: i32, text: &str) -> tl::enums::Message {
    let mut row = message(id, channel_peer(TALK), peer(8), server::UNIX as i32, text);
    if let tl::enums::Message::Message(row) = &mut row {
        row.reply_to = Some(header(ROOT));
    }
    row
}

#[test]
fn a_post_opens_its_comments_takes_one_and_leaving_returns_to_the_post() {
    let mut cx = Server::context();
    let mut server = Server::default();
    server.open(&mut cx);
    login::sign_in(&mut cx, &mut server);
    let (id, _) = server.take::<tl::functions::messages::GetDialogs>();
    server.reply(
        &mut cx,
        id,
        tl::types::messages::Dialogs {
            dialogs: vec![dialog(channel_peer(NEWS), 40)],
            messages: vec![post(40, "Race report", 2)],
            chats: vec![news()],
            users: vec![login::user(8, "Bob", 88)],
        }
        .boxed(),
    );
    cx.simulate_click("chat-c50");
    server.pump(&mut cx);
    let (id, _) = server.take::<tl::functions::messages::GetHistory>();
    server.reply(&mut cx, id, page(vec![post(40, "Race report", 2)], 1));
    assert!(cx.has_text("2 comments"), "{:?}", cx.texts());
    cx.simulate_click("comments-40");
    server.pump(&mut cx);
    let (id, request) = server.take::<tl::functions::messages::GetDiscussionMessage>();
    assert_eq!((request.peer, request.msg_id), (input_channel(NEWS), 40));
    server.reply(
        &mut cx,
        id,
        tl::types::messages::DiscussionMessage {
            messages: vec![message(
                ROOT,
                channel_peer(TALK),
                channel_peer(NEWS),
                server::UNIX as i32,
                "Race report",
            )],
            max_id: Some(902),
            read_inbox_max_id: Some(902),
            read_outbox_max_id: None,
            unread_count: 0,
            chats: vec![news(), talk()],
            users: vec![],
        }
        .boxed(),
    );
    let (id, request) = server.take::<tl::functions::messages::GetReplies>();
    assert_eq!(
        (request.peer, request.msg_id, request.offset_id),
        (input_channel(TALK), ROOT, 0)
    );
    server.reply(
        &mut cx,
        id,
        page(
            vec![comment(902, "Great pace"), comment(901, "Congrats")],
            2,
        ),
    );
    assert!(cx.has_text("Comments"));
    assert!(cx.has_text("Race report"));
    assert!(cx.has_text("Great pace"));
    assert!(
        cx.find("quote-902").is_none(),
        "a comment does not quote the post every comment answers"
    );
    cx.simulate_input("compose", "Well run");
    cx.simulate_click("send");
    server.pump(&mut cx);
    let (id, sent) = server.take::<tl::functions::messages::SendMessage>();
    assert_eq!(sent.peer, input_channel(TALK));
    let Some(tl::enums::InputReplyTo::Message(reply_to)) = sent.reply_to else {
        panic!("a comment answers the post");
    };
    assert_eq!(
        (reply_to.reply_to_msg_id, reply_to.top_msg_id),
        (ROOT, None)
    );
    let mut mine = comment(903, "Well run");
    if let tl::enums::Message::Message(row) = &mut mine {
        row.out = true;
    }
    server.reply(
        &mut cx,
        id,
        tl::types::Updates {
            updates: vec![tl::enums::Update::NewChannelMessage(
                tl::types::UpdateNewChannelMessage {
                    message: mine,
                    pts: 2,
                    pts_count: 1,
                },
            )],
            users: vec![],
            chats: vec![talk()],
            date: server::UNIX as i32,
            seq: 0,
        }
        .boxed(),
    );
    assert!(cx.has_text("Well run"), "{:?}", cx.texts());
    cx.simulate_resize(1280., 800.);
    cx.run_until_parked();
    assert!(cx.find("chat-c50").is_some(), "{:?}", cx.texts());
    assert!(
        cx.find("chat-c51").is_none(),
        "a comment does not list a group the reader never joined"
    );
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    cx.simulate_click("back");
    server.pump(&mut cx);
    let (latest, request) = server.take::<tl::functions::messages::GetHistory>();
    assert_eq!(
        (request.peer.clone(), request.offset_id),
        (input_channel(NEWS), 0)
    );
    let (around, request) = server.take::<tl::functions::messages::GetHistory>();
    assert_eq!((request.offset_id, request.add_offset), (40, -HALF));
    server.reply(&mut cx, latest, page(vec![post(40, "Race report", 3)], 1));
    server.reply(&mut cx, around, page(vec![post(40, "Race report", 3)], 1));
    assert!(cx.has_text("3 comments"), "{:?}", cx.texts());
    let commands = history_commands(&cx);
    assert!(
        commands.contains(&ListCommand::ScrollToRevealItem(0)),
        "{commands:?}"
    );
}

#[test]
fn a_forwarded_message_names_whom_it_came_from_over_its_words() {
    let (mut cx, mut server) = listed();
    cx.simulate_click("chat-u8");
    server.pump(&mut cx);
    let (id, _) = server.take::<tl::functions::messages::GetHistory>();
    let mut header = tl::types::MessageFwdHeader::CONSTRUCTOR_ID
        .to_le_bytes()
        .to_vec();
    (1u32 << 5).serialize(&mut header);
    "Alice".to_owned().serialize(&mut header);
    (server::UNIX as i32).serialize(&mut header);
    let mut row = said(50, "Meet at the north gate");
    if let tl::enums::Message::Message(row) = &mut row {
        row.fwd_from = Some(decode(&header).unwrap());
    }
    server.reply(&mut cx, id, page(vec![row], 1));
    assert!(cx.has_text("Forwarded from Alice"), "{:?}", cx.texts());
    assert!(cx.has_text("Meet at the north gate"));
}
