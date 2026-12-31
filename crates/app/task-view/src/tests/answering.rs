//! A question answered on its card at a desktop's width and a phone's, from the press to what was
//! posted: in the words the card showed, once, where it was asked, and slid where it is for good.
use ::task::{AnswerPart, Recommendation, Recommended, WaitState};
use view::methods::{BlobGet, HostRandom, Submit, Submitted, encode};
use view::testing::applied;

use super::answers::{is_busy, takes_no_press};
use super::parts::a_block_moved_it;
use super::waits::{ASKS_EDDY, EDDY, seat};
use super::*;

type Posts = Submit<messaging_trait::Asked>;
type Ops = Submit<::task::Task>;
pub(super) type Talk = Asked<messaging_trait::Asked>;

const YES: &str = "Yes, put them in";
pub(super) const UNDO: &str = "Bring back the undo";
pub(super) const LOCK: &str = "Lock what a notice says";
const DELETE: &str = "Delete the old key";

fn plain(answer: &str) -> Recommended {
    Recommended {
        answer: answer.into(),
        can_be_undone: true,
        parts: Vec::new(),
    }
}

pub(super) fn in_parts(parts: &[(&str, bool)]) -> Recommended {
    let parts = parts.iter().map(|(name, can_be_undone)| AnswerPart {
        name: (*name).into(),
        can_be_undone: *can_be_undone,
    });
    Recommended {
        parts: parts.collect(),
        ..plain(YES)
    }
}

fn asks_eddy(cx: &TestAppContext, recommended: Option<Recommended>) {
    cx.host()
        .handle::<Asked<::task::Task>>(move |query| match query {
            Query::AwaitedBy { account: EDDY, .. } => {
                let now = "Shall they go in?";
                let asks = row(ASKS_EDDY, "Payment words", Status::Waiting, now, 90 * DAY);
                Ok(Reply::Tasks(page(vec![asks])))
            }
            Query::Waits { tasks, .. } => {
                let wait = ::task::Wait {
                    link: ASKED_IN.into(),
                    awaited: Some(EDDY),
                    state: WaitState::Waiting,
                    at: at(21, NOW - 2 * HOUR),
                };
                let waits = tasks.into_iter().map(|task| (task, wait.clone()));
                Ok(Reply::Waits(page(waits.collect())))
            }
            Query::Recommendations { .. } => {
                let told = recommended.clone().map(|recommended| {
                    let told = Recommendation {
                        link: ASKED_IN.into(),
                        recommended,
                        at: at(21, NOW - HOUR),
                    };
                    (ASKS_EDDY, Open::of(&told))
                });
                Ok(Reply::Recommendations(page(told.into_iter().collect())))
            }
            query => answer(query, false),
        });
}

pub(super) fn hosting(recommended: Option<Recommended>) -> TestAppContext {
    let cx = hosted(false);
    asks_eddy(&cx, recommended);
    cx.host()
        .handle::<HostRandom>(|bytes| Ok(vec![7; bytes as usize]));
    cx.host().handle::<Posts>(|_| Ok(applied(encode(&8_u64))));
    cx
}

pub(super) fn seen(mut cx: TestAppContext, touch: bool) -> TestAppContext {
    cx.open::<Tasks>();
    seat(&mut cx, Some(EDDY), touch);
    cx
}

fn sees(recommended: Recommended, touch: bool) -> TestAppContext {
    seen(hosting(Some(recommended)), touch)
}

/// Where each post went, the name it went under and its lines.
fn posted(cx: &TestAppContext) -> Vec<(Address, String, Vec<String>)> {
    let line = |block: messaging_trait::Block| {
        let spans = block.spans().iter();
        spans.map(|span| span.text.clone()).collect::<String>()
    };
    let posts = cx.host().requests::<Posts>().into_iter();
    let posts = posts.map(|op| match op {
        messaging_trait::Op::Post(messaging_trait::Post {
            at,
            message_id,
            said: messaging_trait::Said::Blocks(blocks),
            author: None,
        }) => (at, message_id, blocks.into_iter().map(line).collect()),
        other => panic!("not an answer: {other:?}"),
    });
    posts.collect()
}

fn lines(cx: &TestAppContext) -> Vec<Vec<String>> {
    posted(cx).into_iter().map(|(.., lines)| lines).collect()
}

fn refused(code: &'static str, why: &'static str) -> Submitted {
    Submitted::Refused {
        frame: [0; 32],
        until: 9,
        refusal: Error::new(code, why),
    }
}

fn refuses(cx: &TestAppContext, code: &'static str, why: &'static str) {
    cx.host().handle::<Posts>(move |_| Ok(refused(code, why)));
}

