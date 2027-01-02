//! A message deleted while its list holds it leaves the messages at once. Its place alone stays in
//! the list, to close behind it, and nothing that reads the messages meets it.
use super::*;
use view::methods::ClipboardWrite;

fn deletes(cx: &mut TestAppContext, talk: &Talk, at: usize) {
    talk.rows.borrow_mut()[at].deleted = true;
    moved(cx);
}

#[test]
fn the_arrows_pass_the_place_of_a_deleted_message_by() {
    let (mut cx, view, talk) = opened();
    deletes(&mut cx, &talk, 2);
    assert!(cx.find("chat-message-m3-place").is_some());
    cx.simulate_focus("chat-message-list");
    cx.simulate_key_down("chat-message-list", "up");
    cx.run_until_parked();
    view.read(|chat| assert_eq!(chat.cursor(Pane::Timeline).id.as_deref(), Some("m1")));
}

#[test]
fn a_copied_range_holds_the_messages_that_stand() {
    let (mut cx, _view, talk) = opened();
    deletes(&mut cx, &talk, 1);
    cx.simulate_clicks("chat-message-m1", 1);
    let shift = view::Modifiers {
        shift: true,
        ..Default::default()
    };
    cx.simulate_click_with("chat-message-m3", shift);
    cx.run_until_parked();
    assert!(cx.has_text("2 messages selected"), "{:?}", cx.texts());
    cx.simulate_click("chat-selection-copy");
    let copied = cx.host().requests::<ClipboardWrite>();
    let copied = copied.last().expect("the range is copied");
    assert_eq!(copied.lines().count(), 2, "{copied}");
    assert!(!copied.contains("deleted"), "{copied}");
}

#[test]
fn a_programs_posts_fold_together_once_what_stood_between_them_is_deleted() {
    let talk = Talk::new();
    *talk.rows.borrow_mut() = vec![row(1, 9, "one"), row(2, 8, "between"), row(3, 9, "two")];
    let (mut cx, _view, talk) = open_on(talk, |cx| {
        let mut program = person(9, "forge");
        program.control = identity::Control::System {
            program: "forge".into(),
        };
        roster(cx, vec![person(7, "eddy"), person(8, "ada"), program]);
    });
    assert!(cx.find("chat-burst-m1").is_none());
    deletes(&mut cx, &talk, 1);
    assert!(cx.find("chat-burst-m1").is_some(), "{:?}", cx.texts());
    let folded = &cx.interactivity("chat-message-m1").aria;
    let heard = folded.label.as_ref().map(ToString::to_string);
    let heard = heard.expect("the folded row says what it holds");
    assert!(heard.ends_with("2 messages"), "{heard}");
    assert_eq!(folded.expanded, Some(false));
    assert!(cx.find("chat-message-m2-place").is_some());
}

fn run_of_two() -> (TestAppContext, Entity<Conversation>, Talk) {
    let talk = Talk::new();
    *talk.rows.borrow_mut() = vec![row(1, 8, "one"), row(2, 8, "two"), row(3, 7, "a third")];
    open_on(talk, |_| {})
}

#[test]
fn the_message_under_a_deleted_one_keeps_the_head_it_had() {
    let (mut cx, _view, talk) = opened();
    assert!(cx.find("chat-message-m3-avatar").is_some());
    deletes(&mut cx, &talk, 1);
    assert!(cx.find("chat-message-m2-place").is_some());
    assert!(cx.find("chat-message-m3-avatar").is_some());
    assert!(cx.find("chat-message-m3-head-taken").is_none());
}

#[test]
fn what_a_message_takes_over_from_a_deleted_one_opens_as_its_place_closes() {
    let (mut cx, _view, talk) = run_of_two();
    assert!(cx.find("chat-message-m2-avatar").is_none());
    let taken = ["face", "head", "day"].map(|part| format!("chat-message-m2-{part}-taken"));
    deletes(&mut cx, &talk, 0);
    let closes = cx.interactivity("chat-message-m1-place").motion.clone();
    let closes = closes.expect("the place closes").height;
    for part in &taken {
        let opens = cx.interactivity(part).motion.clone().expect("it opens");
        assert_eq!(opens.height, closes, "{part}");
        assert!(opens.enter.expect("it fades in").joining, "{part}");
    }
    talk.rows.borrow_mut().push(row(4, 7, "a fourth"));
    moved(&mut cx);
    for part in &taken {
        assert!(cx.find(part).is_some(), "{part} stands as it was drawn");
    }
    deletes(&mut cx, &talk, 2);
    assert!(cx.find("chat-message-m4-head-taken").is_some());
}

#[test]
fn a_phone_opens_what_a_message_takes_over_the_same_way() {
    let (mut cx, _view, talk) = run_of_two();
    cx.simulate_touch(true);
    cx.simulate_resize(390., 640.);
    cx.run_until_parked();
    deletes(&mut cx, &talk, 0);
    for part in ["face", "head", "day"] {
        let part = format!("chat-message-m2-{part}-taken");
        assert!(cx.find(&part).is_some(), "{part}");
    }
}

#[test]
fn the_card_that_asked_goes_as_its_message_is_seen_deleted() {
    for touch in [false, true] {
        let (mut cx, view, talk) = opened();
        cx.host().never::<Submit<conversations::Conversations>>();
        cx.simulate_touch(touch);
        cx.run_until_parked();
        cx.update(&view, |chat, window, cx| {
            let (mode, from) = (crate::Mode::Delete, crate::Spot::Keys);
            chat.open_menu(Pane::Timeline, 3, mode, from, window, cx);
            cx.notify();
        });
        cx.run_until_parked();
        cx.simulate_slide_to(crate::CONFIRM_DELETE);
        cx.run_until_parked();
        let stands = |cx: &TestAppContext| cx.has_text(&crate::words::DELETING);
        assert!(stands(&cx), "{:?}", cx.texts());
        deletes(&mut cx, &talk, 0);
        assert!(stands(&cx), "another message went: {:?}", cx.texts());
        deletes(&mut cx, &talk, 2);
        assert!(!stands(&cx), "{:?}", cx.texts());
    }
}

#[test]
fn an_answered_message_edited_and_then_deleted_says_it_was_deleted_alone() {
    for touch in [false, true] {
        let talk = Talk::new();
        talk.rows.borrow_mut()[1].rev = 1;
        talk.replies.borrow_mut().push(MsgRow {
            thread: Some(2),
            ..row(4, 8, "its answer")
        });
        let (mut cx, _view, talk) = open_on(talk, |_| {});
        cx.simulate_touch(touch);
        cx.run_until_parked();
        assert!(cx.has_text(&crate::words::EDITED), "{:?}", cx.texts());
        deletes(&mut cx, &talk, 1);
        assert!(
            cx.has_text(&crate::words::MESSAGE_DELETED),
            "{:?}",
            cx.texts()
        );
        assert!(!cx.has_text(&crate::words::EDITED), "{:?}", cx.texts());
    }
}
