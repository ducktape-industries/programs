//! Who may write where the conversation's program says: a closed one and a sealed one draw why in
//! place of the composer, and a room only chat could seal takes posts.
use super::*;
use conversations::{Posting, Readers};

fn with_access(access: Access) -> TestAppContext {
    let talk = Talk::new();
    *talk.access.borrow_mut() = Some(access);
    let (cx, _view, _) = open_on(talk, |_| {});
    cx
}

#[test]
fn an_open_conversation_offers_its_composer() {
    let (cx, _view, _) = opened();
    assert!(cx.find("chat-room-write-refusal").is_none());
    assert!(cx.find("chat-room-compose").is_some());
}

#[test]
fn a_closed_conversation_says_it_takes_no_new_messages() {
    let cx = with_access(Access {
        posting: Posting::Closed,
        ..Access::OPEN
    });
    assert!(cx.find("chat-room-write-refusal").is_some());
    assert!(cx.has_text(words::gate(crate::session::Gate::Closed)));
}

#[test]
fn a_conversation_conversations_seals_is_not_written_here() {
    let talk = Talk::new();
    talk.sealing.borrow_mut().push(at().resource);
    let (cx, _view, _) = open_on(talk, |_| {});
    assert!(cx.has_text(words::gate(crate::session::Gate::Sealed)));
}

#[test]
fn a_room_chat_could_seal_but_has_not_takes_posts() {
    let cx = with_access(Access {
        group: Some(vec![7, 8]),
        readers: Readers::Peers(vec![7, 8]),
        ..Access::OPEN
    });
    assert!(cx.find("chat-room-write-refusal").is_none());
    assert!(cx.find("chat-room-compose").is_some());
}
