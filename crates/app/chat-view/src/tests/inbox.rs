//! The Inbox heads Chat's room list: it opens in the room's place and frames the page of saved
//! messages of whoever keeps what is said; a room or a message opened closes it, and Back finds it.
use super::*;
use view::methods::{HostNavigate, HostReturn, HostRoute, Navigation};

const SAVED: &str = "chat-inbox-saved";

fn at_the_rooms(touch: bool) -> (TestAppContext, Entity<Chat>) {
    match touch {
        true => super::phone::phone(),
        false => {
            let (mut cx, view) = opened();
            home(&mut cx, &view);
            (cx, view)
        }
    }
}

fn inbox_opened(touch: bool) -> (TestAppContext, Entity<Chat>) {
    let (mut cx, view) = at_the_rooms(touch);
    cx.simulate_click(match touch {
        true => "chat-rooms-inbox",
        false => "chat-sidebar-inbox",
    });
    cx.run_until_parked();
    (cx, view)
}

fn last_step(cx: &TestAppContext) -> Option<Navigation> {
    cx.host().requests::<HostNavigate>().pop()
}

fn top(cx: &mut TestAppContext, view: &Entity<Chat>) -> Page {
    cx.update(view, |chat, _, cx| *chat.pages(cx).top())
}

#[test]
fn the_inbox_frames_the_saved_page_of_whoever_keeps_what_is_said_under_chats_own_head() {
    for touch in [false, true] {
        let (cx, _view) = inbox_opened(touch);
        let wire::Node::Embed { link, given, .. } = cx.node(SAVED) else {
            panic!("the saved messages are no embed");
        };
        let path = [messaging_trait::link::SAVED];
        let saved = ducklink::mint("testnet#0a1b2c3d", TALKS, &path);
        assert_eq!(Some(link.clone()), saved);
        assert!(view::Given::of(given).titled, "chat says Inbox");
        assert!(cx.has_text("Inbox"), "{:?}", cx.texts());
    }
}

#[test]
fn back_closes_the_inbox_and_a_room_picked_shows_none_of_it() {
    for touch in [false, true] {
        let (mut cx, view) = inbox_opened(touch);
        view.read(|chat| assert!(chat.inbox_open && chat.room.is_none()));
        cx.simulate_click("chat-inbox-page-back");
        cx.run_until_parked();
        view.read(|chat| assert!(!chat.inbox_open));
        assert!(cx.find(SAVED).is_none());
        cx.simulate_click(match touch {
            true => "chat-rooms-channel-general",
            false => "chat-sidebar-channel-general",
        });
        cx.run_until_parked();
        assert_eq!(top(&mut cx, &view), Page::Room);
        assert!(cx.find(SAVED).is_none());
    }
}

fn inbox_visited(touch: bool) -> (TestAppContext, Entity<Chat>, Vec<u8>) {
    let (cx, view) = inbox_opened(touch);
    let Some(Navigation::Visit(inbox)) = last_step(&cx) else {
        panic!("the Inbox is a step from the rooms");
    };
    (cx, view, inbox)
}

#[test]
fn back_from_a_message_opened_in_the_inbox_shows_the_inbox_and_then_the_rooms() {
    for touch in [false, true] {
        let (mut cx, view, inbox) = inbox_visited(touch);
        cx.host().stream::<HostRoute>().send("general/2".to_owned());
        cx.run_until_parked();
        assert_eq!(top(&mut cx, &view), Page::Room);
        view.read(|chat| assert!(!chat.inbox_open));
        super::back::tell_landed(&mut cx, "general", 2);
        let Some(Navigation::Visit(room) | Navigation::Replace(room)) = last_step(&cx) else {
            panic!("the message is a step from the Inbox");
        };
        let rooms = Vec::new();
        for (place, leads_to) in [
            (&inbox, Page::Inbox),
            (&room, Page::Room),
            (&inbox, Page::Inbox),
            (&rooms, Page::Rooms),
            (&inbox, Page::Inbox),
        ] {
            cx.host().stream::<HostReturn>().send(place.clone());
            cx.run_until_parked();
            assert_eq!(top(&mut cx, &view), leads_to);
            assert_eq!(cx.find(SAVED).is_some(), leads_to == Page::Inbox);
            assert_eq!(last_step(&cx), Some(Navigation::Replace(place.clone())));
        }
    }
}

#[test]
fn an_inbox_closed_by_its_own_back_leaves_its_visit_to_the_rooms() {
    for (touch, swiped) in [(false, false), (true, false), (true, true)] {
        let (mut cx, view, _inbox) = inbox_visited(touch);
        match swiped {
            true => cx.simulate_back(),
            false => cx.simulate_click("chat-inbox-page-back"),
        }
        cx.run_until_parked();
        assert_eq!(top(&mut cx, &view), Page::Rooms);
        assert_eq!(last_step(&cx), Some(Navigation::Replace(Vec::new())));
    }
}
