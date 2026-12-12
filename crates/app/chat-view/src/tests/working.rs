//! An agent's mark in a room against the fake host: beside the message it answers, at the end
//! when it answers none, following harness as the work moves, saying what its turn is doing, and
//! opening the agent's conversation when pressed.
use super::*;
use harness::{ActivityState, WorkingTurn};
use std::cell::RefCell;
use std::rc::Rc;

fn work(conversation: u64, root: Option<u64>, state: ActivityState) -> harness::Mark {
    let place = match root {
        Some(root) => harness::Place::Thread {
            channel: "general".into(),
            root,
        },
        None => harness::Place::Channel {
            channel: "general".into(),
        },
    };
    harness::Mark {
        conversation,
        agent: 8,
        place,
        state,
    }
}

fn beside(message: &str, work: &harness::Mark) -> String {
    format!(
        "chat-message-{message}-mark-{}",
        working_view::mark_key(work)
    )
}

fn at_end(work: &harness::Mark) -> String {
    format!("chat-working-{}", working_view::mark_key(work))
}

fn posting(conversation: u64) -> Vec<u8> {
    harness::Written::Call {
        thread: conversation,
        call: "toolu_post".into(),
    }
    .key()
}

struct Room {
    cx: TestAppContext,
    works: Rc<RefCell<Vec<harness::Mark>>>,
}

