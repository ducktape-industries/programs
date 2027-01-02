//! An agent's mark against the fake host: beside the message it answers, at the end when it
//! answers none, saying what its turn is doing, and opening the agent's conversation when pressed.
use super::*;
use agents_trait::mock::{Mark, turned};
use agents_trait::{ActivityState, Now};
use view::testing::drawn_px;

fn work(conversation: u64, root: Option<u64>, state: ActivityState) -> Mark {
    Mark {
        conversation,
        agent: 8,
        at: at().threaded(root),
        state,
    }
}

pub(super) fn beside(message: &str, mark: &Mark) -> String {
    let key = working_view::mark_key(&mark.work());
    format!("chat-message-{message}-mark-{key}")
}

pub(super) fn at_end(mark: &Mark) -> String {
    format!("chat-working-{}", working_view::mark_key(&mark.work()))
}

fn answering(marks: Vec<Mark>) -> impl FnOnce(&mut TestAppContext) {
    answering_with(marks, vec![])
}

fn answering_with(marks: Vec<Mark>, now: Vec<Now>) -> impl FnOnce(&mut TestAppContext) {
    answering_as_it_goes(Rc::new(RefCell::new(marks)), now)
}

pub(super) fn answering_as_it_goes(
    marks: Rc<RefCell<Vec<Mark>>>,
    now: Vec<Now>,
) -> impl FnOnce(&mut TestAppContext) {
    move |cx| {
        agents_are_at(cx, move || Agents {
            marks: marks.borrow().clone(),
            now: now.clone(),
            ..Agents::default()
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
fn the_mark_of_an_agent_that_stopped_is_red_and_of_one_at_work_is_not() {
    let thinking = work(41, Some(2), ActivityState::Preparing);
    let stopped = work(42, Some(2), ActivityState::Stopped);
    for touch in [false, true] {
        let marks = vec![thinking.clone(), stopped.clone()];
        let (mut cx, view, _) = opened_with(answering(marks));
        if touch {
            cx.simulate_touch(true);
            cx.simulate_resize(390., 640.);
            cx.run_until_parked();
        }
        let theme = cx.update(&view, |_, _, cx| *cx.global::<Theme>());
        let ink = |mark: &Mark| cx.style(&beside("m2", mark)).text.color;
        assert_eq!(ink(&stopped), Some(theme.danger), "touch {touch}");
        assert_eq!(ink(&thinking), Some(theme.highlight), "touch {touch}");
    }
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
    let turns = vec![turned(43, 2, "naming the thread")];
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

pub(super) const THE_END: &str = "chat-working-end-Timeline";

#[test]
fn the_first_reply_leaves_no_empty_row_below_open_thread() {
    use super::arriving::{comes, field_and_send, filling_its_screen, general};

    for (touch, width) in [(false, 490.), (true, 390.)] {
        let (mut cx, _view, talk) = filling_its_screen(touch);
        cx.simulate_resize(width, 640.);
        cx.run_until_parked();
        let (field, send) = field_and_send(touch);
        cx.simulate_input(&field, "which pier?");
        cx.simulate_click(&send);
        cx.run_until_parked();
        let posted = talk.posted.borrow().iter().find_map(|op| match op {
            conversations::Op::Post { message_id, .. } => Some(message_id.clone()),
            _ => None,
        });
        let post = posted.expect("the words were posted");
        let question = MsgRow {
            message_id: post.clone(),
            ..row(4, 7, "which pier?")
        };
        comes(&mut cx, &talk, question);
        let writing = Mark {
            at: general(),
            ..work(42, None, ActivityState::Answering)
        };
        let works = Rc::new(RefCell::new(vec![writing.clone()]));
        answering_as_it_goes(works.clone(), Vec::new())(&mut cx);
        let agent = cx.host().stand::<agents_trait::Asked>();
        agent.moved();
        cx.run_until_parked();
        assert!(cx.find(&at_end(&writing)).is_some(), "width {width}");

        talk.replies.borrow_mut().push(MsgRow {
            root_key: general().root_key(),
            thread: Some(4),
            ..row(5, 8, "the south pier")
        });
        moved(&mut cx);
        let replies = format!("chat-message-{post}-replies");
        assert!(cx.find(&replies).is_some(), "width {width}");
        works.borrow_mut().clear();
        agent.moved();
        cx.run_until_parked();
        assert!(cx.find(THE_END).is_none(), "width {width}");

        let thinking = Mark {
            at: general().threaded(Some(4)),
            ..work(43, Some(4), ActivityState::Preparing)
        };
        works.borrow_mut().push(thinking.clone());
        agent.moved();
        cx.run_until_parked();
        assert!(
            cx.find(&beside(&post, &thinking)).is_some(),
            "width {width}"
        );
        assert!(cx.find(&replies).is_some(), "width {width}");
        assert!(cx.find(THE_END).is_none(), "width {width}");
    }
}

#[test]
fn a_mark_at_the_end_begins_where_the_words_do_and_leaves_nothing_behind_as_it_goes() {
    for touch in [false, true] {
        let writing = work(42, None, ActivityState::Answering);
        let (mut cx, view, _) = opened_with(answering(vec![writing.clone()]));
        cx.simulate_touch(touch);
        cx.run_until_parked();
        let ladder = match touch {
            true => view::design::TOUCH,
            false => view::design::POINTER,
        };
        let words = view.read(|chat| {
            let columns = crate::ui::columns::Columns::of(chat, crate::Pane::Timeline, &ladder);
            drawn_px(Some(columns.words().into()))
        });
        let words = words.expect("a length");
        let laid = view::testing::laid::laid(cx.node(THE_END), cx.styles(), 900.);
        let mark = laid.place(&at_end(&writing)).expect("it is drawn");
        assert!((mark.left - words).abs() < 0.5, "touch {touch}: {mark:?}");
        let motion = cx.interactivity(&at_end(&writing)).motion.clone();
        let motion = motion.expect("it comes in");
        assert!(motion.enter.is_some() && motion.exit.is_none());
    }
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
    use identity::Known;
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
    let ada = Known {
        avatar: Some(picture(1)),
        looks: looks.collect(),
        ..Known::of(&people[1])
    };
    let known = [Known::of(&people[0]), ada];
    cx.host().handle::<Ask<Identity>>(move |query| {
        let among = |asked: &identity_role::Query| identity_role::mock::found(&known, asked);
        identity_saying(query, |asked| {
            among(asked).or_else(|| identity_role::mock::held(&people, asked))
        })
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
            agents_are_at(cx, move || Agents {
                marks: marks.borrow().clone(),
                ..Agents::default()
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
        let pressed = |works: Vec<Mark>| {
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
    let turns = std::rc::Rc::new(std::cell::RefCell::new(1));
    let answered = turns.clone();
    let works = vec![thinking.clone()];
    let (mut cx, _view, _) = opened_with(move |cx| {
        agents_are_at(cx, move || Agents {
            marks: works.clone(),
            now: vec![turned(41, *answered.borrow(), "reading code")],
            ..Agents::default()
        });
    });
    cx.simulate_touch(true);
    cx.simulate_resize(390., 640.);
    cx.run_until_parked();
    cx.memo_checks(false);
    let node = cx.host().stand::<agents_trait::Asked>();
    for tools in 2..5 {
        turns.replace(tools);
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
    let now = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let (stands, answered) = (state.clone(), now.clone());
    let (mut cx, _view, _) = opened_with(move |cx| {
        agents_are_at(cx, move || Agents {
            marks: vec![work(41, Some(2), *stands.borrow())],
            now: answered.borrow().clone(),
            ..Agents::default()
        });
    });
    let node = cx.host().stand::<agents_trait::Asked>();
    let block = |cx: &mut TestAppContext| {
        node.moved();
        cx.run_until_parked();
    };
    let drawn = cx.renders();
    for tools in 1..4 {
        now.replace(vec![turned(41, tools, "reading code")]);
        block(&mut cx);
        assert!(cx.has_text("thinking"));
        assert_eq!(cx.renders(), drawn, "a mark that says thinking drew");
    }
    *state.borrow_mut() = ActivityState::Tools;
    block(&mut cx);
    assert!(cx.has_text("reading code · tool 3"), "{:?}", cx.texts());
    assert_eq!(cx.renders(), drawn + 1, "the tool stands at the first draw");
}
