use super::{
    chats::{dialog, listed, message, peer},
    login,
    server::{self, Boxed, Server},
    updates::state,
};
use crate::words;
use grammers_tl_types as tl;

pub(super) fn history() -> Vec<u8> {
    tl::types::messages::Messages {
        messages: vec![message(
            10,
            peer(8),
            peer(8),
            server::UNIX as i32,
            "Hello from Bob",
        )],
        topics: vec![],
        chats: vec![],
        users: vec![],
    }
    .boxed()
}

pub(super) fn opened() -> (view::testing::TestAppContext, super::server::Server) {
    let (mut cx, mut server) = listed();
    cx.simulate_click("chat-u8");
    server.pump(&mut cx);
    let (id, request) = server.take::<tl::functions::messages::GetHistory>();
    assert_eq!(
        request.peer,
        tl::enums::InputPeer::User(tl::types::InputPeerUser {
            user_id: 8,
            access_hash: 88
        })
    );
    server.reply(&mut cx, id, history());
    (cx, server)
}

#[test]
fn history_draws_senders_times_and_media_and_reads_older_messages_above_the_reader() {
    let (mut cx, mut server) = listed();
    cx.simulate_click("chat-u8");
    server.pump(&mut cx);
    let (id, request) = server.take::<tl::functions::messages::GetHistory>();
    assert_eq!(request.offset_id, 0);
    let mut photo = message(11, peer(8), peer(8), server::UNIX as i32, "");
    if let tl::enums::Message::Message(message) = &mut photo {
        message.media = Some(tl::enums::MessageMedia::Photo(
            tl::types::MessageMediaPhoto {
                spoiler: false,
                live_photo: false,
                photo: None,
                ttl_seconds: None,
                video: None,
            },
        ));
    }
    let mut file = message(10, peer(8), peer(8), server::UNIX as i32 - 10, "");
    if let tl::enums::Message::Message(message) = &mut file {
        message.media = Some(tl::enums::MessageMedia::Document(
            tl::types::MessageMediaDocument {
                nopremium: false,
                spoiler: false,
                video: false,
                round: false,
                voice: false,
                alt_documents: None,
                video_cover: None,
                video_timestamp: None,
                ttl_seconds: None,
                document: Some(tl::enums::Document::Document(tl::types::Document {
                    id: 1,
                    access_hash: 2,
                    file_reference: vec![],
                    date: 0,
                    mime_type: "text/plain".into(),
                    size: 5,
                    thumbs: None,
                    video_thumbs: None,
                    dc_id: 2,
                    attributes: vec![tl::enums::DocumentAttribute::Filename(
                        tl::types::DocumentAttributeFilename {
                            file_name: "notes.txt".into(),
                        },
                    )],
                })),
            },
        ));
    }
    server.reply(
        &mut cx,
        id,
        tl::types::messages::MessagesSlice {
            inexact: false,
            count: 3,
            next_rate: None,
            offset_id_offset: None,
            search_flood: None,
            messages: vec![photo, file],
            topics: vec![],
            chats: vec![],
            users: vec![],
        }
        .boxed(),
    );
    assert!(cx.has_text("Photo"), "{:?}", cx.texts());
    assert!(cx.has_text("notes.txt"));
    assert!(cx.has_text("8:00 AM"));
    cx.simulate_bounds("history-first-10", (0., 0.), (400., 26.));
    server.pump(&mut cx);
    let (id, request) = server.take::<tl::functions::messages::GetHistory>();
    assert_eq!(request.offset_id, 10);
    server.reply(
        &mut cx,
        id,
        tl::types::messages::Messages {
            messages: vec![message(
                9,
                peer(8),
                peer(8),
                server::UNIX as i32 - 20,
                "An older message",
            )],
            topics: vec![],
            chats: vec![],
            users: vec![],
        }
        .boxed(),
    );
    let above = view::wire::ListCommand::Splice {
        start: 0,
        end: 0,
        count: 1,
    };
    assert_eq!(
        history_commands(&cx),
        [above],
        "the page lands above every row being read, its day label with it"
    );
    assert!(
        cx.has_text("An older message"),
        "the page lands drawn: the window takes in the rows the overdraw above shows"
    );
    cx.simulate_range("history", 0..3);
    assert!(cx.has_text("An older message"));
    assert!(cx.has_text("Photo"));
    let texts = cx.texts();
    assert!(
        texts.iter().position(|text| text == "An older message")
            < texts.iter().position(|text| text == "Photo")
    );
    assert!(cx.find("older").is_none());
}

