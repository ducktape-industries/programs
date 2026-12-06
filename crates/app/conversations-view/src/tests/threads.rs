//! Reply in thread is offered only where the place's program takes thread replies, as its
//! switches say: a program that turned threads off (quickchat) offers none.
use super::*;
use conversations::Switch;

fn a_whole_page(talk: Talk) -> (TestAppContext, Entity<Conversation>) {
    let (mut cx, view, _) = open_on(talk, |_| {});
    let route = conversations::link::path(&Address::of(a_page()), None).join("/");
    cx.host().stream::<HostRoute>().send(route);
    cx.run_until_parked();
    (cx, view)
}

#[test]
fn a_program_with_threads_on_offers_reply_in_thread() {
    let (_cx, view) = a_whole_page(Talk::new());
    view.read(|chat| assert!(chat.offered(Pane::Timeline, 1).thread));
}

#[test]
fn a_program_that_turned_threads_off_offers_no_reply_in_thread() {
    let talk = Talk::new();
    talk.switches.borrow_mut().push((Switch::Threads, false));
    let (cx, view) = a_whole_page(talk);
    view.read(|chat| assert!(!chat.offered(Pane::Timeline, 1).thread));
    assert!(cx.find("chat-menu-reply").is_none());
}
