//! The same conversation embedded with the work that belongs to it, whether or not it has a turn here.
use super::*;
use agents_trait::AskedIn;
use conversations::Principal;
use conversations::frame::{AtTheEnd, First, Helped, MORE_SESSIONS, Rests};
use view::methods::{ChainHeads, FrameTell, Head};
use view::wire::{ListAlignment, Node};

fn here(conversations: &[u64]) -> AtTheEnd {
    AtTheEnd {
        conversations: conversations.to_vec(),
        first: Some(First {
            agent: 8,
            rests: Some(Rests {
                said: "Waiting on review".into(),
                since: Some(at_minute(3)),
                opens: Some(cards::comment_link("9")),
            }),
        }),
        ..AtTheEnd::default()
    }
}

impl Seen {
    fn flow(&mut self, end: AtTheEnd, phone: bool) {
        self.framed(Given {
            full_width: phone,
            said_alone: true,
            at_the_end: Some(end),
            ..Given::default()
        });
    }

    fn passes(&mut self, minute: u64) {
        let head = Head {
            time: at_minute(minute),
            ..Head::default()
        };
        self.cx.host().stream::<ChainHeads>().send(head);
        self.cx.run_until_parked();
    }
}

/// What a session does whose turn is over while what it called goes on, last heard of at `moved`.
fn waits_for(conversation: u64, what: &str, moved: u64) -> Now {
    Now {
        does: Some(ActivityState::Waiting),
        moved: Some(at_minute(moved)),
        ..agents_trait::mock::turned(conversation, 0, what)
    }
}

/// An agent that started a build two minutes past eight and heard of it a minute later. Its turn ended.
fn builds() -> Agent {
    let agent = Agent::at_work(ActivityState::Tools, its_steps());
    {
        let mut works = agent.0.borrow_mut();
        works.state = None;
        works.frame(41, 2, vec![does("build", "running a build")]);
        works.frame(41, 3, Vec::new());
        works.sessions.push(Work {
            asked: Some(AskedIn {
                place: Stood {
                    at: at(),
                    is_a_room: false,
                },
                seq: 1,
                by: Principal::Account(7),
            }),
            ..Work::of(8, 41)
        });
        works.turns.push(waits_for(41, "running a build", 3));
    }
    agent
}

#[test]
fn a_build_outliving_its_turn_follows_even_the_first_words_from_the_top() {
    for phone in [false, true] {
        let notice = vec![said_alone::notice(1)];
        for (rows, since) in [(asked(), true), (vec![], false), (notice, false)] {
            let agent = builds();
            if !since {
                agent.0.borrow_mut().sessions[0].asked = None;
            }
            let mut seen = agent.seen_in(rows, phone, false);
            seen.flow(here(&[41]), phone);
            let list = seen.cx.find("chat-message-rows").and_then(list_in);
            assert!(matches!(
                list,
                Some(Node::List {
                    alignment: ListAlignment::Top,
                    following_tail: true,
                    ..
                })
            ));
            for words in ["ada", "Reading code", "Searching code", "Running a build"] {
                seen.says(words);
            }
            assert_eq!(says(&seen.cx, "Working since 8:00 AM"), since);
            assert_eq!(says(&seen.cx, "Working since"), since);
            seen.never_says("Waiting on review");
            seen.never_says("No messages yet");
            seen.never_says("tool");
            seen.presses("work-of-8");
            assert!(seen.cx.host().visited(LinkPlace::Beside)[0].ends_with("41"));
            seen.goes_on(|works| {
                works.sessions.clear();
                works.turns.clear();
            });
            seen.never_says("Running a build");
            seen.says("Waiting on review since 8:03 AM");
        }
    }
}

#[test]
fn what_goes_on_past_its_day_says_that_day_and_how_long_the_last_step_runs() {
    let agent = builds();
    agent.0.borrow_mut().turns = vec![waits_for(41, "running a build", 300)];
    let mut seen = agent.seen_in(asked(), false, false);
    seen.flow(here(&[41]), false);
    seen.never_says("hours");
    seen.passes(26 * 60);
    seen.says("Working since 15 Jan 2027 8:00 AM");
    seen.says("26 hours");
}