#[test]
fn a_history_answer_does_not_reopen_a_chat_the_reader_left() {
    let (mut cx, mut server) = listed();
    cx.simulate_click("chat-u8");
    server.pump(&mut cx);
    let (id, _) = server.take::<tl::functions::messages::GetHistory>();
    cx.simulate_click("back");
    server.reply(&mut cx, id, history());
    assert!(cx.find("history").is_none());
    assert!(cx.find("chat-u8").is_some());
}

#[test]
fn a_chat_can_be_opened_in_the_touch_layout() {
    let (mut cx, mut server) = opened();
    cx.simulate_touch(true);
    cx.simulate_resize(360., 780.);
    server.pump(&mut cx);
    assert!(cx.has_text("Hello from Bob"));
    assert!(cx.find("back").is_some());
}

fn signed_in_with_one_unread_from_bob() -> (
    view::testing::TestAppContext,
    Server,
    view::Entity<crate::Telegram>,
) {
    let mut cx = Server::context();
    let mut server = Server::default();
    let entity = server.open(&mut cx);
    login::sign_in(&mut cx, &mut server);
    let (id, _) = server.take::<tl::functions::messages::GetDialogs>();
    let mut unread = dialog(peer(8), 10);
    if let tl::enums::Dialog::Dialog(dialog) = &mut unread {
        dialog.unread_count = 1;
    }
    server.reply(
        &mut cx,
        id,
        tl::types::messages::Dialogs {
            dialogs: vec![unread],
            messages: vec![],
            chats: vec![],
            users: vec![login::user(8, "Bob", 88)],
        }
        .boxed(),
    );
    (cx, server, entity)
}

fn open_bob_and_take_its_mark_read(
    cx: &mut view::testing::TestAppContext,
    server: &mut Server,
) -> i64 {
    cx.simulate_click("chat-u8");
    server.pump(cx);
    let (id, _) = server.take::<tl::functions::messages::GetHistory>();
    server.reply(cx, id, history());
    let (id, request) = server.take::<tl::functions::messages::ReadHistory>();
    assert_eq!(request.max_id, 10);
    id
}

fn bob_read_state(
    cx: &mut view::testing::TestAppContext,
    entity: &view::Entity<crate::Telegram>,
) -> (i32, i32) {
    cx.update(entity, |view, _, _| {
        let bob = view
            .chats
            .dialogs
            .iter()
            .find(|dialog| dialog.peer == crate::chats::Peer::User(8))
            .unwrap();
        (bob.state.read_inbox, bob.state.unread)
    })
}

fn refused() -> Vec<u8> {
    tl::types::RpcError {
        error_code: 400,
        error_message: "READ_FAILED".into(),
    }
    .boxed()
}

#[test]
fn a_refused_mark_read_brings_the_unread_count_back_and_reopening_the_chat_retries_it() {
    let (mut cx, mut server, entity) = signed_in_with_one_unread_from_bob();
    let id = open_bob_and_take_its_mark_read(&mut cx, &mut server);
    server.reply(&mut cx, id, refused());
    assert!(cx.has_text(words::READ_REFUSED), "{:?}", cx.texts());
    assert_eq!(bob_read_state(&mut cx, &entity), (0, 1));
    cx.simulate_click("back");
    assert!(cx.has_text("1"), "{:?}", cx.texts());
    open_bob_and_take_its_mark_read(&mut cx, &mut server);
}

fn bob_writes_and_take_its_mark_read(
    cx: &mut view::testing::TestAppContext,
    server: &mut Server,
    id: i32,
) -> i64 {
    bob_writes_at(cx, server, id, id)
}

fn bob_writes_at(
    cx: &mut view::testing::TestAppContext,
    server: &mut Server,
    id: i32,
    pts: i32,
) -> i64 {
    server.send(
        cx,
        tl::types::UpdateShort {
            update: tl::enums::Update::NewMessage(tl::types::UpdateNewMessage {
                message: message(id, peer(7), peer(8), server::UNIX as i32, "Are you there?"),
                pts,
                pts_count: 1,
            }),
            date: server::UNIX as i32,
        }
        .boxed(),
    );
    server.pump(cx);
    let (read, request) = server.take::<tl::functions::messages::ReadHistory>();
    assert_eq!(request.max_id, id);
    read
}

/// One step of an overlapping-read trace after Bob's chat is opened and its first mark-read (max id 10) sent.
#[derive(Clone, Copy, Debug)]
enum Step {
    /// Bob sends this message id; the open chat sends a mark-read up to it.
    Writes(i32),
    /// Telegram answers the mark-read at this index (0 = the one sent on opening), accepting it or not.
    Answers(usize, bool),
}