fn general(phone: bool, works: Vec<harness::Mark>, turns: Vec<WorkingTurn>) -> Room {
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    let works = Rc::new(RefCell::new(works));
    let answered = works.clone();
    let _ = cx.host().stand::<harness::Harness>();
    let _ = cx.host().stand::<::chat::Chat>();
    let _ = cx.host().stand::<::conversations::Conversations>();
    cx.host()
        .handle::<Ask<harness::Harness>>(move |asked| match asked {
            harness::Query::Marks { .. } => Ok(harness::Reply::Marks(harness::PageResponse {
                height: 1,
                items: answered.borrow().clone(),
                next: None,
            })),
            harness::Query::MarksOf { conversations, .. } => Ok(harness::Reply::MarksOf(
                (answered.borrow().iter())
                    .filter(|work| conversations.contains(&work.conversation))
                    .cloned()
                    .collect(),
            )),
            harness::Query::WorkingTurns { conversations } => Ok(harness::Reply::WorkingTurns(
                (turns.iter())
                    .filter(|turn| conversations.contains(&turn.conversation))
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
    let page = |query: &&harness::Query| matches!(query, harness::Query::Marks { .. });
    asked.iter().filter(page).count()
}

#[test]
fn a_mark_stands_beside_the_message_it_answers_and_follows_the_work() {
    for phone in [false, true] {
        let thinking = work(41, Some(2), ActivityState::Preparing);
        let Room { mut cx, works } = general(phone, vec![thinking.clone()], vec![]);
        let pages = pages_read(&cx);
        let changes = cx.host().stream::<Changes<harness::Harness>>();
        assert!(
            cx.find(&beside("m2", &thinking)).is_some(),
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
        assert!(cx.find(&beside("m1", &thinking)).is_none());
        assert!(cx.find(&at_end(&thinking)).is_none());

        *works.borrow_mut() = vec![work(41, Some(2), ActivityState::Answering)];
        changes.send(block(10, vec![posting(41)]));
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
        assert!(cx.find(&beside("m2", &thinking)).is_none(), "phone={phone}");
        assert!(!cx.has_text("reviewer · writing…"));
    }
}

#[test]
fn one_conversation_working_in_the_room_and_held_in_a_thread_stands_twice_at_the_end() {
    for phone in [false, true] {
        let thinking = work(41, None, ActivityState::Preparing);
        let held = work(41, Some(99), ActivityState::Held);
        let both = vec![thinking.clone(), held.clone()];
        let Room { mut cx, works } = general(phone, both, vec![]);
        let changes = cx.host().stream::<Changes<harness::Harness>>();
        for mark in [at_end(&thinking), at_end(&held)] {
            assert!(cx.find(&mark).is_some(), "phone={phone} {mark}");
        }
        assert!(cx.has_text("reviewer · received, waiting its turn"));

        let writing = work(41, None, ActivityState::Answering);
        *works.borrow_mut() = vec![writing, held.clone()];
        changes.send(block(10, vec![posting(41)]));
        cx.run_until_parked();
        assert!(cx.has_text("reviewer · writing…"), "phone={phone}");
        assert!(cx.find(&at_end(&held)).is_some(), "phone={phone}");

        *works.borrow_mut() = vec![held.clone()];
        changes.send(block(11, vec![harness::Written::Thread(41).key()]));
        cx.run_until_parked();
        assert!(cx.find(&at_end(&thinking)).is_none(), "phone={phone}");
        assert!(cx.find(&at_end(&held)).is_some(), "phone={phone}");
    }
}

#[test]
fn one_conversation_s_marks_beside_two_messages_each_follow_their_own_place() {
    for phone in [false, true] {
        let thinking = work(41, Some(1), ActivityState::Preparing);
        let held = work(41, Some(2), ActivityState::Held);
        let both = vec![thinking.clone(), held.clone()];
        let Room { mut cx, works } = general(phone, both, vec![]);
        let changes = cx.host().stream::<Changes<harness::Harness>>();
        assert!(cx.find(&beside("m1", &thinking)).is_some(), "phone={phone}");
        assert!(cx.find(&beside("m2", &held)).is_some(), "phone={phone}");

        *works.borrow_mut() = vec![held.clone()];
        changes.send(block(10, vec![harness::Written::Thread(41).key()]));
        cx.run_until_parked();
        assert!(cx.find(&beside("m1", &thinking)).is_none(), "phone={phone}");
        assert!(cx.find(&beside("m2", &held)).is_some(), "phone={phone}");
        assert!(cx.has_text("reviewer · received, waiting its turn"));
    }
}

#[test]
fn a_mark_running_a_tool_says_which_in_words_and_how_many_the_turn_used() {
    for phone in [false, true] {
        let running = work(42, None, ActivityState::Tools);
        let turns = vec![WorkingTurn {
            conversation: 42,
            tools: 2,
            latest: "forge_grep".into(),
        }];
        let Room { cx, .. } = general(phone, vec![running.clone()], turns);
        assert!(
            cx.find(&at_end(&running)).is_some(),
            "phone={phone} texts={:?}",
            cx.texts()
        );
        assert!(
            cx.has_text("reviewer · searching code · tool 2"),
            "phone={phone} texts={:?}",
            cx.texts()
        );
    }
}

#[test]
fn pressing_a_mark_opens_the_agent_s_conversation_beside_the_room() {
    let writing = work(41, Some(2), ActivityState::Answering);
    let Room { mut cx, .. } = general(false, vec![writing.clone()], vec![]);
    cx.simulate_click(&beside("m2", &writing));
    cx.run_until_parked();
    let opened = cx.host().requests::<view::methods::LinkPane>();
    assert_eq!(opened.len(), 1, "{opened:?}");
    assert!(opened[0].contains("/harness/8/"), "{opened:?}");
    assert!(opened[0].ends_with("41"), "{opened:?}");
}

#[test]
fn a_block_that_only_grows_an_agent_s_post_asks_harness_nothing() {
    let writing = work(42, None, ActivityState::Answering);
    let Room { mut cx, .. } = general(false, vec![writing.clone()], vec![]);
    let changes = cx.host().stream::<Changes<harness::Harness>>();
    let asked = cx.host().requests::<Ask<harness::Harness>>().len();
    let grew = vec![
        harness::Written::Partial(42).key(),
        harness::Written::Frame { thread: 42, seq: 7 }.key(),
    ];
    changes.send(block(10, grew));
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<Ask<harness::Harness>>().len(), asked);
    assert!(cx.find(&at_end(&writing)).is_some());
    assert!(cx.has_text("reviewer · writing…"));
}