pub(super) fn is_ticked(cx: &TestAppContext, part: usize) -> bool {
    let part = cx.interactivity(&format!("asks-part-{part}"));
    part.aria.toggled == Some(view::Toggled::True)
}

#[test]
fn one_press_answers_where_it_was_asked_in_the_words_on_the_button() {
    for touch in [false, true] {
        let mut cx = sees(plain(YES), touch);
        reads_in_order(&cx, &[ASKED_FOR, "Answer", "2 hours ago", YES]);
        press(&mut cx, "asks-recommended");
        let room = messaging_trait::Resource::new("ducktape-industries/chat", "room", "room-1");
        let posts = posted(&cx);
        let [(at, _, lines)] = posts.as_slice() else {
            panic!("one answer: {posts:?}");
        };
        assert_eq!(
            (at, &lines[..]),
            (&Address::of(room), &[YES.to_owned()][..])
        );
        has(&cx, &["You answered “Yes, put them in”"]);
        assert!(cx.find("asks-recommended").is_none());
        assert!(cx.host().visited(LinkPlace::Beside).is_empty());
        cx.host()
            .handle::<Asked<::task::Task>>(|query| match query {
                Query::Waits { .. } => Ok(Reply::Waits(page(Vec::new()))),
                query => answer(query, false),
            });
        a_block_moved_it(&mut cx);
        assert!(cx.find("asks").is_none());
    }
}

#[test]
fn an_answer_on_its_way_is_sent_once() {
    let mut cx = sees(in_parts(&[(UNDO, true)]), false);
    cx.host().never::<Posts>();
    press(&mut cx, "asks-recommended");
    assert!(is_busy(&cx, "asks-recommended"));
    assert!(takes_no_press(&cx, "asks-part-0"));
    assert_eq!(posted(&cx).len(), 1);
}

#[test]
fn each_part_is_taken_or_left_out_and_the_answer_names_them_all() {
    for touch in [false, true] {
        let mut cx = sees(
            in_parts(&[(UNDO, true), (LOCK, true), (DELETE, false)]),
            touch,
        );
        let ticked = [0, 1, 2].map(|part| is_ticked(&cx, part));
        assert_eq!(ticked, [true, true, false], "what is for good is left out");
        has(&cx, &["Can’t be undone"]);
        press(&mut cx, "asks-part-1");
        press(&mut cx, "asks-recommended");
        let said = [
            YES,
            "✓ Bring back the undo",
            "✗ Lock what a notice says",
            "✗ Delete the old key",
        ];
        assert_eq!(lines(&cx), [said]);
    }
}

#[test]
fn with_every_part_left_out_there_is_nothing_to_answer() {
    let mut cx = sees(in_parts(&[(UNDO, true)]), false);
    press(&mut cx, "asks-part-0");
    assert!(takes_no_press(&cx, "asks-recommended"));
    press(&mut cx, "asks-part-0");
    assert!(!takes_no_press(&cx, "asks-recommended"));
}

#[test]
fn what_its_asker_changes_is_shown_by_a_press_before_it_is_answered() {
    for touch in [false, true] {
        let mut cx = sees(in_parts(&[(UNDO, true), (LOCK, true)]), touch);
        press(&mut cx, "asks-part-1");
        let revised = in_parts(&[("Answer on the card", true), (UNDO, true), (LOCK, true)]);
        asks_eddy(&cx, Some(revised));
        a_block_moved_it(&mut cx);
        reads_in_order(&cx, &[UNDO, LOCK, "Show what changed"]);
        assert!(cx.find("asks-part-2").is_none(), "nothing moves the button");
        press(&mut cx, "asks-recommended");
        assert!(posted(&cx).is_empty(), "a press meant for the one before");
        let ticked = [0, 1, 2].map(|part| is_ticked(&cx, part));
        assert_eq!(ticked, [true, true, false], "what was left out stays so");
        press(&mut cx, "asks-recommended");
        let said = [
            YES,
            "✓ Answer on the card",
            "✓ Bring back the undo",
            "✗ Lock what a notice says",
        ];
        assert_eq!(lines(&cx), [said]);
    }
}

#[test]
fn an_answer_that_turns_final_or_is_taken_back_is_never_pressed() {
    let mut cx = sees(plain(YES), false);
    let for_good = Recommended {
        can_be_undone: false,
        ..plain("Yes, delete them")
    };
    asks_eddy(&cx, Some(for_good));
    a_block_moved_it(&mut cx);
    press(&mut cx, "asks-recommended");
    has(&cx, &["“Yes, delete them”", "Can’t be undone"]);
    assert!(cx.find("asks-recommended").is_none());
    asks_eddy(&cx, None);
    a_block_moved_it(&mut cx);
    assert!(cx.find("asks-slide").is_none());
    assert!(cx.find("asks-answer").is_some());
    assert!(posted(&cx).is_empty());
}