#[test]
fn overlapping_mark_reads_settle_to_what_telegram_accepted_in_any_reply_order() {
    use Step::*;
    let mut traces = vec![
        vec![
            Writes(11),
            Answers(1, true),
            Writes(12),
            Answers(0, false),
            Answers(2, false),
        ],
        vec![
            Writes(11),
            Writes(12),
            Answers(1, true),
            Answers(0, false),
            Answers(2, false),
        ],
        vec![
            Writes(11),
            Writes(12),
            Answers(0, false),
            Answers(1, true),
            Answers(2, false),
        ],
        vec![
            Writes(11),
            Writes(12),
            Answers(2, true),
            Answers(0, false),
            Answers(1, false),
        ],
    ];
    for older_answered_first in [true, false] {
        for (older_accepted, newer_accepted) in
            [(false, false), (false, true), (true, false), (true, true)]
        {
            let older = Answers(0, older_accepted);
            let newer = Answers(1, newer_accepted);
            traces.push(match older_answered_first {
                true => vec![Writes(11), older, newer],
                false => vec![Writes(11), newer, older],
            });
        }
    }
    for trace in traces {
        let (mut cx, mut server, entity) = signed_in_with_one_unread_from_bob();
        let mut reads = vec![(10, open_bob_and_take_its_mark_read(&mut cx, &mut server))];
        let mut accepted_marks = vec![];
        let mut pts = 10;
        for step in &trace {
            match *step {
                Writes(id) => {
                    pts += 1;
                    reads.push((id, bob_writes_at(&mut cx, &mut server, id, pts)));
                }
                Answers(read, true) => {
                    pts += 1;
                    accepted_marks.push(reads[read].0);
                    server.reply(&mut cx, reads[read].1, telegram_took_one_change_at(pts));
                }
                Answers(read, false) => server.reply(&mut cx, reads[read].1, refused()),
            }
        }
        let read_inbox = accepted_marks.into_iter().max().unwrap_or(0);
        let unread = reads.iter().filter(|(id, _)| *id > read_inbox).count() as i32;
        assert_eq!(
            bob_read_state(&mut cx, &entity),
            (read_inbox, unread),
            "{trace:?}"
        );
        assert!(
            server
                .find::<tl::functions::updates::GetDifference>()
                .is_none(),
            "{trace:?}"
        );
    }
}

fn telegram_took_one_change_at(pts: i32) -> Vec<u8> {
    tl::types::messages::AffectedMessages { pts, pts_count: 1 }.boxed()
}

fn bob_was_read_up_to(max_id: i32, still_unread_count: i32, pts: i32) -> tl::enums::Update {
    tl::enums::Update::ReadHistoryInbox(tl::types::UpdateReadHistoryInbox {
        folder_id: None,
        peer: peer(8),
        top_msg_id: None,
        max_id,
        still_unread_count,
        pts,
        pts_count: 1,
    })
}

#[test]
fn an_accepted_mark_read_outranks_the_older_read_state_telegram_reported_while_it_was_pending() {
    let (mut cx, mut server, entity) = signed_in_with_one_unread_from_bob();
    let id = open_bob_and_take_its_mark_read(&mut cx, &mut server);
    server.send(
        &mut cx,
        tl::types::UpdateShort {
            update: bob_was_read_up_to(5, 1, 11),
            date: server::UNIX as i32,
        }
        .boxed(),
    );
    server.pump(&mut cx);
    assert_eq!(bob_read_state(&mut cx, &entity), (10, 0));
    server.reply(&mut cx, id, telegram_took_one_change_at(12));
    assert_eq!(bob_read_state(&mut cx, &entity), (10, 0));
    assert!(
        server
            .find::<tl::functions::updates::GetDifference>()
            .is_none()
    );
}

#[test]
fn a_read_state_older_than_an_accepted_mark_read_does_not_bring_its_count_back() {
    let (mut cx, mut server, entity) = signed_in_with_one_unread_from_bob();
    let id = open_bob_and_take_its_mark_read(&mut cx, &mut server);
    server.reply(&mut cx, id, telegram_took_one_change_at(12));
    let (id, request) = server.take::<tl::functions::updates::GetDifference>();
    assert_eq!(request.pts, 10);
    server.reply(
        &mut cx,
        id,
        tl::types::updates::Difference {
            new_messages: vec![],
            new_encrypted_messages: vec![],
            other_updates: vec![bob_was_read_up_to(5, 1, 11)],
            chats: vec![],
            users: vec![],
            state: state(12, 1),
        }
        .boxed(),
    );
    assert_eq!(bob_read_state(&mut cx, &entity), (10, 0));
}

