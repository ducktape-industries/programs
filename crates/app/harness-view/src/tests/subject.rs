//! One piece of an agent's work, read as a person reads it on a phone and beside the list: what it
//! is and how it stands, what was asked, what came of it and what was made, and where to write. No
//! mark of the text, no tool's refusal and no waiting word is drawn.
use super::*;
use ::store::PageResponse;
use ::store::progress::{Progress, StageMark};

const INVOICES: u64 = 42;
const ITS_PIECE: &str = "work-now-42";
const NOW_OF_IT: &str = "The **runner** is written; `eddy` tries it next.";
const CHANGE: &str = "duck://garage-0a1b2c3d/@ducktape-industries/forge/payments/change/12";

fn turn(seq: u64, said: Vec<Said>, stop: Stop) -> Frame {
    let body = Body::Turn {
        model: SONNET.into(),
        config: SNAPSHOT,
        said,
        stop,
        usage: Usage::default(),
    };
    frame(seq, body)
}

fn calls(seq: u64, tool: &str) -> Frame {
    let call = Said::ToolUse {
        id: format!("toolu_{seq}"),
        name: tool.into(),
        input: "{}".into(),
    };
    turn(seq, vec![call], Stop::ToolUse)
}

fn returns(seq: u64, of: u64, text: &str, failed: bool) -> Frame {
    let body = Body::Result {
        call: format!("toolu_{of}"),
        tool: "forge_log".into(),
        text: text.into(),
        failed,
    };
    frame(seq, body)
}

fn says(seq: u64, text: &str) -> Frame {
    turn(seq, vec![Said::Text(text.into())], Stop::EndTurn)
}

/// Scout's conversation about task 42 is these frames.
fn told(frames: Vec<Frame>) -> Net {
    let mut row = thread(
        INVOICES,
        SCOUT,
        EDDY,
        &format!("ducktape-industries/task task {INVOICES}"),
    );
    row.frames = frames.len() as u64;
    let mut net = Net::default();
    net.threads.push(row);
    net.frames
        .extend(frames.into_iter().map(|frame| (INVOICES, frame)));
    net.usage = vec![harness::UsageRecord {
        agent: SCOUT,
        conversation: INVOICES,
        ..interval_usage::sample()
    }];
    net.runs_task = true;
    net.owed = |program, _| match program {
        forge::PROGRAM => Some(ADA),
        _ => Some(EDDY),
    };
    net
}

fn asked_once() -> Vec<Frame> {
    vec![
        post(1, "Send the invoices **on time**"),
        calls(2, "forge_log"),
        returns(3, 2, "refused: no such repository", true),
        calls(4, "forge_commit"),
        returns(5, 4, CHANGE, false),
        says(6, "**Invoices** go out on the first, see `cron.rs`."),
    ]
}

fn paged<T>(items: Vec<T>) -> PageResponse<T> {
    PageResponse {
        height: 1,
        items,
        next: None,
    }
}

/// task and forge answer what their links are asked.
pub(super) fn task_answers(cx: &TestAppContext, net: &Shared) {
    let net = net.clone();
    cx.host().handle::<BlobSection>(|ask| {
        let interface = match ask.id.contains(&abi::hex(&TASK_CODE)) {
            true => program::schema::interface::<task::Task>(),
            false => program::schema::interface::<forge::Forge>(),
        };
        Ok(Some(Sectioned {
            section: Some(abi::encode(&interface)),
        }))
    });
    cx.host().handle::<NamedQuery>(move |call: Call| {
        let labelled = |path: Vec<String>, label: &str| (path, Some(label.to_owned()));
        if call.target == forge::PROGRAM {
            return Ok(match abi::decode(&call.body).expect("a forge query") {
                forge::Query::LinkPreviews(ask) => {
                    let paths = ask.paths.into_iter();
                    let labels = paths.map(|path| labelled(path, "payments #12 · Refund once"));
                    abi::encode(&forge::Reply::LinkPreviews(paged(labels.collect())))
                }
                forge::Query::LinkStandings(ask) => {
                    let stand = standings(&net.borrow(), forge::PROGRAM, ask.paths);
                    abi::encode(&forge::Reply::LinkStandings(stand))
                }
                other => panic!("forge is asked of its links: {other:?}"),
            });
        }
        Ok(match abi::decode(&call.body).expect("a task query") {
            task::Query::LinkPreviews(ask) => {
                let paths = ask.paths.into_iter();
                let labels = paths.map(|path| labelled(path, "Send invoices"));
                abi::encode(&task::Reply::LinkPreviews(paged(labels.collect())))
            }
            task::Query::LinkStandings(ask) => {
                let stand = standings(&net.borrow(), task::PROGRAM, ask.paths);
                abi::encode(&task::Reply::LinkStandings(stand))
            }
            task::Query::LinkProgress(ask) => {
                let stage = |name: &str| StageMark {
                    name: name.into(),
                    icon: None,
                    color: None,
                };
                let progress = Progress {
                    title: "Send invoices".into(),
                    who: Some(SCOUT),
                    line: NOW_OF_IT.into(),
                    stages: vec![stage("Drawing"), stage("Building")],
                    at: 1,
                    running: None,
                    over: None,
                };
                let paths = ask.paths.into_iter();
                let goes = paths.map(|path| (path, Some(abi::open::Open::of(&progress))));
                abi::encode(&task::Reply::LinkProgress(paged(goes.collect())))
            }
            other => panic!("task is asked of its links: {other:?}"),
        })
    });
}