#[test]
fn a_build_runs_since_its_call_though_its_agent_spoke_and_was_told_of_it_after_that() {
    for phone in [false, true] {
        let agent = builds();
        agent.0.borrow_mut().frame(41, 4, posts(ANSWER));
        let mut rows = asked();
        rows.push(answered(2, ANSWER, 4, "The build runs."));
        let mut seen = agent.seen_in(rows, phone, false);
        seen.flow(here(&[41]), phone);
        seen.passes(26);
        seen.says("Working since 8:04 AM");
        seen.says("Running a build");
        seen.says("24 minutes");
        seen.never_says("Searching code");
        seen.goes_on(|works| {
            works.frame(41, 26, vec![back("build", Vec::new())]);
            works.turns.clear();
        });
        seen.says("Thinking");
        seen.never_says("Running a build");
        seen.never_says("24 minutes");
    }
}

#[test]
fn the_owner_keeps_its_place_on_stopping_and_while_waiting_for_another_agent() {
    for phone in [false, true] {
        let agent = Agent::at_work(ActivityState::Stopped, its_steps());
        {
            let mut works = agent.0.borrow_mut();
            works.sessions.push(Work::of(12, 42));
            works
                .turns
                .push(agents_trait::mock::turned(42, 1, "reviewing code"));
        }
        let mut seen = agent.seen_in(asked(), phone, false);
        if phone {
            seen.cx.simulate_resize(320., 540.);
        }
        seen.flow(here(&[41, 42]), phone);
        seen.says("Stopped");
        seen.says("The model did not answer.");
        seen.says("Reviewing code");
        seen.presses("work-of-8-again");
        assert!(seen.cx.host().visited(LinkPlace::Beside)[0].ends_with("41"));
        seen.goes_on(|works| works.state = None);
        seen.never_says("Stopped");
        seen.never_says("Reading code");
        seen.says("Waiting on review since 8:03 AM");
        seen.says("Reviewing code");
        let text = seen.cx.texts().concat();
        assert!(text.find("Waiting on review").unwrap() < text.find("Reviewing code").unwrap());
        seen.presses("work-rests");
        assert_eq!(
            seen.cx.host().visited(LinkPlace::Beside).last(),
            Some(&cards::comment_link("9"))
        );
    }
}

#[test]
fn another_agent_says_how_long_it_does_a_thing_and_nothing_where_that_is_not_known() {
    for phone in [false, true] {
        let agent = builds();
        {
            let mut works = agent.0.borrow_mut();
            works.sessions.push(Work::of(12, 42));
            works.turns.push(Now {
                moved: Some(at_minute(16)),
                ..agents_trait::mock::turned(42, 0, "reading a file")
            });
        }
        let mut seen = agent.seen_in(asked(), phone, false);
        seen.flow(here(&[41, 42]), phone);
        seen.passes(26);
        seen.says("Reading a file");
        seen.says("10 minutes");
        seen.goes_on(|works| works.turns[1] = waits_for(42, "reading a file", 16));
        seen.says("Reading a file");
        seen.never_says("10 minutes");
    }
}

#[test]
fn nobody_stands_at_the_end_before_the_embedder_knows_whose_work_it_is() {
    let agent = builds();
    agent.0.borrow_mut().state = Some(ActivityState::Tools);
    let mut seen = agent.seen_in(asked(), false, false);
    seen.flow(AtTheEnd::default(), false);
    assert!(!seen.shows("work-of-8"));
    seen.flow(here(&[41]), false);
    assert!(seen.shows("work-of-8"));
}

