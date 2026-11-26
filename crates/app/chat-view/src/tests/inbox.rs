//! The Inbox heads Chat's room list: it opens in the room's place, a room picked closes it, and a
//! message opened from it opens its room.
use super::*;

#[test]
fn the_inbox_row_opens_the_inbox_in_the_homes_place_and_back_closes_it() {
    let (mut cx, view) = opened();
    home(&mut cx, &view);
    cx.simulate_click("chat-sidebar-inbox");
    cx.run_until_parked();
    view.read(|chat| assert!(chat.inbox_open && chat.room.is_none()));
    assert!(cx.find("chat-inbox").is_some(), "{:?}", cx.texts());
    assert!(cx.has_text("Waiting on you"), "{:?}", cx.texts());
    cx.simulate_click("desk-waiting-back");
    cx.run_until_parked();
    view.read(|chat| assert!(!chat.inbox_open));
    cx.simulate_click("chat-sidebar-channel-general");
    cx.run_until_parked();
    view.read(|chat| {
        assert!(!chat.inbox_open);
        assert_eq!(
            chat.room.as_ref().map(|room| room.id.as_str()),
            Some("general")
        );
    });
    assert!(cx.find("chat-inbox").is_none());
}

#[test]
fn a_message_opened_from_the_inbox_opens_its_room_at_it() {
    let (mut cx, view) = opened();
    home(&mut cx, &view);
    cx.simulate_click("chat-sidebar-inbox");
    cx.run_until_parked();
    let inbox = view
        .read(|chat| chat.inbox.clone())
        .expect("the inbox is seated");
    cx.update(&inbox, |inbox, _, cx| inbox.open_in_chat("general", 2, cx));
    cx.run_until_parked();
    view.read(|chat| {
        assert!(!chat.inbox_open);
        assert_eq!(
            chat.room.as_ref().map(|room| room.id.as_str()),
            Some("general")
        );
    });
    assert!(cx.find("chat-inbox").is_none());
}

#[test]
fn the_phone_stacks_the_inbox_over_the_rooms_and_back_closes_it() {
    let (mut cx, view) = opened();
    cx.update(&view, |chat, _, cx| {
        chat.open_inbox(cx);
        assert_eq!(*chat.pages().top(), Page::Inbox);
        chat.back();
        assert!(!chat.inbox_open);
        assert_eq!(*chat.pages().top(), Page::Rooms);
    });
}

#[test]
fn the_inbox_list_width_lives_on_chat_and_survives_a_snapshot() {
    let (mut cx, view) = opened();
    let inbox = view
        .read(|chat| chat.inbox.clone())
        .expect("the inbox is seated");
    cx.update(&inbox, |inbox, _, cx| {
        inbox.drag_side(60.);
        cx.notify();
    });
    cx.run_until_parked();
    view.read(|chat| assert_eq!(chat.inbox_side, Some(360.)));
    let kept = view.read(|chat| serde_json::to_value(chat).unwrap());
    let kept: Chat = serde_json::from_value(kept).unwrap();
    assert_eq!(kept.inbox_side, Some(360.));
}
