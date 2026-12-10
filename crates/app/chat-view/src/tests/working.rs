//! An agent's mark in a room against the fake host: beside the message it answers, at the end
//! when it answers none, following harness as the work moves, and its draft open while pressed.
use super::*;
use harness::ActivityState;
use std::cell::RefCell;
use std::rc::Rc;

fn work(
    conversation: u64,
    root: Option<u64>,
    state: ActivityState,
    text: &str,
) -> harness::Working {
    let place = match root {
        Some(root) => harness::Place::Thread {
            channel: "general".into(),
            root,
        },
        None => harness::Place::Channel {
            channel: "general".into(),
        },
    };
    harness::Working {
        conversation,
        agent: 8,
        place,
        state,
        text: text.into(),
    }
}

struct Room {
    cx: TestAppContext,
    works: Rc<RefCell<Vec<harness::Working>>>,
}

fn general(phone: bool, works: Vec<harness::Working>) -> Room {
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    let works = Rc::new(RefCell::new(works));
    let answered = works.clone();
    let _ = cx.host().stand::<harness::Harness>();
    let _ = cx.host().stand::<::chat::Chat>();
    let _ = cx.host().stand::<::conversations::Conversations>();
    cx.host()
        .handle::<Ask<harness::Harness>>(move |asked| match asked {
            harness::Query::Working { .. } => Ok(harness::Reply::Working(harness::PageResponse {
                height: 1,
                items: answered.borrow().clone(),
                next: None,
            })),
            harness::Query::WorkingOf { conversations, .. } => Ok(harness::Reply::WorkingOf(
                (answered.borrow().iter())
                    .filter(|work| conversations.contains(&work.conversation))
                    .cloned()
                    .collect(),
            )),
            harness::Query::PostFacts { .. } => {
                Ok(harness::Reply::PostFacts(harness::PageResponse {
                    height: 1,
                    items: vec![],
                    next: None,
                }))
            }
            other => panic!("unexpected {other:?}"),
        });
    cx.open::<Chat>();
    if phone {
        cx.simulate_touch(true);
        cx.simulate_resize(390., 844.);
    }
    seat(&mut cx);
    cx.simulate_click(if phone {
        "chat-rooms-channel-general"
    } else {
        "chat-sidebar-channel-general"
    });
    cx.run_until_parked();
    Room { cx, works }
}

fn pages_read(cx: &TestAppContext) -> usize {
    let asked = cx.host().requests::<Ask<harness::Harness>>();
    let page = |query: &&harness::Query| matches!(query, harness::Query::Working { .. });
    asked.iter().filter(page).count()
}

#[test]
fn a_mark_stands_beside_the_message_it_answers_and_follows_the_work() {
    for phone in [false, true] {
        let works = vec![work(41, Some(2), ActivityState::Preparing, "")];
        let Room { mut cx, works } = general(phone, works);
        let pages = pages_read(&cx);
        let changes = cx.host().stream::<Changes<harness::Harness>>();
        assert!(
            cx.find("chat-message-m2-mark-41").is_some(),
            "phone={phone} texts={:?}",
            cx.texts()
        );
        assert!(cx.has_text("reviewer · thinking…"));
        let marks = "chat-message-m2-marks";
        match phone {
            true => assert!(
                (cx.node("chat-message-m2-row").children().iter())
                    .all(|child| child.key() != Some(marks)),
                "on a phone the marks stand under the message, not beside it"
            ),
            false => assert!(
                (cx.node("chat-message-m2-contents").children().iter())
                    .any(|child| child.key() == Some(marks)),
                "on a wide pane the marks stand under the message's text, covering none of it"
            ),
        }
        assert!(cx.find("chat-message-m1-mark-41").is_none());
        assert!(cx.find("chat-working-41").is_none());

        *works.borrow_mut() = vec![work(41, Some(2), ActivityState::Answering, "half")];
        changes.send(block(10, vec![harness::Written::Partial(41).key()]));
        cx.run_until_parked();
        assert!(cx.has_text("reviewer · writing…"), "phone={phone}");

        works.borrow_mut().clear();
        changes.send(block(11, vec![harness::Written::Thread(41).key()]));
        cx.run_until_parked();
        assert_eq!(
            pages_read(&cx),
            pages,
            "each block read conversation 41 alone"
        );
        assert!(
            cx.find("chat-message-m2-mark-41").is_none(),
            "phone={phone}"
        );
        assert!(!cx.has_text("reviewer · writing…"));
    }
}

#[test]
fn a_mark_answering_no_message_stands_at_the_end() {
    for phone in [false, true] {
        let works = vec![work(42, None, ActivityState::Tools, "")];
        let Room { cx, .. } = general(phone, works);
        assert!(
            cx.find("chat-working-42").is_some(),
            "phone={phone} texts={:?}",
            cx.texts()
        );
        assert!(cx.has_text("reviewer · thinking…"));
    }
}

#[test]
fn pressing_a_mark_opens_its_draft_and_pressing_again_closes_it() {
    let works = vec![work(41, Some(2), ActivityState::Answering, "half a post")];
    let Room { mut cx, .. } = general(false, works);
    assert!(!cx.has_text("half a post"));
    cx.simulate_click("chat-message-m2-mark-41");
    cx.run_until_parked();
    assert!(cx.find("chat-message-m2-draft-41").is_some());
    assert!(cx.has_text("half a post"));
    cx.simulate_click("chat-message-m2-mark-41");
    cx.run_until_parked();
    assert!(cx.find("chat-message-m2-draft-41").is_none());
}

#[test]
fn the_old_activity_foot_is_gone() {
    let works = vec![work(42, None, ActivityState::Answering, "public answer")];
    let Room { cx, .. } = general(false, works);
    assert!(cx.find("chat-activity-42").is_none());
    assert!(
        !cx.has_text("public answer"),
        "the draft shows only when its mark is pressed"
    );
}
