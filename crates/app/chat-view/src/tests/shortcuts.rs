//! E and Delete on a message the reader wrote: under the pointer, or where the keys are.
use super::*;

fn menu_of(view: &Entity<Chat>) -> Option<(u64, Mode)> {
    view.read(|chat| chat.menu.as_ref().map(|menu| (menu.seq, menu.mode)))
}

fn pointing_at(cx: &mut TestAppContext, row: &str) {
    cx.simulate_focus("chat-message-list");
    cx.simulate_hover(row, true);
    cx.run_until_parked();
}

#[test]
fn e_edits_the_readers_message_under_the_pointer() {
    let (mut cx, view) = opened();
    pointing_at(&mut cx, "chat-message-m1-row");
    let keys = cx.interactivity("chat-message-list").consumes_keys.clone();
    assert!(keys.iter().any(|key| key.as_ref() == "e"), "{keys:?}");
    cx.simulate_key_down("chat-message-list", "e");
    cx.run_until_parked();
    assert_eq!(menu_of(&view), Some((1, Mode::Editing)));
    assert!(view.read(|chat| chat.editing().is_some()));
}

#[test]
fn delete_asks_before_it_deletes_the_readers_message() {
    let (mut cx, view) = opened();
    pointing_at(&mut cx, "chat-message-m1-row");
    cx.simulate_key_down("chat-message-list", "backspace");
    cx.run_until_parked();
    assert_eq!(menu_of(&view), Some((1, Mode::Delete)));
    assert!(cx.has_text("Delete this message?"));
    cx.simulate_click("chat-menu-confirm-delete");
    cx.run_until_parked();
    assert!(
        cx.host()
            .requests::<Submit<::chat::Chat>>()
            .iter()
            .any(|op| matches!(op, Op::DeleteMessage { seq: 1, .. }))
    );
}

#[test]
fn the_keys_leave_someone_elses_message_alone() {
    let (mut cx, view) = opened();
    pointing_at(&mut cx, "chat-message-m2-row");
    assert!(
        cx.interactivity("chat-message-list")
            .consumes_keys
            .is_empty()
    );
    cx.simulate_key_down("chat-message-list", "e");
    cx.simulate_key_down("chat-message-list", "delete");
    cx.run_until_parked();
    assert_eq!(menu_of(&view), None);
}

#[test]
fn without_the_pointer_the_keys_act_on_the_message_they_are_on() {
    let (mut cx, view) = opened();
    cx.simulate_focus("chat-message-list");
    cx.simulate_key_down("chat-message-list", "up");
    cx.run_until_parked();
    cx.simulate_key_down("chat-message-list", "delete");
    cx.run_until_parked();
    assert_eq!(menu_of(&view), Some((1, Mode::Delete)));
}

#[test]
fn with_the_room_list_holding_the_keys_e_edits_the_message_under_the_pointer() {
    let (mut cx, view) = opened();
    cx.simulate_hover("chat-message-m1-row", true);
    cx.run_until_parked();
    cx.simulate_key_down("chat-sidebar-rooms-list", "e");
    cx.run_until_parked();
    assert_eq!(menu_of(&view), Some((1, Mode::Editing)));
}

#[test]
fn a_modified_e_is_not_the_edit_key() {
    let (mut cx, view) = opened();
    pointing_at(&mut cx, "chat-message-m1-row");
    cx.simulate_key_down("chat-message-list", "cmd-e");
    cx.run_until_parked();
    assert_eq!(menu_of(&view), None);
}
