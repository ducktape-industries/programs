//! An agent's mark against the fake host: beside the message it answers, at the end when it
//! answers none, saying what its turn is doing, and opening the agent's conversation when pressed.
use super::*;
use abi::open::Open;
use agents_trait::{ActivityState, TurnNow};

fn work(conversation: u64, root: Option<u64>, state: ActivityState) -> agents_trait::Mark {
    agents_trait::Mark {
        conversation,
        agent: 8,
        at: at().threaded(root),
        state,
    }
}

pub(super) fn beside(message: &str, work: &agents_trait::Mark) -> String {
    format!(
        "chat-message-{message}-mark-{}",
        working_view::mark_key(work)
    )
}

pub(super) fn at_end(work: &agents_trait::Mark) -> String {
    format!("chat-working-{}", working_view::mark_key(work))
}

fn answering(works: Vec<agents_trait::Mark>) -> impl FnOnce(&mut TestAppContext) {
    answering_with(works, vec![])
}

fn answering_with(
    works: Vec<agents_trait::Mark>,
    turns: Vec<TurnNow>,
) -> impl FnOnce(&mut TestAppContext) {
    move |cx| {
        cx.host()
            .handle::<Ask<agents_trait::Asked>>(move |asked| match asked {
                agents_trait::Query::Marks { .. } => {
                    Ok(agents_trait::Reply::Marks(agents_trait::PageRows {
                        items: works.iter().map(Open::of).collect(),
                        next: None,
                    }))
                }
                agents_trait::Query::Unanswered { .. } => {
                    Ok(agents_trait::Reply::Unanswered(Vec::new()))
                }
                agents_trait::Query::Turns { conversations } => Ok(agents_trait::Reply::Turns(
                    (turns.iter())
                        .filter(|turn| conversations.contains(&turn.conversation))
                        .map(Open::of)
                        .collect(),
                )),
                agents_trait::Query::Drafts { .. } => Ok(agents_trait::Reply::Drafts(Vec::new())),
                agents_trait::Query::Feeds { .. } => Ok(agents_trait::Reply::Feeds(Vec::new())),
                agents_trait::Query::Origins { .. } => Ok(agents_trait::Reply::Origins(empty())),
                _ => panic!("unexpected question of agents"),
            });
    }
}

#[test]
fn a_mark_stands_beside_the_message_it_answers() {
    let thinking = work(41, Some(2), ActivityState::Preparing);
    let (cx, _view, _) = opened_with(answering(vec![thinking.clone()]));
    assert!(cx.find(&beside("m2", &thinking)).is_some());
    assert!(cx.has_text("ada ·") && cx.has_text("thinking"));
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
    let thinking = work(41, Some(2), ActivityState::Preparing);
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
    let writing = work(42, None, ActivityState::Answering);
    let (cx, _view, _) = opened_with(answering(vec![writing.clone()]));
    assert!(cx.find(&at_end(&writing)).is_some());
    assert!(cx.has_text("ada ·") && cx.has_text("writing"));
}

#[test]
fn one_conversation_working_here_and_held_in_a_thread_not_drawn_stands_twice_at_the_end() {
    let writing = work(41, None, ActivityState::Answering);
    let held = work(41, Some(99), ActivityState::Held);
    let both = vec![writing.clone(), held.clone()];
    let (cx, _view, _) = opened_with(answering(both));
    for mark in [at_end(&writing), at_end(&held)] {
        assert!(cx.find(&mark).is_some(), "{mark}: {:?}", cx.texts());
    }
    assert!(cx.has_text("ada ·") && cx.has_text("writing"));
    assert!(cx.has_text("received, waiting its turn"));
}

