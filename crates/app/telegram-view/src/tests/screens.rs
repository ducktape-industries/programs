//! The Telegram view's screens for the design canvas: signing in, two chats with unread counts,
//! a chat with a run, a message of mine and an unread line, a forum's topics and an open topic.
use super::server::Boxed;
use super::*;
use crate::auth::decode;
use grammers_tl_types::{self as tl, Identifiable, Serializable};
use view::testing::{Screen, TestAppContext, export_screens};

const ME: i64 = 7;

fn said(id: i32, with: i64, out: bool, date: i32, text: &str) -> tl::enums::Message {
    let mut bytes = tl::types::Message::CONSTRUCTOR_ID.to_le_bytes().to_vec();
    let flags: u32 = (1 << 8) | if out { 1 << 1 } else { 0 };
    Serializable::serialize(&flags, &mut bytes);
    Serializable::serialize(&0u32, &mut bytes);
    Serializable::serialize(&id, &mut bytes);
    Serializable::serialize(&chats::peer(if out { ME } else { with }), &mut bytes);
    Serializable::serialize(&chats::peer(with), &mut bytes);
    Serializable::serialize(&date, &mut bytes);
    Serializable::serialize(&text.to_owned(), &mut bytes);
    decode(&bytes).unwrap()
}

fn dialog(with: i64, top: i32, read: i32, unread: i32, mentions: i32) -> tl::enums::Dialog {
    match chats::dialog(chats::peer(with), top) {
        tl::enums::Dialog::Dialog(mut dialog) => {
            dialog.read_inbox_max_id = read;
            dialog.unread_count = unread;
            dialog.unread_mentions_count = mentions;
            tl::enums::Dialog::Dialog(dialog)
        }
        folder => folder,
    }
}

fn dialogs() -> Vec<u8> {
    let now = server::UNIX as i32;
    tl::types::messages::Dialogs {
        dialogs: vec![dialog(8, 13, 12, 1, 0), dialog(9, 20, 17, 3, 1)],
        messages: vec![
            said(13, 8, false, now - 60, "See you then"),
            said(20, 9, false, now - 600, "@Me are you in for Saturday?"),
        ],
        chats: vec![],
        users: vec![login::user(8, "Bob", 88), login::user(9, "Alice", 89)],
    }
    .boxed()
}

fn history() -> Vec<u8> {
    let now = server::UNIX as i32;
    tl::types::messages::Messages {
        messages: vec![
            said(13, 8, false, now - 60, "See you then"),
            said(12, 8, true, now - 120, "Sure, Monday at 2 works"),
            said(
                11,
                8,
                false,
                now - 400,
                "Friday's room is full. Monday is free all afternoon.",
            ),
            said(10, 8, false, now - 420, "Could we move it to Monday at 2?"),
        ],
        topics: vec![],
        chats: vec![],
        users: vec![],
    }
    .boxed()
}

fn open(state: &str) -> TestAppContext {
    if state == "forum" || state == "topic" {
        let (mut cx, mut server) = topics::forum_open();
        if state == "topic" {
            topics::topic_opened(&mut cx, &mut server);
        }
        return cx;
    }
    let mut cx = server::Server::context();
    let mut server = server::Server::default();
    let entity = server.open(&mut cx);
    if state == "login" {
        return cx;
    }
    login::sign_in(&mut cx, &mut server);
    let (id, _) = server.take::<tl::functions::messages::GetDialogs>();
    server.reply(&mut cx, id, dialogs());
    if state == "chats" {
        return cx;
    }
    cx.update(&entity, |view, _, cx| {
        view.cache_peers(vec![login::user(8, "Bob", 88)], vec![], cx);
        view.open_chat(crate::chats::Peer::User(8), cx);
    });
    server.pump(&mut cx);
    let (id, _) = server.take::<tl::functions::messages::GetHistory>();
    server.reply(&mut cx, id, history());
    cx
}

const fn screen(name: &'static str, state: &'static str, touch: bool) -> Screen {
    let (width, height) = if touch { (390, 844) } else { (1100, 680) };
    Screen {
        name,
        state,
        width,
        height,
        touch,
    }
}

const SCREENS: [Screen; 10] = [
    screen("desktop-login", "login", false),
    screen("desktop-chats", "chats", false),
    screen("desktop-chat", "chat", false),
    screen("desktop-forum", "forum", false),
    screen("desktop-topic", "topic", false),
    screen("phone-login", "login", true),
    screen("phone-chats", "chats", true),
    screen("phone-chat", "chat", true),
    screen("phone-forum", "forum", true),
    screen("phone-topic", "topic", true),
];

#[test]
fn export_telegram_screens() {
    export_screens(
        "TELEGRAM_SCREEN_EXPORT",
        "telegram-screens",
        &SCREENS,
        open,
        |frame| serde_json::to_vec(frame).unwrap(),
    );
}