#[test]
fn the_owners_line_is_laid_before_its_words_are_known_and_as_tall_as_with_them() {
    for phone in [false, true] {
        let unread = AtTheEnd {
            first: Some(First {
                agent: 8,
                rests: Some(Rests::default()),
            }),
            ..AtTheEnd::default()
        };
        let mut stops = here(&[41]);
        let first = stops.first.as_mut().and_then(|first| first.rests.as_mut());
        first.unwrap().opens = None;
        let agent = builds();
        {
            let mut works = agent.0.borrow_mut();
            works.sessions.clear();
            works.turns.clear();
        }
        let mut seen = agent.seen_in(asked(), phone, false);
        let height = |seen: &Seen| {
            let style = seen.cx.node("work-rests").style();
            seen.cx.styles()[style.expect("the line has its height")]
                .min_size
                .height
        };
        seen.flow(unread, phone);
        assert!(seen.shows("work-of-8"));
        seen.never_says("Waiting on review");
        let laid = height(&seen);
        assert!(laid.is_some());
        for known in [here(&[41]), stops] {
            seen.flow(known, phone);
            seen.says("Waiting on review since 8:03 AM");
            assert_eq!(height(&seen), laid);
        }
    }
}

#[test]
fn the_owner_stands_with_nothing_said_while_it_is_read_whether_the_conversation_is_sealed() {
    let talk = Talk::new();
    talk.rows.replace(asked());
    let agent = builds();
    agent.0.borrow_mut().state = Some(ActivityState::Tools);
    let is_out = std::rc::Rc::new(std::cell::Cell::new(true));
    let (held, answering, works) = (is_out.clone(), talk.clone(), agent.0.clone());
    let (cx, view, talk) = open_on(talk, move |cx| {
        linked::Works::default().serve(cx);
        debug::with_agent(cx);
        cx.host()
            .handle::<Ask<agents_trait::Asked>>(move |asked| works.borrow_mut().answer(asked));
        cx.host()
            .handle_or_hold::<Ask<::conversations::Conversations>>(move |query| {
                let asks_the_seal = matches!(query, conversations::Query::Sealing { .. });
                let answers = !(held.get() && asks_the_seal);
                answers.then(|| Ok(answering.answer(query)))
            });
    });
    let mut seen = Seen {
        cx,
        view,
        talk,
        agent,
    };
    seen.flow(here(&[41]), false);
    assert!(seen.shows("work-of-8") & seen.shows("work-rests"));
    seen.never_says("Waiting on review");
    seen.never_says("Running a build");
    is_out.set(false);
    seen.cx
        .host()
        .answer_held::<Ask<::conversations::Conversations>>();
    seen.cx.run_until_parked();
    seen.says("Running a build");
    assert!(!seen.shows("work-rests"));
}

#[test]
fn an_answer_being_written_stands_for_its_own_session_and_for_no_other_of_that_agent() {
    for phone in [false, true] {
        let agent = builds();
        {
            let mut works = agent.0.borrow_mut();
            works.state = Some(ActivityState::Answering);
            works.draft = Some("Both are");
            works.turns.clear();
        }
        let mut seen = agent.seen_in(asked(), phone, false);
        seen.flow(here(&[41]), phone);
        seen.says("Both are");
        assert!(!seen.shows("work-of-8"));
        seen.goes_on(|works| {
            works.sessions.push(Work::of(8, 51));
            let turn = agents_trait::mock::turned(51, 2, "reading pages");
            works.turns.push(turn);
        });
        seen.flow(here(&[41, 51]), phone);
        for words in ["Both are", "2 sessions", "Reading pages"] {
            seen.says(words);
        }
    }
}

#[test]
fn only_the_newest_page_for_the_one_agent_with_steps_then_only_what_came_after() {
    let agent = builds();
    for minute in 3..203 {
        agent.0.borrow_mut().frame(41, minute, vec![asks()]);
    }
    let mut seen = agent.seen_in(asked(), false, false);
    seen.flow(here(&[41]), false);
    seen.never_says("Reading code");
    seen.says("Running a build");
    {
        let works = agent.0.borrow();
        assert_eq!(works.pages.len(), 1);
        assert!(works.pages[0].limit() < 207);
        assert_eq!(works.read_on_from, [1]);
    }
    seen.goes_on(|works| {
        works.frame(41, 203, vec![does("c", "reading pages")]);
        works.frame(41, 203, vec![back("c", Vec::new())]);
    });
    seen.says("Reading pages");
    let read = agent.0.borrow().read_on_from.len();
    assert_eq!(agent.0.borrow().read_on_from.last(), Some(&208));
    seen.goes_on(|works| {
        works.frame(41, 204, vec![does("d", "opening a picture")]);
        works.frame(41, 204, vec![back("d", Vec::new())]);
    });
    seen.says("Opening a picture");
    let works = agent.0.borrow();
    assert!(works.read_on_from[read..].iter().all(|from| *from >= 208));
    assert_eq!(works.read_on_from.last(), Some(&210));
    assert!(works.pages.iter().all(|page| page.limit() < 207));
}