#[test]
fn a_mark_running_a_tool_says_which_in_words_and_how_many_the_turn_used() {
    let running = work(43, Some(99), ActivityState::Tools);
    let turns = vec![TurnNow {
        conversation: 43,
        tools: 2,
        latest: "naming the thread".into(),
        kind: None,
        icon: Default::default(),
        is_on_its_way: Default::default(),
    }];
    let (cx, _view, _) = opened_with(answering_with(vec![running.clone()], turns));
    assert!(cx.find(&at_end(&running)).is_some());
    assert!(
        cx.has_text("naming the thread · tool 2"),
        "texts={:?}",
        cx.texts()
    );
}

#[test]
fn pressing_a_mark_opens_the_agent_s_conversation_beside_it() {
    let writing = work(41, Some(2), ActivityState::Answering);
    let (mut cx, _view, _) = opened_with(answering(vec![writing.clone()]));
    cx.simulate_click(&beside("m2", &writing));
    cx.run_until_parked();
    let opened = cx.host().visited(view::methods::LinkPlace::Beside);
    assert_eq!(opened.len(), 1, "{opened:?}");
    assert!(opened[0].contains("/agents/8/"), "{opened:?}");
    assert!(opened[0].ends_with("41"), "{opened:?}");
}

#[test]
fn no_work_draws_no_mark_and_no_end_row() {
    let (cx, _view, _) = opened();
    assert!(cx.find("chat-working-end-Timeline").is_none());
    assert!(!cx.has_text("thinking"));
}

#[test]
fn a_deleted_message_draws_no_mark_and_its_work_stands_once_at_the_end() {
    let talk = Talk::new();
    talk.rows.borrow_mut()[1].deleted = true;
    let writing = work(41, Some(2), ActivityState::Answering);
    let (cx, _view, _) = open_on(talk, answering(vec![writing.clone()]));
    assert!(cx.find(&beside("m2", &writing)).is_none());
    assert!(cx.find(&at_end(&writing)).is_some());
}

fn worn(cx: &TestAppContext, message: &str) -> Vec<u64> {
    pictured(cx, &format!("chat-message-{message}-avatar"))
}

fn pictured(cx: &TestAppContext, face: &str) -> Vec<u64> {
    fn pictures(node: &view::wire::Node) -> Vec<u64> {
        match node {
            view::wire::Node::Image { hash, .. } => vec![*hash],
            _ => node.children().iter().flat_map(pictures).collect(),
        }
    }
    pictures(cx.node(face))
}

/// eddy and an agent, ada, in a face with a picture for each look, as the network lends one.
fn with_a_lent_face(cx: &mut TestAppContext) {
    use identity::Look::{Asking, Asleep, Glad, Stuck, Working, WorkingOn};
    let picture = |byte| program::abi::BlobId::Sha256([byte; 32]);
    let looks = [Asleep, Working, WorkingOn, Asking, Glad, Stuck];
    let looks = (2..).zip(looks).map(|(byte, look)| {
        Open::of(&identity::Shown {
            look,
            picture: picture(byte),
        })
    });
    let people = [person(7, "eddy"), super::debug::agent()];
    let ada = identity::Face {
        avatar: Some(picture(1)),
        looks: abi::open::Later(looks.collect()),
        ..people[1].face()
    };
    let faces = [people[0].face(), ada];
    cx.host()
        .handle::<Ask<Identity>>(move |query| match identity::mock::found(&faces, &query) {
            Some(reply) => Ok(reply),
            None => in_the_roster(&people, query),
        });
    cx.host().handle::<view::methods::BlobGet>(|id| {
        let named = [b"\x89PNG\r\n\x1a\n".as_slice(), id.as_bytes()];
        Ok(Some(named.concat()))
    });
}

