//! Which part of the screen an input draws again, and where an answer goes that comes after the
//! question it answers was left.
use super::attachments::{elsewhere, go};
use super::*;
use view::methods::{LinkPress, Pressed};

const TIMELINE: &str = "chat-timeline";

/// What the last frame lowered, off the checks that lower what is kept.
pub(super) fn draws(cx: &mut TestAppContext, part: &str) -> bool {
    cx.memos_lowered().iter().any(|memo| memo == part)
}

fn composer() -> String {
    format!("draft-{}", place())
}

fn answers(cx: &mut TestAppContext, talk: &Talk) {
    let talk = talk.clone();
    cx.host()
        .handle::<Ask<::conversations::Conversations>>(move |query| Ok(talk.answer(query)));
    cx.host()
        .answer_held::<Ask<::conversations::Conversations>>();
    cx.run_until_parked();
}

fn with_a_reply() -> Talk {
    let talk = Talk::new();
    talk.replies.borrow_mut().push(MsgRow {
        thread: Some(2),
        ..row(4, 8, "the one reply")
    });
    talk
}

#[test]
fn a_typed_letter_draws_the_composer_and_not_the_messages() {
    let (mut cx, _view, _) = opened();
    cx.memo_checks(false);
    let editor = format!("{}/editor", composer());
    cx.simulate_input(&editor, "o");
    cx.run_until_parked();
    cx.simulate_input(&editor, "on");
    cx.run_until_parked();
    assert!(draws(&mut cx, &format!("{}/box", composer())));
    assert!(!draws(&mut cx, TIMELINE), "{:?}", cx.memos_lowered_for());
}

#[test]
fn a_thread_read_after_its_conversation_was_left_opens_in_no_other() {
    let (mut cx, view, talk) = open_on(with_a_reply(), |_| {});
    cx.host().never::<Ask<::conversations::Conversations>>();
    cx.update(&view, |chat, _, cx| {
        cx.notify();
        chat.open_thread(InThread::under(2), cx);
    });
    cx.run_until_parked();
    go(&mut cx, &view, &elsewhere());
    answers(&mut cx, &talk);
    view.read(|chat| {
        let room = chat.room.as_ref().expect("the conversation gone to");
        assert_eq!(room.id, elsewhere().place_key());
        assert_eq!(room.threads.roots().count(), 0);
        assert!(room.messages.ready().is_some(), "its own rows landed");
    });
}

#[test]
fn a_thread_closed_while_it_is_read_and_opened_again_is_read_whole() {
    let (mut cx, view, talk) = open_on(with_a_reply(), |_| {});
    cx.host().never::<Ask<::conversations::Conversations>>();
    for _ in 0..2 {
        cx.update(&view, |chat, _, cx| {
            cx.notify();
            chat.close_threads();
            chat.open_thread(InThread::under(2), cx);
        });
        cx.run_until_parked();
    }
    answers(&mut cx, &talk);
    assert!(cx.has_text("the one reply"), "{:?}", cx.texts());
}

#[test]
fn the_link_pressed_last_is_the_one_previewed_however_late_the_first_is_answered() {
    let (mut cx, view, _) = opened();
    let previews = |_: String| Ok(Pressed::Preview { at: None });
    let press = |cx: &mut TestAppContext, link: &str| {
        cx.update(&view, |chat, _, cx| chat.press_link(link.to_owned(), cx));
        cx.run_until_parked();
    };
    cx.host().never::<LinkPress>();
    press(&mut cx, "https://example.com/first");
    cx.host().handle::<LinkPress>(previews);
    press(&mut cx, "https://example.com/last");
    cx.host().answer_held::<LinkPress>();
    cx.run_until_parked();
    assert_eq!(
        view.read(|chat| chat.peeked().map(str::to_owned)),
        Some("https://example.com/last".to_owned())
    );
}