#[test]
fn what_nobody_can_take_back_is_slid_and_never_pressed() {
    let for_good = Recommended {
        can_be_undone: false,
        ..plain(YES)
    };
    for touch in [false, true] {
        let mut cx = sees(for_good.clone(), touch);
        has(&cx, &["“Yes, put them in”", "Can’t be undone"]);
        assert!(cx.find("asks-recommended").is_none());
        cx.simulate_slide_to("asks-slide");
        cx.run_until_parked();
        assert_eq!(lines(&cx), [[YES]]);

        let mut cx = sees(in_parts(&[(UNDO, true), (DELETE, false)]), touch);
        assert!(cx.find("asks-slide").is_none());
        press(&mut cx, "asks-part-1");
        assert!(cx.find("asks-recommended").is_none());
        cx.simulate_slide_to("asks-slide");
        cx.run_until_parked();
        let said = [YES, "✓ Bring back the undo", "✓ Delete the old key"];
        assert_eq!(lines(&cx), [said]);
    }
}

#[test]
fn a_refused_answer_says_why_and_sent_again_can_not_stand_there_twice() {
    let mut cx = sees(plain(YES), true);
    refuses(&cx, "invalid", "this conversation is sealed");
    press(&mut cx, "asks-recommended");
    let refused = cx.interactivity("asks-press-refused");
    assert_eq!(refused.role, Some(Role::Alert));
    assert!(cx.texts().iter().any(|text| text.contains("sealed")));
    refuses(&cx, error::code::ALREADY_EXISTS, "that message exists");
    press(&mut cx, "asks-recommended");
    has(&cx, &["You answered this already"]);
    let named: Vec<String> = posted(&cx).into_iter().map(|(_, named, _)| named).collect();
    assert_eq!(named, ["tasks-0707070707070707"; 2]);
}

#[test]
fn one_press_clears_a_question_unanswered_and_it_goes_as_it_is_read_again() {
    let cases = [
        (Some(plain(YES)), false),
        (Some(plain(YES)), true),
        (None, false),
        (None, true),
    ];
    for (recommended, touch) in cases {
        let mut cx = seen(hosting(recommended), touch);
        cx.host().handle::<Ops>(|_| Ok(applied(Vec::new())));
        press(&mut cx, "asks-clear");
        let clear = ::task::Op::Clear {
            task: ASKS_EDDY,
            link: ASKED_IN.into(),
            account: EDDY,
            asked: at(21, NOW - 2 * HOUR).height,
        };
        assert_eq!(cx.host().requests::<Ops>(), [clear]);
        assert!(posted(&cx).is_empty(), "clearing answers nothing");
        assert!(is_busy(&cx, "asks-clear"));
        cx.host()
            .handle::<Asked<::task::Task>>(|query| match query {
                Query::Waits { .. } => Ok(Reply::Waits(page(Vec::new()))),
                query => answer(query, false),
            });
        a_block_moved_it(&mut cx);
        assert!(cx.find("asks").is_none());
    }
}

#[test]
fn an_answer_and_a_clear_are_never_out_together_and_one_refused_leaves_both() {
    let mut cx = sees(plain(YES), false);
    cx.host().never::<Posts>();
    press(&mut cx, "asks-recommended");
    assert!(takes_no_press(&cx, "asks-clear"));

    let mut cx = sees(plain(YES), false);
    cx.host().never::<Ops>();
    press(&mut cx, "asks-clear");
    assert!(takes_no_press(&cx, "asks-recommended"));

    let mut cx = sees(plain(YES), false);
    cx.host()
        .handle::<Ops>(|_| Ok(refused("stale", "it was asked anew")));
    press(&mut cx, "asks-clear");
    let why = cx.interactivity("asks-press-refused");
    assert_eq!(why.role, Some(Role::Alert));
    assert!(!takes_no_press(&cx, "asks-clear"));
    press(&mut cx, "asks-recommended");
    assert_eq!(lines(&cx), [[YES]]);
    assert!(cx.find("asks-clear").is_none(), "it is answered");
}

#[test]
fn a_question_in_chat_keeps_its_task_beside_it_and_opens_the_message() {
    for touch in [false, true] {
        let cx = hosting(None);
        cx.host().handle::<Talk>(|query| {
            let messaging_trait::Query::Messages {
                around: Some(7), ..
            } = query
            else {
                return talk(query);
            };
            let mut asked = message(7);
            asked.blocks = messaging_trait::parse_message(&format!(
                "<@{EDDY}> Send the invoice?\nIt can't be recalled."
            ));
            Ok(messaging_trait::Reply::Messages(spoken(vec![asked])))
        });
        let mut cx = seen(cx, touch);
        let place = "Payment words · in a conversation,";
        reads_in_order(
            &cx,
            &[
                "Send the invoice?",
                "It can't be recalled.",
                "Answer",
                place,
            ],
        );
        press(&mut cx, "asks-lay");
        reads_in_order(&cx, &["Send the invoice?", place, "2 hours ago"]);
        press(&mut cx, &format!("asks-{ASKS_EDDY}/{ASKED_IN}"));
        assert_eq!(cx.host().visited(LinkPlace::Beside), [ASKED_IN]);
    }
}