#[test]
fn an_agents_newest_face_sleeps_until_it_is_called_and_again_once_its_work_is_over() {
    for touch in [false, true] {
        let talk = Talk::new();
        *talk.rows.borrow_mut() = vec![
            row(1, 8, "the first"),
            row(2, 7, "a question"),
            row(3, 8, "the answer"),
            row(4, 7, "and one more"),
        ];
        let works = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let marks = works.clone();
        let (mut cx, _view, _) = open_on(talk, move |cx| {
            with_a_lent_face(cx);
            cx.host()
                .handle::<Ask<agents_trait::Asked>>(move |asked| match asked {
                    agents_trait::Query::Marks { .. } => {
                        Ok(agents_trait::Reply::Marks(agents_trait::PageRows {
                            items: marks.borrow().iter().map(Open::of).collect(),
                            next: None,
                        }))
                    }
                    agents_trait::Query::Unanswered { .. } => {
                        Ok(agents_trait::Reply::Unanswered(Vec::new()))
                    }
                    agents_trait::Query::Turns { .. } => Ok(agents_trait::Reply::Turns(Vec::new())),
                    agents_trait::Query::Drafts { .. } => {
                        Ok(agents_trait::Reply::Drafts(Vec::new()))
                    }
                    agents_trait::Query::Feeds { .. } => Ok(agents_trait::Reply::Feeds(Vec::new())),
                    agents_trait::Query::Origins { .. } => {
                        Ok(agents_trait::Reply::Origins(empty()))
                    }
                    _ => panic!("unexpected question of agents"),
                });
        });
        cx.simulate_touch(touch);
        cx.run_until_parked();
        let node = cx.host().stand::<agents_trait::Asked>();
        let moves = |cx: &TestAppContext| {
            ["swells", "works-on", "glad"].map(|part| cx.find(part).is_some())
        };
        let awake = worn(&cx, "m1");
        assert_eq!(awake.len(), 1, "touch {touch}");
        assert_ne!(worn(&cx, "m3"), awake, "asleep, touch {touch}");
        assert_eq!(moves(&cx), [false; 3], "it slept already, touch {touch}");

        *works.borrow_mut() = vec![work(41, Some(4), ActivityState::Preparing)];
        node.moved();
        cx.run_until_parked();
        assert_eq!(moves(&cx), [true, true, false], "called, touch {touch}");
        assert_eq!(worn(&cx, "m1"), awake, "touch {touch}");

        works.borrow_mut().clear();
        node.moved();
        cx.run_until_parked();
        assert_eq!(moves(&cx), [false, false, true], "done, touch {touch}");
    }
}

#[test]
fn an_agents_card_wears_what_its_newest_face_does_whichever_face_is_pressed() {
    for touch in [false, true] {
        let pressed = |works: Vec<agents_trait::Mark>| {
            let talk = Talk::new();
            *talk.rows.borrow_mut() = vec![
                row(1, 8, "the first"),
                row(2, 7, "a question"),
                row(3, 8, "the answer"),
            ];
            let (mut cx, _view, _) = open_on(talk, |cx| {
                with_a_lent_face(cx);
                answering(works)(cx);
            });
            cx.simulate_touch(touch);
            cx.run_until_parked();
            cx.simulate_click("chat-message-m1-avatar");
            cx.run_until_parked();
            [
                worn(&cx, "m1"),
                worn(&cx, "m3"),
                pictured(&cx, "chat-card-avatar"),
            ]
        };
        let [awake, asleep, card] = pressed(Vec::new());
        assert_ne!(awake, asleep, "touch {touch}");
        assert_eq!(card, asleep, "touch {touch}");
        let [.., card] = pressed(vec![work(41, Some(3), ActivityState::Tools)]);
        assert_ne!(card, asleep, "at work, touch {touch}");
    }
}