#[test]
fn a_mark_read_refused_after_telegram_reported_the_chats_read_state_keeps_telegrams_numbers() {
    let (mut cx, mut server, entity) = signed_in_with_one_unread_from_bob();
    let id = open_bob_and_take_its_mark_read(&mut cx, &mut server);
    server.send(
        &mut cx,
        tl::types::UpdateShort {
            update: bob_was_read_up_to(5, 1, 11),
            date: server::UNIX as i32,
        }
        .boxed(),
    );
    server.pump(&mut cx);
    server.reply(&mut cx, id, refused());
    assert_eq!(bob_read_state(&mut cx, &entity), (5, 1));
}

#[test]
fn an_older_read_state_reported_between_two_pending_mark_reads_settles_in_any_reply_order() {
    for older_answered_first in [true, false] {
        for (older_accepted, newer_accepted) in
            [(false, false), (false, true), (true, false), (true, true)]
        {
            let (mut cx, mut server, entity) = signed_in_with_one_unread_from_bob();
            let older = open_bob_and_take_its_mark_read(&mut cx, &mut server);
            let newer = bob_writes_and_take_its_mark_read(&mut cx, &mut server, 11);
            server.send(
                &mut cx,
                tl::types::UpdateShort {
                    update: bob_was_read_up_to(5, 2, 12),
                    date: server::UNIX as i32,
                }
                .boxed(),
            );
            server.pump(&mut cx);
            let answers = match older_answered_first {
                true => [(older, older_accepted, 10), (newer, newer_accepted, 11)],
                false => [(newer, newer_accepted, 11), (older, older_accepted, 10)],
            };
            let mut pts = 12;
            let mut read_inbox = 5;
            for (id, accepted, mark) in answers {
                if accepted {
                    pts += 1;
                    read_inbox = read_inbox.max(mark);
                    server.reply(&mut cx, id, telegram_took_one_change_at(pts));
                } else {
                    server.reply(&mut cx, id, refused());
                }
            }
            let unread = [10, 11].iter().filter(|id| **id > read_inbox).count() as i32;
            assert_eq!(
                bob_read_state(&mut cx, &entity),
                (read_inbox, unread),
                "older answered first {older_answered_first}, accepted {older_accepted}/{newer_accepted}"
            );
        }
    }
}

pub(super) fn history_commands(cx: &view::testing::TestAppContext) -> Vec<view::wire::ListCommand> {
    fn named<'a>(node: &'a view::wire::Node, name: &str) -> Option<&'a view::wire::Node> {
        if let view::wire::Node::List {
            id: view::wire::ElementIdWire::Name(id),
            ..
        } = node
            && id == name
        {
            return Some(node);
        }
        node.children().iter().find_map(|child| named(child, name))
    }
    match named(cx.root(), "history") {
        Some(view::wire::Node::List { commands, .. }) => commands.clone(),
        _ => panic!("no history list"),
    }
}

#[test]
fn a_photo_opens_whole_and_back_the_backdrop_or_its_close_button_shuts_it() {
    let (mut cx, mut server) = listed();
    cx.simulate_click("chat-u8");
    server.pump(&mut cx);
    let (id, _) = server.take::<tl::functions::messages::GetHistory>();
    let mut photo = message(11, peer(8), peer(8), server::UNIX as i32, "");
    if let tl::enums::Message::Message(message) = &mut photo {
        message.media = Some(tl::enums::MessageMedia::Photo(
            tl::types::MessageMediaPhoto {
                spoiler: false,
                live_photo: false,
                photo: Some(tl::enums::Photo::Photo(tl::types::Photo {
                    has_stickers: false,
                    id: 5,
                    access_hash: 55,
                    file_reference: vec![],
                    date: server::UNIX as i32,
                    sizes: vec![tl::enums::PhotoSize::Size(tl::types::PhotoSize {
                        r#type: "x".into(),
                        w: 800,
                        h: 600,
                        size: 1000,
                    })],
                    video_sizes: None,
                    dc_id: 2,
                })),
                ttl_seconds: None,
                video: None,
            },
        ));
    }
    let history = tl::types::messages::Messages {
        messages: vec![photo],
        topics: vec![],
        chats: vec![],
        users: vec![],
    };
    server.reply(&mut cx, id, history.boxed());
    assert!(cx.find("photo-whole").is_none());
    cx.simulate_click("photo-11");
    assert!(cx.find("photo-whole").is_some(), "{:?}", cx.texts());
    cx.simulate_back();
    assert!(cx.find("photo-whole").is_none());
    assert!(
        cx.find("photo-11").is_some(),
        "Back shuts the photo, not the chat"
    );
    cx.simulate_click("photo-11");
    cx.simulate_dismiss("photo-overlay");
    assert!(cx.find("photo-whole").is_none());
    cx.simulate_click("photo-11");
    cx.simulate_click("photo-whole/close");
    assert!(cx.find("photo-whole").is_none());
    assert!(cx.find("photo-11").is_some());
}
