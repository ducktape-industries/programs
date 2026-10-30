//! The Telegram view's screens for the design canvas: signing in, no chats, a chat with no
//! messages, a forum's topics and an open topic, on a desktop and a phone.
use super::*;
use grammers_tl_types as tl;
use view::testing::{Screen, TestAppContext, export_screens};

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
    let dialogs = tl::types::messages::Dialogs {
        dialogs: vec![],
        messages: vec![],
        chats: vec![],
        users: vec![],
    };
    server.reply(&mut cx, id, dialogs.boxed());
    if state == "chats" {
        return cx;
    }
    cx.update(&entity, |view, _, cx| {
        view.cache_peers(vec![login::user(8, "Bob", 88)], vec![], cx);
        view.open_chat(crate::chats::Peer::User(8), cx);
    });
    server.pump(&mut cx);
    let (id, _) = server.take::<tl::functions::messages::GetHistory>();
    let history = tl::types::messages::Messages {
        messages: vec![],
        topics: vec![],
        chats: vec![],
        users: vec![],
    };
    server.reply(&mut cx, id, history.boxed());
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