/// The piece of work open from wherever on the page it stands: on a phone of 390 by 844, or beside
/// the list.
fn opened(net: Net, phone: bool) -> (TestAppContext, Shared) {
    let (mut cx, shared) = seated_wearing(net, EDDY, |agents| agents.wear(Look::Work));
    if phone {
        cx.simulate_touch(true);
        cx.simulate_resize(390., 844.);
    }
    let mut stands = ["opens", "asks-told", ITS_PIECE].into_iter();
    let press = stands.find(|press| cx.find(press).is_some());
    cx.simulate_click(press.expect("the work on the page"));
    cx.run_until_parked();
    (cx, shared)
}

fn in_order(cx: &TestAppContext, texts: &[&str]) {
    let drawn = cx.texts().join("\n");
    let mut rest = drawn.as_str();
    for text in texts {
        let after = rest.split_once(text).map(|(_, after)| after);
        rest = after.unwrap_or_else(|| panic!("{text} in its order: {drawn}"));
    }
}

fn draws_none(cx: &TestAppContext, marks: &[&str]) {
    let texts = cx.texts();
    for mark in marks {
        let drawn = texts.iter().any(|text| text.contains(mark));
        assert!(!drawn, "{mark}: {texts:?}");
    }
}

#[test]
fn a_piece_of_work_says_what_it_is_what_was_asked_and_what_came_of_it() {
    for phone in [true, false] {
        let (cx, _) = opened(told(asked_once()), phone);
        in_order(
            &cx,
            &[
                "Send invoices on the first of the month",
                "Task 42 · Building",
                "The runner is written; eddy tries it next.",
                "Ada",
                "Send the invoices on time",
                "Scout",
                "Answered",
                "after 1 minute",
                "1 step",
                "payments #12",
                "Waiting on",
                "Invoices go out on the first, see cron.rs.",
            ],
        );
        draws_none(&cx, &["**", "`", "duck://", "refused", "Reading", "failed"]);
    }
}

#[test]
fn the_steps_open_under_the_line_that_counts_them_and_lead_to_the_log() {
    for phone in [true, false] {
        let (mut cx, _) = opened(told(asked_once()), phone);
        draws_none(&cx, &["Forge commit", "Open the full log"]);
        cx.simulate_click("steps-42-1");
        cx.run_until_parked();
        in_order(&cx, &["1 step", "Forge commit", "Open the full log"]);
        draws_none(&cx, &["Forge log"]);
        cx.simulate_click("entry-42-1-conversation");
        cx.run_until_parked();
        in_order(&cx, &["refused: no such repository"]);
    }
}

#[test]
fn a_person_writes_to_the_agent_where_its_work_is() {
    for phone in [true, false] {
        let (mut cx, _) = opened(told(asked_once()), phone);
        assert!(cx.has_text("Write to Scout"), "{:?}", cx.texts());
        cx.simulate_click("work-write-to");
        let task = "duck://garage-0a1b2c3d/@ducktape-industries/task/42".to_owned();
        assert_eq!(cx.host().visited(LinkPlace::Here), [task]);
    }
}

#[test]
fn the_thing_the_work_is_about_opens_from_its_title() {
    for phone in [true, false] {
        let (mut cx, _) = opened(told(asked_once()), phone);
        cx.simulate_click("work-open");
        let task = "duck://garage-0a1b2c3d/@ducktape-industries/task/42".to_owned();
        assert_eq!(cx.host().visited(LinkPlace::Here), [task]);
    }
}

/// An ask, then `steps` calls that came back, then the answer.
fn long(steps: u64) -> Vec<Frame> {
    let each = (0..steps).flat_map(|nth| {
        let seq = 2 + nth * 2;
        [calls(seq, "forge_read"), returns(seq + 1, seq, "", false)]
    });
    let last = 2 + steps * 2;
    ([post(1, "Send the invoices on time")].into_iter())
        .chain(each)
        .chain([says(last, "They go out on the first.")])
        .collect()
}