#[test]
fn one_line_per_agent_and_a_press_lists_its_sessions_not_the_owners() {
    for phone in [false, true] {
        let agent = builds();
        {
            let mut works = agent.0.borrow_mut();
            works.state = Some(ActivityState::Tools);
            works.sessions.push(Work {
                topic: Some("Review the words".into()),
                is_at_work: false,
                ..Work::of(12, 42)
            });
            works.sessions.push(Work {
                topic: Some("Check the shape".into()),
                ..Work::of(12, 43)
            });
            works
                .turns
                .push(agents_trait::mock::turned(43, 5, "reading a file"));
            works.sessions.extend([
                Work::of(13, 44),
                Work::of(14, 45),
                Work::of(15, 46),
                Work::of(15, 47),
            ]);
        }
        let mut seen = agent.seen_in(asked(), phone, false);
        seen.flow(here(&[41, 42, 43, 44, 45, 46, 47]), phone);
        seen.says("Reading a file");
        seen.says("2 sessions");
        seen.says("2 more at work");
        assert!(!seen.shows("work-of-15"));
        seen.presses("work-of-12");
        assert!(!seen.shows("session-41"));
        seen.says("Searching code");
        let text = seen.cx.texts().concat();
        assert!(text.find("Check the shape").unwrap() < text.find("Review the words").unwrap());
        seen.never_says("Stopped");
        seen.never_says("Resting");
        seen.presses("session-42");
        assert!(seen.cx.host().visited(LinkPlace::Beside)[0].ends_with("42"));
        seen.presses("work-of-12");
        seen.never_says("Review the words");
        seen.presses("others-at-work");
        seen.presses("work-of-15");
        assert!(seen.shows("session-46"));
        seen.presses("session-47");
        assert!(
            seen.cx
                .host()
                .visited(LinkPlace::Beside)
                .last()
                .unwrap()
                .ends_with("47")
        );
        seen.presses("work-of-15");
        assert!(!seen.shows("session-46"));
        seen.presses("work-of-8");
        assert!(
            seen.cx
                .host()
                .visited(LinkPlace::Beside)
                .last()
                .unwrap()
                .ends_with("41")
        );
    }
}

#[test]
fn an_incomplete_list_does_not_take_the_first_session_for_the_only_one() {
    let agent = builds();
    let mut seen = agent.seen_in(asked(), true, false);
    seen.cx.host().handle::<FrameTell>(|_| Ok(()));
    seen.flow(
        AtTheEnd {
            more: true,
            ..here(&[41])
        },
        true,
    );
    seen.presses("work-of-8");
    assert!(seen.cx.host().visited(LinkPlace::Beside).is_empty());
    assert!(seen.shows("session-41"));
    assert!(!seen.shows("work-steps"));
    seen.presses("more-sessions");
    let requests = seen.cx.host().requests::<FrameTell>();
    assert!(requests.iter().any(|request| request.kind == MORE_SESSIONS));
    seen.goes_on(|works| works.sessions.push(Work::of(8, 51)));
    seen.flow(here(&[41, 51]), true);
    seen.says("2 sessions");
    seen.presses("session-51");
    assert!(seen.cx.host().visited(LinkPlace::Beside)[0].ends_with("51"));
    seen.goes_on(|works| works.sessions.truncate(1));
    seen.flow(here(&[41]), true);
    seen.says("Running a build");
    assert!(!seen.shows("session-41"));
    assert!(seen.shows("work-steps"));
}

fn answered_here() -> (Agent, Vec<MsgRow>) {
    let agent = Agent::at_work(ActivityState::Tools, its_steps());
    {
        let mut works = agent.0.borrow_mut();
        works.state = None;
        works.frame(41, 4, posts(ANSWER));
    }
    let mut rows = asked();
    rows.push(MsgRow {
        time: at_minute(2),
        ..said_alone::notice(2)
    });
    rows.push(answered(3, ANSWER, 4, "Both are sent."));
    (agent, rows)
}

