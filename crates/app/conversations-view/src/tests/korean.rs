//! A conversation read in Korean: every word of its own that it draws or names a thing by is Korean,
//! beside what people wrote and programs named, and it is English again once its reader is.
use super::gates::with_access;
use super::reports::{operating, reported, settled};
use super::*;
use conversations::Posting;
use view::sentence::Speech;

const GIVEN: [&str; 12] = [
    "hello",
    "hi there",
    "a third",
    "Block of page",
    "Threatens me",
    "eddy",
    "ada",
    "bo",
    "testnet",
    "Enter",
    "Anthropic",
    "AI",
];

pub(super) fn read_in(cx: &mut TestAppContext, language: &str) {
    cx.simulate_locale(&[language]);
    cx.run_until_parked();
}

pub(super) fn is_korean(cx: &TestAppContext) {
    assert_eq!(cx.left_in_english(&GIVEN), [""; 0]);
}

#[test]
fn messages_read_in_english_are_korean_and_english_again_with_their_reader() {
    let (mut cx, _view, _) = opened();
    let english = cx.texts();
    read_in(&mut cx, "ko-KR");
    is_korean(&cx);
    cx.simulate_focus("chat-message-list");
    cx.simulate_key_down("chat-message-list", "shift-f10");
    cx.run_until_parked();
    assert!(cx.has_text("메시지 인용"), "{:?}", cx.texts());
    is_korean(&cx);
    cx.simulate_dismiss("chat-menu-overlay");
    cx.run_until_parked();
    read_in(&mut cx, "en-GB");
    assert_eq!(cx.texts(), english);
}

#[test]
fn replies_are_counted_in_korean_under_their_message_and_over_the_thread_it_opens() {
    let talk = Talk::new();
    talk.replies.borrow_mut().push(MsgRow {
        thread: Some(2),
        ..row(5, 8, "hello")
    });
    let (mut cx, _view) = super::threads::a_whole_page(talk);
    super::below::framed(&mut cx, false);
    read_in(&mut cx, "ko-KR");
    assert!(cx.has_text("답글 1개"), "{:?}", cx.texts());
    is_korean(&cx);
    cx.simulate_click("chat-message-m2-replies");
    cx.run_until_parked();
    assert!(cx.has_text("접기"), "{:?}", cx.texts());
    is_korean(&cx);
}

#[test]
fn a_conversation_that_takes_no_new_messages_says_so_in_korean() {
    let mut cx = with_access(Access {
        posting: Posting::Closed,
        ..Access::OPEN
    });
    read_in(&mut cx, "ko-KR");
    assert!(cx.find("chat-room-write-refusal").is_some());
    is_korean(&cx);
}

#[test]
fn the_reports_and_what_an_answer_did_are_korean() {
    let reports = vec![reported(2, 2), settled(1)];
    let (mut cx, _view, _) = operating("reports", false, reports);
    read_in(&mut cx, "ko-KR");
    is_korean(&cx);
    cx.simulate_click("report-delete");
    cx.run_until_parked();
    is_korean(&cx);
    cx.simulate_slide_to("report-delete-it");
    is_korean(&cx);
}

#[test]
fn what_files_keeps_of_an_attachment_reads_the_same_to_everyone() {
    for said in [words::attached, words::unattached] {
        let [english, korean] =
            ["en", "ko"].map(|language| Speech::brought(language).saying(|| said("van.png")));
        assert_eq!(korean, english);
    }
}

#[test]
fn a_notice_keeps_its_subject_and_says_its_status_in_the_readers_language() {
    use conversations::message::Status;
    use conversations::{Block, Notice};
    for (status, word) in [
        (Status::Running, "진행 중"),
        (Status::Passed, "통과"),
        (Status::Failed, "실패"),
    ] {
        let talk = Talk::new();
        let notice = Notice {
            kind: "check".into(),
            group: "tests".into(),
            subject: "lint".into(),
            link: None,
            status,
            detail: String::new(),
            concerns: Vec::new(),
        };
        talk.rows.borrow_mut().push(MsgRow {
            blocks: vec![Block::Notice(notice)],
            ..row(4, 8, "")
        });
        let (mut cx, _, _) = open_on(talk, |_| {});
        read_in(&mut cx, "ko-KR");
        assert!(cx.has_text(&format!("lint {word}")), "{:?}", cx.texts());
    }
}