/// The ask, a hundred steps and the answer, of which the last forty frames are read first.
fn told_long() -> Net {
    let mut net = told(long(100));
    let row = net.threads.iter_mut().find(|row| row.id == INVOICES);
    row.expect("the invoices' conversation").last_input = 1;
    net
}

#[test]
fn an_ask_before_the_last_frames_is_read_and_its_steps_counted_whole() {
    let (cx, _) = opened(told_long(), true);
    in_order(
        &cx,
        &[
            "Ada",
            "Send the invoices on time",
            "Scout",
            "after",
            "100 steps",
            "They go out on the first.",
        ],
    );
}

#[test]
fn an_ask_that_could_not_be_read_says_so_at_its_place_and_is_read_when_asked_again() {
    let mut net = told_long();
    net.refuses = Some(|query| matches!(query, harness::Query::Gists { from: 1, .. }));
    let (mut cx, shared) = opened(net, true);
    assert!(cx.has_text("They go out on the first."), "{:?}", cx.texts());
    draws_none(&cx, &["steps", "after"]);
    shared.borrow_mut().refuses = None;
    cx.simulate_click("entry-42-164-ask-retry");
    cx.run_until_parked();
    in_order(&cx, &["Send the invoices on time", "100 steps"]);
}

#[test]
fn the_asks_before_the_newest_are_a_row_each_and_unfold_where_they_stand() {
    let mut frames = asked_once();
    frames.extend([
        post(7, "Do reminders go out too?"),
        says(8, "Reminders go out on the third."),
    ]);
    for phone in [true, false] {
        let (mut cx, _) = opened(told(frames.clone()), phone);
        in_order(
            &cx,
            &[
                "Do reminders go out too?",
                "Reminders go out on the third.",
                "Before that",
                "Ada asked Scout",
                "Send the invoices on time",
                "Invoices go out on the first, see cron.rs.",
            ],
        );
        draws_none(&cx, &["1 step", "payments #12", "**"]);
        cx.simulate_click("entry-42-1");
        cx.run_until_parked();
        in_order(&cx, &["Before that", "1 step", "payments #12"]);
        draws_none(&cx, &["Ada asked Scout"]);
        cx.simulate_click("entry-42-1");
        cx.run_until_parked();
        assert!(cx.has_text("Ada asked Scout"), "{:?}", cx.texts());
    }
}

#[test]
fn work_that_waits_says_for_what_and_is_answered_once_it_is() {
    let frames = vec![
        post(1, "Send the invoices on time"),
        calls(2, "forge_change_open"),
        returns(3, 2, "", false),
        turn(4, Vec::new(), Stop::EndTurn),
    ];
    for phone in [true, false] {
        let mut net = told(frames.clone());
        net.under_way = vec![work::goes_on(1, INVOICES, SCOUT, 12)];
        let (mut cx, shared) = opened(net, phone);
        in_order(
            &cx,
            &[
                "Task 42 · Building · Waiting on",
                "Scout",
                "Waiting on payments #12",
                "1 step",
            ],
        );
        let texts = cx.texts();
        let since = |text: &String| text.contains("payments #12") && text.contains(", since ");
        assert!(texts.iter().any(since), "{texts:?}");
        draws_none(&cx, &["Finished", "Answered"]);
        {
            let mut net = shared.borrow_mut();
            net.under_way.clear();
            let row = net.threads.iter_mut().find(|row| row.id == INVOICES);
            row.expect("the invoices' conversation").frames = 5;
            net.frames.push((INVOICES, says(5, "They go out.")));
        }
        cx.host().stand::<harness::Harness>().moved();
        cx.run_until_parked();
        in_order(&cx, &["Scout", "Answered", "They go out."]);
        draws_none(&cx, &["Waiting on payments"]);
    }
}

#[test]
fn an_ask_that_still_waits_says_so_though_a_later_one_was_answered() {
    let frames = vec![
        post(1, "Send the invoices on time"),
        calls(2, "forge_change_open"),
        returns(3, 2, "", false),
        turn(4, Vec::new(), Stop::EndTurn),
        post(5, "What time is it?"),
        work::posts(6, "Ten."),
    ];
    let mut net = told(frames);
    net.under_way = vec![work::goes_on(1, INVOICES, SCOUT, 12)];
    let (mut cx, _) = opened(net, true);
    in_order(
        &cx,
        &["What time is it?", "Answered", "Ten.", "Before that"],
    );
    cx.simulate_click("entry-42-1");
    cx.run_until_parked();
    in_order(
        &cx,
        &["Before that", "Send the invoices on time", "Waiting on"],
    );
    draws_none(&cx, &["Finished"]);
}

