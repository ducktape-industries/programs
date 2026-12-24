//! A message held on a phone opens where it stands, once the host has said where that is.
use super::*;

pub(super) fn held(cx: &mut TestAppContext, post: &str) {
    cx.simulate_touch(true);
    cx.simulate_resize(390., 640.);
    cx.run_until_parked();
    cx.simulate_aux_click(&format!("chat-message-{post}-row"));
    cx.run_until_parked();
}

pub(super) fn laid(cx: &mut TestAppContext) {
    cx.simulate_bounds("lifted-from", (0., 300.), (390., 60.));
    cx.simulate_bounds("chat-lifted-frame", (0., 100.), (390., 540.));
    cx.simulate_bounds("chat-lifted-corner", (0., 0.), (1., 1.));
    cx.run_until_parked();
}

#[test]
fn a_held_message_opens_where_it_stands_with_the_rest_under_more() {
    let (mut cx, view, _) = opened();
    held(&mut cx, "m3");
    assert!(cx.find("chat-lifted-card").is_none(), "nothing is laid yet");
    view.read(|chat| assert_eq!(chat.menu.as_ref().map(|menu| menu.mode), Some(Mode::Lifted)));
    laid(&mut cx);
    assert!(cx.find("chat-lifted-card").is_some());
    assert!(cx.find("chat-actions-copy").is_some());
    assert!(cx.find("chat-actions-who-can-edit").is_none());
    cx.simulate_click("chat-actions-more");
    cx.run_until_parked();
    assert!(cx.find("chat-actions-who-can-edit").is_some());
    cx.simulate_click("chat-actions-more");
    cx.run_until_parked();
    assert!(cx.find("chat-actions-who-can-edit").is_none());
}

#[test]
fn what_is_done_with_a_held_message_puts_it_back() {
    let (mut cx, view, _) = opened();
    held(&mut cx, "m3");
    laid(&mut cx);
    cx.simulate_click("chat-actions-copy");
    cx.run_until_parked();
    assert!(cx.find("chat-lifted-card").is_none());
    view.read(|chat| assert!(chat.menu.is_none()));
}