#[test]
fn an_answer_waits_for_the_recorded_count_and_only_its_press_reads_the_steps() {
    for phone in [false, true] {
        let (agent, rows) = answered_here();
        let mut seen = agent.seen_in(rows, phone, false);
        seen.flow(here(&[41]), phone);
        let key = of_answer(ANSWER, "steps");
        assert!(!seen.shows(&key));
        assert_eq!(
            agent.0.borrow().counted,
            [Stretch {
                conversation: 41,
                since: Since::Time(at_minute(0)),
                to: Some(ANSWER.into())
            }]
        );
        seen.goes_on(|works| {
            works.counts.insert(ANSWER.into(), 3);
        });
        seen.says("3 steps in 4 minutes");
        assert!(agent.0.borrow().pages.is_empty());
        seen.never_says("Reading code");
        seen.presses(&key);
        seen.says("3 steps in 4 minutes");
        seen.says("Reading code");
        seen.says("Searching code");
        seen.presses(&of_answer(ANSWER, "log"));
        assert!(seen.cx.host().visited(LinkPlace::Beside)[0].ends_with("41"));
        seen.presses(&key);
        seen.presses(&key);
        assert_eq!(agent.0.borrow().pages.len(), 1);
    }
}

#[test]
fn steps_that_were_refused_are_asked_for_again_as_they_are_opened_anew_and_hold_up_no_other() {
    const LATER: &str = "harness-41-later";
    let (agent, mut rows) = answered_here();
    {
        let mut works = agent.0.borrow_mut();
        works.frame(41, 5, vec![does("c", "writing a file")]);
        works.frame(41, 5, vec![back("c", Vec::new())]);
        works.frame(41, 6, posts(LATER));
        works.counts = [(ANSWER.into(), 2), (LATER.into(), 1)].into();
        works.refuses = true;
    }
    rows.push(answered(4, LATER, 6, "And the third."));
    let mut seen = agent.seen_in(rows, false, false);
    seen.flow(here(&[41]), false);
    let (first, later) = (of_answer(ANSWER, "steps"), of_answer(LATER, "steps"));
    seen.presses(&first);
    assert!(seen.shows(&of_answer(ANSWER, "log")));
    seen.never_says("Reading code");
    agent.0.borrow_mut().refuses = false;
    seen.presses(&later);
    seen.says("Writing a file");
    seen.never_says("Reading code");
    seen.presses(&first);
    seen.presses(&first);
    seen.says("Reading code");
}

#[test]
fn no_fold_or_history_walk_for_zero_steps_or_a_provider_without_counts() {
    for unsupported in [false, true] {
        let (agent, rows) = answered_here();
        agent.0.borrow_mut().counts.insert(ANSWER.into(), 0);
        agent.0.borrow_mut().tells_nothing = unsupported;
        let mut seen = agent.seen_in(rows, false, false);
        seen.flow(here(&[41]), false);
        seen.says("Both are sent.");
        assert!(!seen.shows(&of_answer(ANSWER, "steps")));
        assert!(agent.0.borrow().pages.is_empty());
    }
}

#[test]
fn finishing_replaces_work_with_who_helped_and_a_press_leads_to_their_part() {
    for phone in [false, true] {
        let agent = builds();
        let mut seen = agent.seen_in(asked(), phone, false);
        seen.flow(here(&[41]), phone);
        let link = cards::comment_link("9");
        seen.flow(
            AtTheEnd {
                finished: true,
                helped: vec![Helped {
                    agent: 8,
                    said: "Reviewed".into(),
                    opens: link.clone(),
                }],
                ..AtTheEnd::default()
            },
            phone,
        );
        seen.never_says("Running a build");
        seen.says("ada helped");
        seen.never_says("Reviewed");
        seen.presses("work-helped");
        seen.says("Reviewed");
        seen.presses("helped-8");
        assert_eq!(seen.cx.host().visited(LinkPlace::Beside), [link]);
    }
}