#[test]
fn a_question_with_nothing_recommended_is_answered_where_it_was_asked() {
    let mut cx = seen(hosting(None), false);
    assert!(cx.find("asks-recommended").is_none());
    press(&mut cx, "asks-answer");
    assert_eq!(cx.host().visited(LinkPlace::Beside), [ASKED_IN]);
    let mut cx = sees(plain(YES), false);
    press(&mut cx, "asks-answer");
    assert_eq!(cx.host().visited(LinkPlace::Beside), [ASKED_IN]);
    assert!(posted(&cx).is_empty());
    press(&mut cx, "asks-lay");
    assert!(cx.find("asks-recommended").is_none(), "a line each");
}

fn png(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
    bytes.extend(width.to_be_bytes());
    bytes.extend(height.to_be_bytes());
    bytes
}

pub(super) const LOST: &str = "lost.png";

pub(super) fn shown_with(
    names: &[&str],
    query: messaging_trait::Query,
) -> Result<messaging_trait::Reply, Error> {
    match query {
        messaging_trait::Query::Messages {
            around: Some(7), ..
        } => {
            let drawn = names.iter().map(|name| {
                messaging_trait::Block::Attachment(messaging_trait::message::Attachment {
                    path: format!("/shared/design/{name}"),
                    snapshot: [5; 32],
                    name: (*name).into(),
                    size: 24,
                    content_type: "image/png".into(),
                })
            });
            let mut asked = message(7);
            asked.blocks.extend(drawn);
            Ok(messaging_trait::Reply::Messages(spoken(vec![asked])))
        }
        messaging_trait::Query::Attached { path, .. } => {
            let held = abi::BlobId::Sha256([6; 32]);
            let is_held = !path.ends_with(LOST);
            Ok(messaging_trait::Reply::Attached(is_held.then_some(held)))
        }
        query => talk(query),
    }
}

fn shown_with_it(query: messaging_trait::Query) -> Result<messaging_trait::Reply, Error> {
    shown_with(&["undo.png"], query)
}

pub(super) fn keeps_its_file(cx: &TestAppContext) {
    cx.host()
        .handle::<Asked<files_trait::Asked>>(|query| match query {
            files_trait::Query::Held { .. } => {
                let held = files_trait::Held {
                    size: 24,
                    meta: BTreeMap::new(),
                    sealed: false,
                    pieces: vec![files_trait::Piece {
                        blob: abi::BlobId::Sha256([9; 32]),
                        len: 24,
                    }],
                };
                Ok(files_trait::Reply::Held(Some(held)))
            }
            other => panic!("unexpected files query: {other:?}"),
        });
    cx.host().handle::<BlobGet>(|_| Ok(Some(png(1200, 800))));
}

#[test]
fn the_pictures_it_was_asked_with_come_with_the_answer_and_not_after_it() {
    for touch in [false, true] {
        let cx = hosting(Some(plain(YES)));
        keeps_its_file(&cx);
        cx.host().handle_or_hold::<Talk>(|query| match query {
            messaging_trait::Query::Messages { .. } => None,
            query => Some(shown_with_it(query)),
        });
        let mut cx = seen(cx, touch);
        assert!(cx.find("asks-recommended").is_none(), "nothing moves it");
        cx.host().handle::<Talk>(shown_with_it);
        cx.host().answer_held::<Talk>();
        cx.run_until_parked();
        assert!(cx.find("asks-recommended").is_some());
        assert!(cx.find("asks-picture-0").is_some());
    }
}

#[test]
fn a_question_that_can_not_be_read_is_read_again_where_it_says_so() {
    let cx = hosting(Some(plain(YES)));
    keeps_its_file(&cx);
    cx.host().handle::<Talk>(|query| match query {
        messaging_trait::Query::Messages { .. } => Err(Error::new("unavailable", "It is away.")),
        query => talk(query),
    });
    let mut cx = seen(cx, false);
    assert!(cx.find("asks-pictures-refused").is_some());
    assert!(cx.find("asks-recommended").is_some());
    cx.host().handle::<Talk>(shown_with_it);
    press(&mut cx, "asks-pictures-retry");
    assert!(cx.find("asks-picture-0").is_some());
}