#[test]
fn work_that_stopped_on_an_error_is_not_finished() {
    let mut net = told(vec![
        post(1, "Send the invoices on time"),
        calls(2, "forge_log"),
        returns(3, 2, "", false),
    ]);
    net.failing = vec![failing::failing(INVOICES, 1)];
    let (cx, _) = opened(net, true);
    in_order(&cx, &["Building · Stopped on an error", "Scout", "Stopped"]);
    draws_none(&cx, &["Finished", "Answered"]);
}

#[test]
fn an_answer_is_timed_by_itself_and_not_by_what_was_done_after_it() {
    let mut late = vec![calls(3, "forge_log"), returns(4, 3, "", false)];
    late.iter_mut()
        .for_each(|frame| frame.time += 2 * 60 * 60 * 1000);
    let mut frames = vec![
        post(1, "Send the invoices on time"),
        work::posts(2, "They go out on the first."),
    ];
    frames.extend(late);
    let (cx, _) = opened(told(frames), true);
    in_order(
        &cx,
        &["Answered", "after 1 minute", "They go out on the first."],
    );
    draws_none(&cx, &["hour"]);
}

#[test]
fn work_that_is_not_read_yet_is_drawn_as_the_shape_of_what_comes() {
    for phone in [true, false] {
        let mut net = told(asked_once());
        net.threads[0].place = "ducktape-industries/task task 41".into();
        net.usage.push(harness::UsageRecord {
            agent: SCOUT,
            conversation: 7,
            ..interval_usage::sample()
        });
        let (mut cx, _) = seated_wearing(net, EDDY, |agents| agents.wear(Look::Work));
        if phone {
            cx.simulate_touch(true);
            cx.simulate_resize(390., 844.);
        }
        cx.run_until_parked();
        cx.host().never::<Query<harness::Harness>>();
        cx.simulate_click("work-now-7");
        cx.run_until_parked();
        assert!(cx.find("record-loading").is_some(), "{:?}", cx.texts());
        assert!(cx.has_text("Move the ledger to the new store"));
        draws_none(&cx, &["Reading"]);
    }
}

#[test]
fn a_step_an_agent_takes_draws_the_ask_it_is_for_and_no_other() {
    let mut frames = asked_once();
    frames.extend([
        post(7, "Do reminders go out too?"),
        calls(8, "forge_read"),
        returns(9, 8, "", false),
    ]);
    let mut net = told(frames);
    let row = net.threads.iter_mut().find(|row| row.id == INVOICES);
    row.expect("the invoices' conversation").asking = Asking::Asked { upto: 9 };
    let (mut cx, shared) = opened(net, true);
    in_order(&cx, &["Working since", "Forge read", "Before that"]);
    {
        let mut net = shared.borrow_mut();
        let row = net.threads.iter_mut().find(|row| row.id == INVOICES);
        row.expect("the invoices' conversation").frames = 10;
        net.frames.push((INVOICES, calls(10, "forge_tree")));
    }
    cx.memo_checks(false);
    cx.host().stand::<harness::Harness>().moved();
    cx.run_until_parked();
    let lowered = cx.memos_lowered();
    let of = |row: &str| lowered.iter().any(|memo| memo == row);
    assert!(of("entry-42-7-row"), "{lowered:?}");
    assert!(!of("entry-42-1-row"), "{lowered:?}");
    assert!(!of("work-head"), "{lowered:?}");
}

#[test]
fn an_answer_that_lands_on_the_open_piece_of_work_is_told_and_its_asks_are_heads() {
    const TOLD: &str = "work-told-ducktape-industries/task task 42";
    let (mut cx, shared) = opened(told(asked_once()), false);
    assert_eq!(unseen::told(&cx, TOLD), None);
    let head = cx.interactivity("entry-42-1-head");
    assert_eq!(head.role, Some(view::Role::Heading));
    {
        let mut net = shared.borrow_mut();
        let row = net.threads.iter_mut().find(|row| row.id == INVOICES);
        row.expect("the invoices' conversation").frames = 8;
        net.frames.push((INVOICES, post(7, "And the reminders?")));
        net.frames.push((INVOICES, says(8, "They go out next.")));
    }
    cx.host().stand::<harness::Harness>().moved();
    cx.run_until_parked();
    let (_, said) = unseen::told(&cx, TOLD).expect("the answer is told");
    assert!(said.starts_with("Scout: Answered"), "{said}");
    assert!(said.contains("They go out next"), "{said}");
    let before = cx.interactivity("entry-42-1").aria.label.clone();
    let before = before.expect("the ask before it is named").to_string();
    assert!(before.contains("Send the invoices on time"), "{before}");
}
