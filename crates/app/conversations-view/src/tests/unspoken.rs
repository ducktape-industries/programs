//! A room nobody has spoken in: a scene stands in its pane until someone does, and in no page of
//! another's.
use super::*;
use crate::words;

const SCENE: &str = "chat-unspoken";

fn silent(touch: bool, access: Access) -> (TestAppContext, Talk) {
    let talk = Talk::new();
    talk.rows.borrow_mut().clear();
    *talk.access.borrow_mut() = Some(access);
    let (mut cx, _, talk) = open_on(talk, |_| {});
    cx.simulate_touch(touch);
    cx.run_until_parked();
    (cx, talk)
}

#[test]
fn a_room_nobody_spoke_in_shows_a_scene_until_a_message_comes() {
    for touch in [false, true] {
        let (mut cx, talk) = silent(touch, Access::OPEN);
        assert!(cx.find(SCENE).is_some(), "{:?}", cx.texts());
        assert!(cx.has_text(&words::NO_MESSAGES));
        assert!(cx.has_text(&words::SAY_THE_FIRST_THING));
        talk.rows.borrow_mut().extend(rows());
        moved(&mut cx);
        assert!(cx.has_text("a third"), "{:?}", cx.texts());
        assert!(cx.find(SCENE).is_none());
    }
}

#[test]
fn someone_who_may_not_speak_is_not_asked_to() {
    let closed = Access {
        posting: conversations::Posting::Closed,
        ..Access::OPEN
    };
    let (cx, _) = silent(false, closed);
    assert!(cx.has_text(&words::NOTHING_SAID), "{:?}", cx.texts());
    assert!(!cx.has_text(&words::SAY_THE_FIRST_THING));
}

#[test]
fn a_silent_conversation_in_anothers_page_shows_no_scene() {
    let (mut cx, _) = silent(false, Access::OPEN);
    super::frame::framed_whole(&mut cx);
    assert!(cx.find(SCENE).is_none(), "{:?}", cx.texts());
}
