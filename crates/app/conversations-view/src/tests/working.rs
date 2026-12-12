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

fn beside(message: &str, work: &harness::Working) -> String {
    format!(
        "chat-message-{message}-mark-{}",
        working_view::mark_key(work)
    )
}

fn at_end(work: &harness::Working) -> String {
    format!("chat-working-{}", working_view::mark_key(work))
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
    let thinking = work(41, Some(2), ActivityState::Preparing, "");
    let (cx, _view, _) = opened_with(answering(vec![thinking.clone()]));
    assert!(cx.find(&beside("m2", &thinking)).is_some());
    assert!(cx.has_text("ada · thinking…"));
    let marks = "chat-message-m2-marks";
    assert!(
        (cx.node("chat-message-m2-contents").children().iter())
            .any(|child| child.key() == Some(marks)),
        "the marks stand under the message's text, covering none of it"
    );
    assert!(cx.find(&at_end(&thinking)).is_none());
    assert!(cx.find(&beside("m1", &thinking)).is_none());
}

#[test]
fn on_a_phone_a_mark_stands_under_the_message_it_answers() {
    let thinking = work(41, Some(2), ActivityState::Preparing, "");
    let (mut cx, _view, _) = opened_with(answering(vec![thinking.clone()]));
    cx.simulate_touch(true);
    cx.simulate_resize(390., 640.);
    cx.run_until_parked();
    assert!(cx.find(&beside("m2", &thinking)).is_some());
    let marks = "chat-message-m2-marks";
    assert!(
        (cx.node("chat-message-m2-row").children().iter()).all(|child| child.key() != Some(marks)),
        "the marks stand under the message, not beside it"
    );
}

#[test]
fn a_mark_answering_no_message_stands_at_the_end() {
    let writing = work(42, None, ActivityState::Answering, "half a post");
    let (cx, _view, _) = opened_with(answering(vec![writing.clone()]));
    assert!(cx.find(&at_end(&writing)).is_some());
    assert!(cx.has_text("ada · writing…"));
    assert!(
        !cx.has_text("half a post"),
        "the draft shows in the agent's conversation, not under its mark"
    );
}

#[test]
fn one_conversation_working_here_and_held_in_a_thread_not_drawn_stands_twice_at_the_end() {
    let writing = work(41, None, ActivityState::Answering, "");
    let held = work(41, Some(99), ActivityState::Held, "");
    let both = vec![writing.clone(), held.clone()];
    let (cx, _view, _) = opened_with(answering(both));
    for mark in [at_end(&writing), at_end(&held)] {
        assert!(cx.find(&mark).is_some(), "{mark}: {:?}", cx.texts());
    }
    assert!(cx.has_text("ada · writing…"));
    assert!(cx.has_text("ada · received, waiting its turn"));
}

#[test]
fn a_mark_running_a_tool_says_which_in_words_and_how_many_the_turn_used() {
    let running = work(43, Some(99), ActivityState::Tools, "");
    let turns = vec![WorkingTurn {
        conversation: 43,
        tools: 2,
        latest: "thread_topic".into(),
    }];
    let (cx, _view, _) = opened_with(answering_with(vec![running.clone()], turns));
    assert!(cx.find(&at_end(&running)).is_some());
    assert!(
        cx.has_text("ada · thread_topic · tool 2"),
        "texts={:?}",
        cx.texts()
    );
}

#[test]
fn pressing_a_mark_opens_the_agent_s_conversation_beside_it() {
    let writing = work(41, Some(2), ActivityState::Answering, "half a post");
    let (mut cx, _view, _) = opened_with(answering(vec![writing.clone()]));
    cx.simulate_click(&beside("m2", &writing));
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
    let writing = work(41, Some(2), ActivityState::Answering, "half a post");
    let (cx, _view, _) = open_on(talk, answering(vec![writing.clone()]));
    assert!(cx.find(&beside("m2", &writing)).is_none());
    assert!(cx.find(&at_end(&writing)).is_some());
}
