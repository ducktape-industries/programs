//! A task card can open a review, show its pictures and clear it. No answer is submitted by Tasks.
use super::answers::is_busy;
use super::parts::a_block_moved_it;
use super::waits::{ASKS_EDDY, EDDY, seat};
use super::*;
use ::task::WaitState;
use view::methods::Submit;
use view::testing::applied;

type Posts = Submit<messaging_trait::Asked>;
type Ops = Submit<::task::Task>;
pub(super) type Talk = Asked<messaging_trait::Asked>;

fn asks_eddy(cx: &TestAppContext) {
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
            query => answer(query, false),
        });
}

pub(super) fn hosting() -> TestAppContext {
    let cx = hosted(false);
    asks_eddy(&cx);
    cx
}

pub(super) fn seen(mut cx: TestAppContext, touch: bool) -> TestAppContext {
    cx.open::<Tasks>();
    seat(&mut cx, Some(EDDY), touch);
    cx
}

#[test]
fn one_press_clears_a_question_unanswered_and_it_goes_as_it_is_read_again() {
    for touch in [false, true] {
        let mut cx = seen(hosting(), touch);
        cx.host().handle::<Ops>(|_| Ok(applied(Vec::new())));
        press(&mut cx, "asks-clear");
        let clear = ::task::Op::Clear {
            task: ASKS_EDDY,
            link: ASKED_IN.into(),
            account: EDDY,
            asked: at(21, NOW - 2 * HOUR).height,
        };
        assert_eq!(cx.host().requests::<Ops>(), [clear]);
        assert!(
            cx.host().requests::<Posts>().is_empty(),
            "clearing answers nothing"
        );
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
fn a_question_in_chat_keeps_its_task_beside_it_and_opens_the_message() {
    for touch in [false, true] {
        let cx = hosting();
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
fn a_wait_opens_the_place_that_asked() {
    let mut cx = seen(hosting(), false);
    assert!(cx.find("asks-recommended").is_none());
    press(&mut cx, "asks-answer");
    assert_eq!(cx.host().visited(LinkPlace::Beside), [ASKED_IN]);
    assert!(cx.host().requests::<Posts>().is_empty());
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
            files_trait::Query::Begins { at, .. } => {
                Ok(files_trait::Reply::Contents(files_trait::Contents {
                    snapshot: at.expect("the snapshot a question came with"),
                    bytes: png(1200, 800),
                    ends: true,
                }))
            }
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
}

#[test]
fn the_pictures_are_shown_as_they_arrive() {
    for touch in [false, true] {
        let cx = hosting();
        keeps_its_file(&cx);
        cx.host().handle_or_hold::<Talk>(|query| match query {
            messaging_trait::Query::Messages { .. } => None,
            query => Some(shown_with_it(query)),
        });
        let mut cx = seen(cx, touch);
        assert!(cx.find("asks-picture-0").is_none());
        cx.host().handle::<Talk>(shown_with_it);
        cx.host().answer_held::<Talk>();
        cx.run_until_parked();
        assert!(cx.find("asks-answer").is_some());
        assert!(cx.find("asks-picture-0").is_some());
    }
}

#[test]
fn a_question_that_can_not_be_read_is_read_again_where_it_says_so() {
    let cx = hosting();
    keeps_its_file(&cx);
    cx.host().handle::<Talk>(|query| match query {
        messaging_trait::Query::Messages { .. } => Err(Error::new("unavailable", "It is away.")),
        query => talk(query),
    });
    let mut cx = seen(cx, false);
    assert!(cx.find("asks-pictures-refused").is_some());
    assert!(cx.find("asks-answer").is_some());
    cx.host().handle::<Talk>(shown_with_it);
    press(&mut cx, "asks-pictures-retry");
    assert!(cx.find("asks-picture-0").is_some());
}