#[test]
fn a_turn_moving_lowers_only_its_mark_and_the_new_line_pushes_the_last_one_out() {
    let thinking = work(41, Some(2), ActivityState::Tools);
    let turns = std::rc::Rc::new(std::cell::RefCell::new(vec![TurnNow {
        conversation: 41,
        tools: 1,
        latest: "reading code".into(),
        kind: None,
        icon: Default::default(),
        is_on_its_way: Default::default(),
    }]));
    let answered = turns.clone();
    let works = [thinking.clone()];
    let (mut cx, _view, _) = opened_with(move |cx| {
        cx.host()
            .handle::<Ask<agents_trait::Asked>>(move |asked| match asked {
                agents_trait::Query::Marks { .. } => {
                    Ok(agents_trait::Reply::Marks(agents_trait::PageRows {
                        items: works.iter().map(Open::of).collect(),
                        next: None,
                    }))
                }
                agents_trait::Query::Unanswered { .. } => {
                    Ok(agents_trait::Reply::Unanswered(Vec::new()))
                }
                agents_trait::Query::Turns { .. } => {
                    let turns = answered.borrow().iter().map(Open::of).collect();
                    Ok(agents_trait::Reply::Turns(turns))
                }
                agents_trait::Query::Drafts { .. } => Ok(agents_trait::Reply::Drafts(Vec::new())),
                agents_trait::Query::Feeds { .. } => Ok(agents_trait::Reply::Feeds(Vec::new())),
                agents_trait::Query::Origins { .. } => Ok(agents_trait::Reply::Origins(empty())),
                _ => panic!("unexpected question of agents"),
            });
    });
    cx.simulate_touch(true);
    cx.simulate_resize(390., 640.);
    cx.run_until_parked();
    cx.memo_checks(false);
    let node = cx.host().stand::<agents_trait::Asked>();
    for tools in 2..5 {
        turns.borrow_mut()[0].tools = tools;
        node.moved();
        let drawn: Vec<String> = cx.drawn_until_parked().into_iter().collect();
        let shown = format!("reading code · tool {tools}");
        assert!(cx.has_text(&shown), "texts={:?}", cx.texts());
        let last = format!("reading code · tool {}", tools - 1);
        assert!(cx.has_text(&last), "texts={:?}", cx.texts());
        assert_eq!(drawn, ["chat-message-m2-marks"]);
    }
}

#[test]
fn a_tool_the_mark_does_not_say_draws_nothing_and_stands_once_it_does() {
    let state = std::rc::Rc::new(std::cell::RefCell::new(ActivityState::Preparing));
    let turns = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let (stands, answered) = (state.clone(), turns.clone());
    let (mut cx, _view, _) = opened_with(move |cx| {
        cx.host()
            .handle::<Ask<agents_trait::Asked>>(move |asked| match asked {
                agents_trait::Query::Marks { .. } => {
                    Ok(agents_trait::Reply::Marks(agents_trait::PageRows {
                        items: vec![Open::of(&work(41, Some(2), *stands.borrow()))],
                        next: None,
                    }))
                }
                agents_trait::Query::Unanswered { .. } => {
                    Ok(agents_trait::Reply::Unanswered(Vec::new()))
                }
                agents_trait::Query::Turns { .. } => {
                    let turns = answered.borrow().iter().map(Open::of).collect();
                    Ok(agents_trait::Reply::Turns(turns))
                }
                agents_trait::Query::Drafts { .. } => Ok(agents_trait::Reply::Drafts(Vec::new())),
                agents_trait::Query::Feeds { .. } => Ok(agents_trait::Reply::Feeds(Vec::new())),
                agents_trait::Query::Origins { .. } => Ok(agents_trait::Reply::Origins(empty())),
                _ => panic!("unexpected question of agents"),
            });
    });
    let node = cx.host().stand::<agents_trait::Asked>();
    let block = |cx: &mut TestAppContext| {
        node.moved();
        cx.run_until_parked();
    };
    let drawn = cx.renders();
    for tools in 1..4 {
        *turns.borrow_mut() = vec![TurnNow {
            conversation: 41,
            tools,
            latest: "reading code".into(),
            kind: None,
            icon: Default::default(),
            is_on_its_way: Default::default(),
        }];
        block(&mut cx);
        assert!(cx.has_text("thinking"));
        assert_eq!(cx.renders(), drawn, "a mark that says thinking drew");
    }
    *state.borrow_mut() = ActivityState::Tools;
    block(&mut cx);
    assert!(cx.has_text("reading code · tool 3"), "{:?}", cx.texts());
    assert_eq!(cx.renders(), drawn + 1, "the tool stands at the first draw");
}
