//! An agent's mark against the fake host: beside the message it answers, at the end when it
//! answers none, saying what its turn is doing, and opening the agent's conversation when pressed.
use super::*;
use harness::{ActivityState, WorkingTurn};

fn work(
    conversation: u64,
    root: Option<u64>,
    state: ActivityState,
    text: &str,
) -> harness::Working {
    harness::Working {
        conversation,
        agent: 8,
        place: harness::Place::Part { at: at(), root },
        state,
        text: text.into(),
    }
}

fn answering(works: Vec<harness::Working>) -> impl FnOnce(&mut TestAppContext) {
    answering_with(works, vec![])
}

fn answering_with(
    works: Vec<harness::Working>,
    turns: Vec<WorkingTurn>,
) -> impl FnOnce(&mut TestAppContext) {
    move |cx| {
        cx.host()
            .handle::<Ask<harness::Harness>>(move |asked| match asked {
                harness::Query::Working { .. } => {
                    Ok(harness::Reply::Working(harness::PageResponse {
                        height: 1,
                        items: works.clone(),
                        next: None,
                    }))
                }
                harness::Query::WorkingTurns { conversations } => Ok(harness::Reply::WorkingTurns(
                    (turns.iter())
                        .filter(|turn| conversations.contains(&turn.conversation))
                        .cloned()
                        .collect(),
                )),
                harness::Query::PostFacts { .. } => Ok(harness::Reply::PostFacts(empty())),
                _ => panic!("unexpected harness question"),
            });
    }
}

#[test]
fn a_mark_stands_beside_the_message_it_answers() {
    let works = vec![work(41, Some(2), ActivityState::Preparing, "")];
    let (cx, _view, _) = opened_with(answering(works));
    assert!(cx.find("chat-message-m2-mark-41").is_some());
    assert!(cx.has_text("ada · thinking…"));
    let marks = "chat-message-m2-marks";
    assert!(
        (cx.node("chat-message-m2-contents").children().iter())
            .any(|child| child.key() == Some(marks)),
        "the marks stand under the message's text, covering none of it"
    );
    assert!(cx.find("chat-working-41").is_none());
    assert!(cx.find("chat-message-m1-mark-41").is_none());
}

#[test]
fn on_a_phone_a_mark_stands_under_the_message_it_answers() {
    let works = vec![work(41, Some(2), ActivityState::Preparing, "")];
    let (mut cx, _view, _) = opened_with(answering(works));
    cx.simulate_touch(true);
    cx.simulate_resize(390., 640.);
    cx.run_until_parked();
    assert!(cx.find("chat-message-m2-mark-41").is_some());
    let marks = "chat-message-m2-marks";
    assert!(
        (cx.node("chat-message-m2-row").children().iter()).all(|child| child.key() != Some(marks)),
        "the marks stand under the message, not beside it"
    );
}

#[test]
fn a_mark_answering_no_message_stands_at_the_end() {
    let works = vec![work(42, None, ActivityState::Answering, "half a post")];
    let (cx, _view, _) = opened_with(answering(works));
    assert!(cx.find("chat-working-42").is_some());
    assert!(cx.has_text("ada · writing…"));
    assert!(
        !cx.has_text("half a post"),
        "the draft shows in the agent's conversation, not under its mark"
    );
}

#[test]
fn a_mark_running_a_tool_says_which_in_words_and_how_many_the_turn_used() {
    let works = vec![work(43, Some(99), ActivityState::Tools, "")];
    let turns = vec![WorkingTurn {
        conversation: 43,
        tools: 2,
        latest: "thread_topic".into(),
    }];
    let (cx, _view, _) = opened_with(answering_with(works, turns));
    assert!(cx.find("chat-working-43").is_some());
    assert!(
        cx.has_text("ada · thread_topic · tool 2"),
        "texts={:?}",
        cx.texts()
    );
}

#[test]
fn pressing_a_mark_opens_the_agent_s_conversation_beside_it() {
    let works = vec![work(41, Some(2), ActivityState::Answering, "half a post")];
    let (mut cx, _view, _) = opened_with(answering(works));
    cx.simulate_click("chat-message-m2-mark-41");
    cx.run_until_parked();
    let opened = cx.host().requests::<view::methods::LinkPane>();
    assert_eq!(opened.len(), 1, "{opened:?}");
    assert!(opened[0].contains("/harness/8/"), "{opened:?}");
    assert!(opened[0].ends_with("41"), "{opened:?}");
    assert!(!cx.has_text("half a post"));
}

#[test]
fn no_work_draws_no_mark_and_no_end_row() {
    let (cx, _view, _) = opened();
    assert!(cx.find("chat-working-end-Timeline").is_none());
    assert!(!cx.has_text("thinking…"));
}

#[test]
fn a_deleted_message_draws_no_mark_and_its_work_stands_once_at_the_end() {
    let talk = Talk::new();
    talk.rows.borrow_mut()[1].deleted = true;
    let works = vec![work(41, Some(2), ActivityState::Answering, "half a post")];
    let (cx, _view, _) = open_on(talk, answering(works));
    assert!(cx.find("chat-message-m2-mark-41").is_none());
    assert!(cx.find("chat-working-41").is_some());
}
