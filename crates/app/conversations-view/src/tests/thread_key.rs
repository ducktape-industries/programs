//! Opening a thread from the keyboard, from the empty field up to a message and into its reply.
use super::arriving::{draft_key, general};
use super::frame::{framed, thread_opened_by};
use super::threads::a_whole_page;
use super::writing::opened_at;
use super::*;
use conversations::frame::ThreadOpened;
use view::wire::{Edge, Node};

const LIST: &str = "chat-message-list";

fn focused(cx: &TestAppContext) -> Option<&str> {
    cx.focused().and_then(Node::key)
}

fn up_leaves(cx: &TestAppContext, field: &str) -> bool {
    let Node::Field { edge_claims, .. } = cx.node(field) else {
        panic!("not a composer")
    };
    edge_claims
        .iter()
        .any(|edge| edge.edge == Edge::Start && edge.claim == crate::shortcuts::up())
}

#[test]
fn up_leaves_an_empty_room_field_and_the_next_arrow_picks_whose_thread_to_write_in() {
    let room = general();
    let (mut cx, _view, _) = opened_at(&room);
    let post = format!("{}/editor", draft_key(&room));
    cx.simulate_focus(&post);
    assert!(up_leaves(&cx, &post));
    cx.simulate_field_key(&post, "up");
    cx.run_until_parked();
    assert_eq!(focused(&cx), Some(LIST));
    cx.simulate_key_down(LIST, "up");
    cx.run_until_parked();
    cx.simulate_key_down(LIST, "t");
    cx.run_until_parked();
    let reply = format!("{}/2/editor", draft_key(&room));
    assert_eq!(focused(&cx), Some(reply.as_str()));
    assert!(!up_leaves(&cx, &reply));
    cx.simulate_input(&reply, "t");
    cx.run_until_parked();
    cx.simulate_focus(LIST);
    cx.simulate_key_down(LIST, "t");
    cx.run_until_parked();
    assert_eq!(focused(&cx), Some(reply.as_str()));
    assert_eq!(cx.field_text(&reply).as_deref(), Some("t"));
}

#[test]
fn pointing_does_not_take_letters_or_arrows_from_the_writer() {
    let (mut cx, _view) = a_whole_page(Talk::new());
    let post = format!("draft-{}/editor", Address::of(a_page()).place_key());
    cx.simulate_focus(&post);
    cx.simulate_hover("chat-message-m2-row", true);
    cx.simulate_input(&post, "two\nlines");
    cx.run_until_parked();
    assert!(!up_leaves(&cx, &post));
    cx.simulate_field_key(&post, "up");
    cx.run_until_parked();
    assert_eq!(focused(&cx), Some(post.as_str()));
    cx.simulate_focus(LIST);
    cx.simulate_key_down(LIST, "t");
    cx.run_until_parked();
    let reply = format!("draft-{}/2/editor", Address::of(a_page()).place_key());
    assert_eq!(focused(&cx), Some(reply.as_str()));
    assert_eq!(cx.field_text(&post).as_deref(), Some("two\nlines"));
}

#[test]
fn the_key_the_menu_shows_is_the_key_the_list_hears() {
    let (mut cx, _view) = a_whole_page(Talk::new());
    for (keys, label) in [(&["t"][..], Some("T")), (&["j"], Some("J")), (&[], None)] {
        cx.simulate_shortcut(crate::shortcuts::THREAD, keys);
        cx.simulate_focus(LIST);
        cx.simulate_key_down(LIST, "shift-f10");
        cx.run_until_parked();
        let reply = &cx.interactivity("chat-menu-reply").aria;
        assert_eq!(reply.keyshortcuts.as_deref(), label);
        for name in ["T", "J"] {
            assert_eq!(cx.has_text(name), label == Some(name), "{:?}", cx.texts());
        }
        cx.simulate_dismiss("chat-menu-overlay");
        cx.run_until_parked();
    }
    cx.simulate_shortcut(crate::shortcuts::THREAD, &["j"]);
    cx.simulate_focus(LIST);
    cx.simulate_key_down(LIST, "t");
    cx.run_until_parked();
    assert_eq!(focused(&cx), Some(LIST));
    cx.simulate_key_down(LIST, "j");
    cx.run_until_parked();
    let reply = format!("draft-{}/3/editor", Address::of(a_page()).place_key());
    assert_eq!(focused(&cx), Some(reply.as_str()));
}

#[test]
fn a_phone_hears_the_key_on_the_focused_message() {
    let (mut cx, _view) = a_whole_page(Talk::new());
    super::below::framed(&mut cx, true);
    let row = "chat-message-m2-row";
    cx.simulate_focus(row);
    cx.simulate_key_down(row, "t");
    cx.run_until_parked();
    let reply = format!("draft-{}/2/editor", Address::of(a_page()).place_key());
    assert_eq!(focused(&cx), Some(reply.as_str()));
}

#[test]
fn a_reply_also_posted_to_the_room_asks_for_its_own_thread_at_that_reply() {
    let (mut cx, _view) = super::shared_replies::a_page_showing_the_shared_reply(3, false, |_| {});
    let asked = thread_opened_by(&mut cx, ThreadOpened::Opened);
    framed(&mut cx, None, true);
    cx.simulate_focus(LIST);
    cx.simulate_key_down(LIST, "t");
    cx.run_until_parked();
    let asked = asked.borrow();
    assert_eq!(asked.len(), 1);
    let open = &asked[0];
    assert_eq!((open.root, open.seq, open.reply), (2, Some(5), true));
}

#[test]
fn the_key_offers_no_thread_where_the_button_offers_none() {
    let talk = Talk::new();
    talk.switches
        .borrow_mut()
        .push((conversations::Switch::Threads, false));
    let (page, page_view) = a_whole_page(talk);
    let (block, block_view, _) = opened();
    for (mut cx, _view) in [(page, page_view), (block, block_view)] {
        let asked = thread_opened_by(&mut cx, ThreadOpened::Opened);
        framed(&mut cx, None, true);
        assert!(cx.find("chat-message-m3-thread").is_none());
        cx.simulate_focus(LIST);
        cx.simulate_key_down(LIST, "t");
        cx.run_until_parked();
        assert!(asked.borrow().is_empty());
        assert_eq!(focused(&cx), Some(LIST));
    }
}
