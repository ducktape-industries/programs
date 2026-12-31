//! A conversation's page as a person reads it on a phone and beside the list: what it is about, how
//! it stands, how far it has come and what that made, what was before, and the hours under a hand.
//! No mark of the text, no address and no tool's refusal is drawn on it.
use super::*;
use ::store::PageResponse;
use ::store::progress::{Progress, StageMark};
use ::store::said::Line;
use ::store::standings::{Stage, Tone};
use harness::{Envelope, HeardInput, HeardWhy, Spot, TurnNow, Via};
use view::{Point, ScrollDelta, ScrollSource, TouchPhase};

pub(super) const INVOICES: u64 = 42;
pub(super) const ITS_ROW: &str = "work-ducktape-industries/task task 42";
const IN_GENERAL: &str = "work-~7";
const PAGE: &str = "conversation-progress";
const RECORD: &str = "conversation-record";
const TASK: &str = "duck://garage-0a1b2c3d/@ducktape-industries/task/42";
const GENERAL: &str = "duck://garage-0a1b2c3d/@ducktape-industries/chat/general";
const CHANGE: &str = "duck://garage-0a1b2c3d/@ducktape-industries/forge/payments/change/12";
const MINUTE: u64 = 60 * 1000;
const HOUR: u64 = 60 * MINUTE;
const MIDNIGHT: u64 = 1_759_968_000_000;

fn time(hour: u64, minute: u64) -> u64 {
    MIDNIGHT + hour * HOUR + minute * MINUTE
}

pub(super) fn clock(hour: u64, minute: u64) -> String {
    design::clock(time(hour, minute))
}

pub(super) fn at(hour: u64, minute: u64, frame: Frame) -> Frame {
    Frame {
        time: time(hour, minute),
        ..frame
    }
}

pub(super) fn turn(seq: u64, said: Vec<Said>, stop: Stop) -> Frame {
    let body = Body::Turn {
        model: SONNET.into(),
        config: SNAPSHOT,
        said,
        stop,
        usage: Usage::default(),
    };
    frame(seq, body)
}

pub(super) fn calls(seq: u64, tool: &str) -> Frame {
    let call = Said::ToolUse {
        id: format!("toolu_{seq}"),
        name: tool.into(),
        input: "{}".into(),
    };
    turn(seq, vec![call], Stop::ToolUse)
}

pub(super) fn returns(seq: u64, of: u64, text: &str, failed: bool) -> Frame {
    let body = Body::Result {
        call: format!("toolu_{of}"),
        tool: "forge_log".into(),
        text: text.into(),
        failed,
    };
    frame(seq, body)
}

pub(super) fn says(seq: u64, text: &str) -> Frame {
    turn(seq, vec![Said::Text(text.into())], Stop::EndTurn)
}

fn asked_by(seq: u64, by: u64, text: &str) -> Frame {
    let body = Body::Post {
        author: Principal::Account(by),
        text: text.into(),
    };
    frame(seq, body)
}

pub(super) fn in_general(seq: u64, text: &str) -> Frame {
    let envelope = Envelope {
        author: Principal::Account(EDDY),
        name: "Eddy".into(),
        client: None,
        why: HeardWhy::Mention,
        place: Spot {
            resource: rooms_trait::room(harness_contract::rooms::ROWS, "general"),
            post: None,
            label: Some(resource_trait::Label {
                path: vec!["general".into()],
                title: "general".into(),
            }),
        },
        seq: Some(31),
        thread: None,
        threads: true,
        text: text.into(),
        names: None,
    };
    let items = vec![HeardInput {
        envelope,
        via: Via::Heard,
    }];
    frame(seq, Body::Heard { items })
}

fn row_of(net: &mut Net, conversation: u64) -> &mut ThreadRow {
    let row = net.threads.iter_mut().find(|row| row.id == conversation);
    row.expect("the conversation's row")
}

pub(super) fn holds(net: &mut Net, conversation: u64, frames: Vec<Frame>) {
    let last_time = frames.last().map_or(LAST_TIME, |frame| frame.time);
    let count = frames.len() as u64;
    net.frames.retain(|(of, _)| *of != conversation);
    let frames = frames.into_iter().map(|frame| (conversation, frame));
    net.frames.extend(frames);
    let row = row_of(net, conversation);
    (row.frames, row.last_time) = (count, last_time);
}

/// Scout's conversation about task 42 is these frames.
pub(super) fn told(frames: Vec<Frame>) -> Net {
    let mut net = Net::default();
    net.threads.push(work::at_a_task(INVOICES, SCOUT));
    holds(&mut net, INVOICES, frames);
    net.usage = vec![work::spent_in(SCOUT, INVOICES)];
    net.runs_task = true;
    net
}

fn works(net: &mut Net, conversation: u64) {
    let row = row_of(net, conversation);
    row.asking = Asking::Asked { upto: row.frames };
}

fn lines(told: &[(u64, u64, &str)]) -> Vec<Line> {
    let lines = told.iter().zip(1..);
    let lines = lines.map(|((hour, minute, text), seq)| Line {
        seq,
        by: SCOUT,
        time: time(*hour, *minute),
        text: (*text).to_owned(),
    });
    lines.collect()
}

fn is_under_way(program: &str, _: &str) -> Option<Stage> {
    (program == task::PROGRAM).then_some(Stage::UnderWay)
}

pub(super) fn is_done(program: &str, _: &str) -> Option<Stage> {
    (program == task::PROGRAM).then(|| Stage::Over {
        word: "Done".into(),
        tone: Tone::Good,
    })
}

pub(super) fn under_way() -> Net {
    let mut net = told(vec![
        at(8, 12, post(1, "Send the invoices **on time**")),
        at(8, 20, calls(2, "forge_log")),
        at(8, 21, returns(3, 2, "refused: no such repository", true)),
        at(8, 40, calls(4, "forge_commit")),
        at(8, 41, returns(5, 4, CHANGE, false)),
        at(8, 50, calls(6, "forge_read")),
    ]);
    works(&mut net, INVOICES);
    net.stages = is_under_way;
    net.said = lines(&[
        (8, 30, "The **runner** is written; `eddy` tries it next."),
        (8, 45, "The dates come from the ledger."),
    ]);
    net.turns = vec![runs("reading a file")];
    net
}

fn runs(latest: &str) -> TurnNow {
    TurnNow {
        conversation: INVOICES,
        tools: 1,
        latest: latest.into(),
        kind: None,
        icon: abi::open::Later(None),
        is_on_its_way: Default::default(),
        computer: Default::default(),
    }
}

pub(super) fn answered_once() -> Vec<Frame> {
    vec![
        at(8, 12, post(1, "Send the invoices **on time**")),
        at(8, 20, calls(2, "forge_log")),
        at(8, 21, returns(3, 2, "refused: no such repository", true)),
        at(8, 40, calls(4, "forge_commit")),
        at(8, 41, returns(5, 4, CHANGE, false)),
        at(
            8,
            54,
            says(6, "**Invoices** go out on the first, see `cron.rs`."),
        ),
    ]
}

fn a_night() -> Net {
    let mut net = told(vec![
        at(1, 5, post(1, "Send the invoices on time")),
        at(1, 10, calls(2, "forge_log")),
        at(1, 11, returns(3, 2, "", false)),
        at(4, 30, calls(4, "forge_read")),
        at(4, 31, returns(5, 4, "", false)),
        at(8, 20, calls(6, "forge_commit")),
        at(8, 21, returns(7, 6, CHANGE, false)),
    ]);
    works(&mut net, INVOICES);
    net.said = lines(&[
        (1, 30, "It reads the ledger."),
        (4, 40, "The dates are read."),
        (8, 22, "It sends them."),
    ]);
    net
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
        let net = net.borrow();
        let labelled = |path: Vec<String>, label: &str| (path, Some(label.to_owned()));
        if call.target == forge::PROGRAM {
            return Ok(match abi::decode(&call.body).expect("a forge query") {
                forge::Query::LinkPreviews(ask) => {
                    let paths = ask.paths.into_iter();
                    let labels = paths.map(|path| {
                        let label = format!("payments #{} · Refund once", path[2]);
                        labelled(path, &label)
                    });
                    abi::encode(&forge::Reply::LinkPreviews(paged(labels.collect())))
                }
                forge::Query::LinkStandings(ask) => {
                    let stand = standings(&net, forge::PROGRAM, ask.paths);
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
                let stand = standings(&net, task::PROGRAM, ask.paths);
                abi::encode(&task::Reply::LinkStandings(stand))
            }
            task::Query::LinkSaid(_) => {
                let said = net.said.iter().rev().map(abi::open::Open::of);
                abi::encode(&task::Reply::LinkSaid(paged(said.collect())))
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
                    line: net.line.into(),
                    stages: vec![stage("Drawing"), stage("Building")],
                    at: 1,
                    running: None,
                    over: None,
                    drawn: abi::open::Later(None),
                };
                let paths = ask.paths.into_iter();
                let goes = paths.map(|path| (path, Some(abi::open::Open::of(&progress))));
                abi::encode(&task::Reply::LinkProgress(paged(goes.collect())))
            }
            other => panic!("task is asked of its links: {other:?}"),
        })
    });
}

pub(super) fn listed(net: Net, phone: bool) -> (TestAppContext, Shared) {
    let (mut cx, shared) = seated_wearing(net, EDDY, work::by_work);
    if phone {
        cx.simulate_touch(true);
        cx.simulate_resize(390., 844.);
        cx.run_until_parked();
        presses(&mut cx, &["agents-tab-agents"]);
    }
    presses(&mut cx, &["agent-12"]);
    if cx.find("work-waiting-more").is_some() {
        presses(&mut cx, &["work-waiting-more"]);
    }
    (cx, shared)
}

fn opened(net: Net, phone: bool) -> (TestAppContext, Shared) {
    let (mut cx, shared) = listed(net, phone);
    presses(&mut cx, &[ITS_ROW]);
    (cx, shared)
}

pub(super) fn tells(cx: &TestAppContext, key: &str, texts: &[&str]) {
    let drawn = written(cx, key);
    let mut rest = drawn.iter();
    for text in texts {
        let is_told = rest.any(|said| said.contains(text));
        assert!(is_told, "{text:?} in its order: {drawn:?}");
    }
}

pub(super) fn tells_none(cx: &TestAppContext, key: &str, marks: &[&str]) {
    let drawn = written(cx, key);
    for mark in marks {
        let is_told = drawn.iter().any(|said| said.contains(mark));
        assert!(!is_told, "{mark:?}: {drawn:?}");
    }
}

#[test]
fn work_under_way_says_what_it_is_how_far_it_has_come_and_what_led_there() {
    for phone in [true, false] {
        let (mut cx, _) = opened(under_way(), phone);
        tells(
            &cx,
            PAGE,
            &[
                "Send invoices",
                "42",
                "Active",
                "Working now",
                "reading a file",
                "The dates come from the ledger.",
                "Made",
                "payments #12",
                "Before that",
                &clock(8, 30),
                "The runner is written; eddy tries it next.",
                "18 min, 1 step",
                "Ada",
                &clock(8, 12),
                "Send the invoices on time",
            ],
        );
        tells_none(
            &cx,
            PAGE,
            &["**", "`", "duck://", "refused", "forge commit", "See "],
        );
        assert!(cx.find("conversation-hours").is_none(), "one hour of it");
        presses(&mut cx, &["conversation-write-to"]);
        presses(&mut cx, &["conversation-open"]);
        assert_eq!(cx.host().visited(LinkPlace::Here), [TASK, TASK]);
    }
}

#[test]
fn work_whose_turn_is_over_while_a_command_of_it_runs_goes_on() {
    for phone in [true, false] {
        let mut net = under_way();
        row_of(&mut net, INVOICES).asking = Asking::Idle;
        net.turns = vec![TurnNow {
            tools: 0,
            ..runs("running a command")
        }];
        let (cx, _) = opened(net, phone);
        let line = "The dates come from the ledger.";
        tells(&cx, PAGE, &["Working now", "running a command", line]);
    }
}

#[test]
fn a_moment_unfolds_to_the_steps_that_led_to_it_and_leads_to_them_and_back() {
    for phone in [true, false] {
        let (mut cx, _) = opened(under_way(), phone);
        presses(&mut cx, &["moment-line-1-press"]);
        tells(
            &cx,
            PAGE,
            &["18 min, 1 step", "forge log", "See this step", "Ada"],
        );
        presses(&mut cx, &["moment-line-1-steps"]);
        let stretch = format!("{} to {}, 1 step", clock(8, 12), clock(8, 30));
        tells(&cx, RECORD, &[&stretch, "Show all", "Forge log"]);
        tells_none(&cx, RECORD, &["Forge commit"]);
        opens_its_usage(&mut cx);
        assert!(cx.find("conversation-used").is_some(), "{:?}", cx.texts());
        match phone {
            true => cx.simulate_back(),
            false => cx.simulate_click("used-back"),
        }
        cx.run_until_parked();
        tells(&cx, RECORD, &[&stretch, "Forge log"]);
        match phone {
            true => cx.simulate_back(),
            false => cx.simulate_click("conversation-back"),
        }
        cx.run_until_parked();
        tells(&cx, PAGE, &["The dates come from", "See this step"]);
        presses(&mut cx, &["moment-line-1-press"]);
        tells_none(&cx, PAGE, &["See this step"]);
    }
}

#[test]
fn a_coding_agents_steps_read_alike_on_progress_and_record() {
    for phone in [true, false] {
        let mut said = Vec::new();
        for (id, name, input) in [
            ("a", "execute", r#"{"hidden":true,"title":"Run a command"}"#),
            ("b", "execute", r#"{"title":"List the files"}"#),
            ("c", "execute", r#"{"title":"Check the folder"}"#),
            ("d", "search", r#"{"title":"Find the sheds"}"#),
        ] {
            said.push(Said::ServerToolUse {
                id: id.into(),
                name: name.into(),
                input: input.into(),
            });
            let done = serde_json::json!({
                "type": "step_result",
                "tool_use_id": id,
                "status": "completed",
            });
            said.push(Said::ServerToolResult(done.to_string()));
        }
        let mut ask = at(8, 30, post(1, "How many sheds are there?"));
        ask.time -= 43_000;
        let steps = at(8, 30, turn(2, said, Stop::EndTurn));
        let next = at(8, 40, calls(3, "execute"));
        let mut net = super::coding_agent::run_by_a_program(told(vec![ask, steps, next]));
        works(&mut net, INVOICES);
        net.stages = is_under_way;
        net.said = lines(&[(8, 30, "Counted the sheds."), (8, 45, "Checked twice.")]);
        let (mut cx, _) = opened(net, phone);
        presses(&mut cx, &["moment-line-1-press"]);
        let kinds = ["43 s, 4 steps", "running a command, 3 times", "searching"];
        tells(&cx, PAGE, &kinds);
        tells_none(&cx, PAGE, &["execute", "List the files", "Find the sheds"]);
        presses(&mut cx, &["moment-line-1-steps"]);
        let hidden = ["Running a command", "What it held is hidden"];
        tells(&cx, "step-2-0", &hidden);
        tells_none(&cx, RECORD, &["execute", "Run a command"]);
        tells(&cx, "step-2-1", &["Running a command", "List the files"]);
        tells(&cx, "step-2-3", &["Searching", "Find the sheds"]);
        presses(&mut cx, &["record-show-all"]);
        tells(&cx, "step-3-0", &["Execute"]);
    }
}

#[test]
fn the_record_of_a_stretch_goes_on_to_all_of_it() {
    let (mut cx, _) = opened(under_way(), true);
    presses(
        &mut cx,
        &[
            "moment-line-1-press",
            "moment-line-1-steps",
            "record-show-all",
        ],
    );
    assert!(cx.find("record-stretch").is_none(), "{:?}", cx.texts());
    tells(&cx, RECORD, &["Forge log", "Forge commit", "Forge read"]);
}

fn hour(hour: u64) -> String {
    clock(hour, 0).replace(":00", "")
}

fn reads_four(cx: &TestAppContext) {
    tells(
        cx,
        PAGE,
        &[
            &hour(4),
            "1 step",
            "Back to now",
            "The dates are read.",
            "Before that",
            "It reads the ledger.",
        ],
    );
    tells_none(cx, PAGE, &["Working now", "It sends them.", "Made"]);
}

fn reads_now(cx: &TestAppContext) {
    tells(
        cx,
        PAGE,
        &[
            "Working now",
            "It sends them.",
            &hour(1),
            "now",
            "Made",
            "Before that",
            "The dates are read.",
            "It reads the ledger.",
        ],
    );
}

#[test]
fn an_hour_that_is_pressed_reads_the_page_as_it_stood_then_until_it_is_let_go() {
    for phone in [true, false] {
        let (mut cx, _) = opened(a_night(), phone);
        reads_now(&cx);
        let four = format!("conversation-hour-{}", time(4, 0));
        presses(&mut cx, &[&four]);
        reads_four(&cx);
        presses(&mut cx, &["conversation-to-now"]);
        reads_now(&cx);
        presses(&mut cx, &[&four, &four]);
        reads_now(&cx);
    }
}

fn point(x: f32) -> Point<Pixels> {
    Point {
        x: px(x),
        y: px(9.),
    }
}

const UNDER_HAND: &str = "conversation-hours-under-hand";

fn stands_in_the_strip(cx: &mut TestAppContext) {
    let places = format!("{UNDER_HAND}-places");
    cx.simulate_bounds(&places, (0., 0.), (240., 72.));
    cx.run_until_parked();
}

fn slides(cx: &mut TestAppContext, touch_phase: TouchPhase, x: f32) {
    let event = ScrollEvent {
        position: point(195.),
        delta: ScrollDelta::Pixels(Point {
            x: px(x),
            y: px(0.),
        }),
        touch_phase,
        source: ScrollSource::Touch,
        ..Default::default()
    };
    cx.simulate_scroll_wheel(UNDER_HAND, event);
    cx.run_until_parked();
}

#[test]
fn a_pointer_over_the_hours_reads_the_one_it_is_over() {
    let (mut cx, _) = opened(a_night(), false);
    stands_in_the_strip(&mut cx);
    let event = MouseMoveEvent {
        position: point(105.),
        ..Default::default()
    };
    cx.simulate_mouse_move(UNDER_HAND, event);
    cx.run_until_parked();
    reads_four(&cx);
    cx.simulate_hover(UNDER_HAND, false);
    cx.run_until_parked();
    reads_now(&cx);
}

#[test]
fn a_finger_slides_over_the_hours_and_keeps_the_one_it_is_lifted_at() {
    let (mut cx, _) = opened(a_night(), true);
    stands_in_the_strip(&mut cx);
    slides(&mut cx, TouchPhase::Started, -10.);
    slides(&mut cx, TouchPhase::Moved, -80.);
    reads_four(&cx);
    slides(&mut cx, TouchPhase::Ended, 0.);
    reads_four(&cx);
    presses(&mut cx, &["conversation-to-now"]);
    reads_now(&cx);
}

#[test]
fn what_was_answered_stands_whole_with_what_it_made_and_how_long_it_took() {
    for phone in [true, false] {
        let mut net = told(answered_once());
        net.stages = is_done;
        let (cx, _) = opened(net, phone);
        tells(
            &cx,
            PAGE,
            &[
                "Send invoices",
                "42",
                "Done",
                &format!("Answered {}", clock(8, 54)),
                "after 42 min, 2 steps",
                "payments #12",
                "Invoices go out on the first, see cron.rs.",
                "Before that",
                "Ada",
                "Send the invoices on time",
            ],
        );
        tells_none(&cx, PAGE, &["Made", "refused", "Waits", "**", "`"]);
    }
}

#[test]
fn what_was_asked_in_a_room_stands_on_top_with_who_asked_it_and_where() {
    for phone in [true, false] {
        let mut net = Net::default();
        let frames = vec![
            at(8, 12, in_general(1, "Why is **payments** slow?")),
            at(8, 20, calls(2, "forge_log")),
            at(8, 21, returns(3, 2, "", false)),
            at(8, 24, says(4, "The timeout was cut to 0.8 s.")),
        ];
        holds(&mut net, 7, frames);
        row_of(&mut net, 7).asking = Asking::Idle;
        let (mut cx, _) = listed(net, phone);
        presses(&mut cx, &[IN_GENERAL]);
        tells(
            &cx,
            PAGE,
            &[
                "Eddy",
                &format!("in #general, {}", clock(8, 12)),
                "Why is payments slow?",
                &format!("Answered {}", clock(8, 24)),
                "after 12 min, 1 step",
                "The timeout was cut to 0.8 s.",
            ],
        );
        tells_none(&cx, PAGE, &["Before that", "Made"]);
        presses(&mut cx, &["conversation-open", "conversation-write-to"]);
        assert_eq!(cx.host().visited(LinkPlace::Here), [GENERAL, GENERAL]);
    }
}

pub(super) fn asked_a_person(owed: fn(&str, &str) -> Option<u64>) -> Net {
    let mut net = told(vec![
        at(8, 12, post(1, "Send the invoices on time")),
        at(
            8,
            20,
            work::posts_in("general", 2, "<@7> Which day do they go out?"),
        ),
    ]);
    net.owed = owed;
    net
}

#[test]
fn work_that_waits_for_whoever_reads_says_so_and_leads_to_where_they_were_asked() {
    for phone in [true, false] {
        let net = asked_a_person(|program, _| (program == task::PROGRAM).then_some(EDDY));
        let (mut cx, _) = opened(net, phone);
        tells(
            &cx,
            PAGE,
            &[
                "Send invoices",
                "Waiting",
                "Waits for your answer",
                &format!("in #general, since {}", design::clock(NOW)),
                "Answer",
                "Before that",
                "Scout",
                "to Eddy in #general",
                "Which day do they go out?",
            ],
        );
        presses(&mut cx, &["conversation-answer"]);
        assert_eq!(cx.host().visited(LinkPlace::Beside), [GENERAL]);
    }
}

#[test]
fn work_that_waits_for_anyone_else_names_them_and_asks_nothing_of_the_reader() {
    for phone in [true, false] {
        let net = asked_a_person(|program, _| (program == task::PROGRAM).then_some(ADA));
        let (cx, _) = opened(net, phone);
        tells(&cx, PAGE, &["Waits on Ada", "since "]);
        assert!(cx.find("conversation-answer").is_none(), "{:?}", cx.texts());
    }
}

#[test]
fn work_handed_over_waits_for_what_it_was_handed_to_until_that_ends() {
    for phone in [true, false] {
        let mut net = told(vec![
            at(8, 12, post(1, "Send the invoices on time")),
            at(8, 20, calls(2, "forge_change_open")),
            at(8, 21, returns(3, 2, "", false)),
            at(8, 22, turn(4, Vec::new(), Stop::EndTurn)),
        ]);
        net.under_way = vec![work::goes_on(1, INVOICES, SCOUT, 12)];
        let (mut cx, shared) = opened(net, phone);
        tells(
            &cx,
            PAGE,
            &["Waits on payments #12", &format!("since {}", clock(8, 22))],
        );
        tells_none(&cx, PAGE, &["Answered"]);
        {
            let mut net = shared.borrow_mut();
            net.under_way.clear();
            net.frames
                .push((INVOICES, at(8, 40, says(5, "They go out."))));
            let row = row_of(&mut net, INVOICES);
            (row.frames, row.last_time) = (5, time(8, 40));
        }
        cx.host().stand::<harness::Harness>().moved();
        cx.run_until_parked();
        let answered = format!("Answered {}", clock(8, 40));
        tells(
            &cx,
            PAGE,
            &[&answered, "after 28 min, 1 step", "They go out."],
        );
        tells_none(&cx, PAGE, &["Waits"]);
    }
}

pub(super) fn failed(text: &str) -> Net {
    let mut net = told(vec![
        at(8, 12, post(1, "Send the invoices on time")),
        at(8, 20, calls(2, "forge_log")),
        at(8, 21, returns(3, 2, "", false)),
    ]);
    net.failing = vec![harness::FinalError {
        text: text.into(),
        time: time(8, 41),
        ..failing::failing(INVOICES, 1)
    }];
    net
}

#[test]
fn work_that_stopped_says_why_and_goes_on_from_there_when_it_is_told_to() {
    for phone in [true, false] {
        let net = failed("invalid_request_error: prompt is too long\nrequest req_41");
        let (mut cx, _) = opened(net, phone);
        tells(
            &cx,
            PAGE,
            &[
                "Stopped on an error",
                &format!("at {}", clock(8, 41)),
                "invalid_request_error: prompt is too long",
                "The whole error",
                "Try again",
            ],
        );
        tells_none(&cx, PAGE, &["req_41", "Answered"]);
        presses(&mut cx, &["conversation-whole-error"]);
        tells(&cx, PAGE, &["The whole error", "req_41", "Try again"]);
        presses(&mut cx, &["conversation-again"]);
        assert_eq!(
            cx.host().requests::<Submit<harness::Harness>>(),
            [harness::Op::Retry { thread: INVOICES }]
        );
    }
}

#[test]
fn work_whose_model_is_asked_again_by_itself_asks_nothing_of_the_reader() {
    for phone in [true, false] {
        let mut net = failed("overloaded_error: Overloaded");
        net.wakes = vec![(INVOICES, harness::Wake::Turn)];
        let (cx, _) = opened(net, phone);
        tells(&cx, PAGE, &["Asking its model again", "by itself"]);
        tells_none(&cx, PAGE, &["Stopped", "Try again"]);
    }
}

#[test]
fn work_nothing_is_said_of_yet_shows_the_kinds_of_step_it_took_so_far() {
    for phone in [true, false] {
        let mut net = told(vec![
            at(8, 12, post(1, "Send the invoices on time")),
            at(8, 20, calls(2, "forge_log")),
            at(8, 21, returns(3, 2, "", false)),
            at(8, 22, calls(4, "forge_log")),
            at(8, 23, returns(5, 4, "", false)),
            at(8, 24, calls(6, "forge_read")),
        ]);
        works(&mut net, INVOICES);
        let (cx, _) = opened(net, phone);
        tells(
            &cx,
            PAGE,
            &["Working now", "forge log, 2 times", "forge read", "Ada"],
        );
    }
}

#[test]
fn work_that_is_not_read_yet_is_drawn_as_the_shape_of_what_comes() {
    for phone in [true, false] {
        let (mut cx, _) = listed(under_way(), phone);
        cx.host().never::<Query<harness::Harness>>();
        presses(&mut cx, &[ITS_ROW]);
        let shape = cx.find("conversation-loading");
        assert!(shape.is_some(), "{:?}", cx.texts());
        tells_none(&cx, PAGE, &["Reading", "Loading"]);
    }
}

#[test]
fn work_harness_has_yet_to_note_says_so_and_is_counted_right_once_it_is_noted() {
    const TO_COME: &str = "What was said and done here is still being read through";
    for phone in [true, false] {
        let mut net = a_night();
        net.unnoted = vec![INVOICES];
        let (mut cx, shared) = opened(net, phone);
        tells(
            &cx,
            PAGE,
            &[
                "Send invoices",
                "Working now",
                "It sends them.",
                "Before that",
                "The dates are read.",
                TO_COME,
            ],
        );
        tells_none(&cx, PAGE, &["1 step", "steps", "Made"]);
        assert!(cx.find(UNDER_HAND).is_none());

        presses(&mut cx, &["conversation-tab-record"]);
        record::pick(&mut cx, phone, "failed");
        tells(&cx, RECORD, &["Still being read through", "What failed"]);
        tells_none(&cx, RECORD, &["Nothing failed"]);
        record::pick(&mut cx, phone, "messages");
        tells(
            &cx,
            RECORD,
            &["Still being read through", "What was asked and answered"],
        );
        tells_none(&cx, RECORD, &["Nothing asked or answered"]);
        record::pick(&mut cx, phone, "all");
        presses(&mut cx, &["step-2-0-press"]);
        tells(&cx, RECORD, &["Forge log", "Came back with nothing"]);

        shared.borrow_mut().unnoted.clear();
        cx.host().stand::<harness::Harness>().moved();
        cx.run_until_parked();
        presses(&mut cx, &["conversation-tab-progress"]);
        reads_now(&cx);
        tells_none(&cx, PAGE, &[TO_COME]);
        let four = format!("conversation-hour-{}", time(4, 0));
        presses(&mut cx, &[&four]);
        reads_four(&cx);
    }
}

#[test]
fn work_that_could_not_be_read_says_why_and_is_read_when_asked_again() {
    for phone in [true, false] {
        let mut net = told(answered_once());
        net.refuses = Some(|query| matches!(query, harness::Query::Moments { .. }));
        let (mut cx, shared) = opened(net, phone);
        assert!(
            cx.find("conversation-refused").is_some(),
            "{:?}",
            cx.texts()
        );
        shared.borrow_mut().refuses = None;
        presses(&mut cx, &["conversation-retry"]);
        tells(&cx, PAGE, &["Send invoices", "Invoices go out"]);
    }
}

#[test]
fn what_agents_say_among_themselves_is_one_line_that_opens_to_each() {
    for phone in [true, false] {
        let mut net = told(vec![
            at(8, 12, post(1, "Send the invoices on time")),
            at(8, 20, calls(2, "forge_log")),
            at(8, 21, returns(3, 2, "", false)),
            at(8, 30, asked_by(4, PAGER, "Is the ledger free?")),
            at(8, 31, work::posts(5, "It is.")),
            at(8, 40, calls(6, "forge_read")),
        ]);
        works(&mut net, INVOICES);
        net.said = lines(&[(8, 45, "The dates come from the ledger.")]);
        let (mut cx, _) = opened(net, phone);
        tells(&cx, PAGE, &["Before that", "2 messages with Pager", "Ada"]);
        tells_none(&cx, PAGE, &["Is the ledger free?"]);
        presses(&mut cx, &["moment-among-42-4-0-press"]);
        tells(
            &cx,
            PAGE,
            &[
                "2 messages with Pager",
                "Pager",
                "Is the ledger free?",
                "Scout",
                "It is.",
                "Ada",
            ],
        );
    }
}

fn by_two() -> Net {
    const OTHER: u64 = 52;
    let mut net = told(answered_once());
    let place = format!("ducktape-industries/task task {INVOICES}");
    net.threads.push(thread(OTHER, ATLAS, EDDY, &place));
    let frames = vec![
        at(8, 55, post(1, "Check the dates")),
        at(8, 56, calls(2, "forge_read")),
    ];
    holds(&mut net, OTHER, frames);
    works(&mut net, OTHER);
    net.usage.push(work::spent_in(ATLAS, OTHER));
    net
}

#[test]
fn agents_at_one_work_stand_on_its_one_page_and_a_face_picks_whose_record_is_read() {
    for phone in [true, false] {
        let (mut cx, _) = listed(by_two(), phone);
        let link = crate::work::route("ducktape-industries/task task 42");
        cx.host().stream::<HostRoute>().send(link);
        cx.run_until_parked();
        tells(
            &cx,
            PAGE,
            &[
                "Send invoices",
                "Working now",
                &format!("Scout answered {}", clock(8, 54)),
                "forge read",
                "Before that",
                "Check the dates",
                "Invoices go out on the first, see cron.rs.",
                "Send the invoices on time",
            ],
        );
        presses(&mut cx, &["conversation-tab-record"]);
        tells(&cx, RECORD, &["Atlas", "Scout", "Check the dates"]);
        tells_none(&cx, RECORD, &["Invoices go out"]);
        presses(&mut cx, &["record-of-42", "work-1"]);
        tells(&cx, RECORD, &["Forge log", "Invoices go out"]);
        tells_none(&cx, RECORD, &["Check the dates"]);
    }
}

#[test]
fn a_conversation_opened_from_the_list_of_all_is_its_page_alone() {
    let (mut cx, _) = listed(by_two(), false);
    presses(&mut cx, &["agent-conversations", "thread-42"]);
    tells(
        &cx,
        PAGE,
        &["Send invoices", "Answered", "Invoices go out on the first"],
    );
    tells_none(&cx, PAGE, &["Atlas", "Check the dates"]);
}

#[test]
fn more_things_than_a_few_are_shown_when_they_are_asked_for() {
    let link = |number: u64| CHANGE.replace("/12", &format!("/{number}"));
    let links: Vec<String> = (12..17).map(link).collect();
    let mut net = told(vec![
        at(8, 12, post(1, "Send the invoices on time")),
        at(8, 40, calls(2, "forge_commit")),
        at(8, 41, returns(3, 2, &links.join(" "), false)),
    ]);
    works(&mut net, INVOICES);
    let (mut cx, _) = opened(net, true);
    tells(&cx, PAGE, &["Made", "#12", "#13", "#14", "Show 2 more"]);
    tells_none(&cx, PAGE, &["#15"]);
    presses(&mut cx, &["conversation-made-more"]);
    tells(&cx, PAGE, &["#14", "#15", "#16"]);
    tells_none(&cx, PAGE, &["more"]);
}

#[test]
fn a_long_way_shows_its_newest_first_and_the_rest_when_it_is_asked_for() {
    for phone in [true, false] {
        let mut net = under_way();
        let said: Vec<String> = (0..20).map(|nth| format!("Line {nth} of it.")).collect();
        let said = said.iter().zip(20..);
        let said: Vec<(u64, u64, &str)> = said
            .map(|(line, minute)| (8, minute, line.as_str()))
            .collect();
        net.said = lines(&said);
        let (mut cx, _) = opened(net, phone);
        tells(
            &cx,
            PAGE,
            &["Line 19 of it.", "Before that", "Line 18", "Line 7 of it."],
        );
        tells_none(&cx, PAGE, &["Line 6 of it.", "Ada"]);
        presses(&mut cx, &["conversation-earlier"]);
        tells(&cx, PAGE, &["Line 6 of it.", "Line 0 of it.", "Ada"]);
        assert!(cx.find("conversation-earlier").is_none());
    }
}

#[test]
fn what_was_before_today_stands_under_its_day() {
    let mut net = under_way();
    let yesterday = Line {
        time: MIDNIGHT - 2 * HOUR,
        ..lines(&[(0, 0, "The ledger is found.")]).remove(0)
    };
    net.said.insert(
        0,
        Line {
            seq: 0,
            ..yesterday
        },
    );
    let (cx, _) = opened(net, true);
    tells(
        &cx,
        PAGE,
        &[
            "Before that",
            "The runner is written",
            "Send the invoices",
            "Yesterday",
            "The ledger is found.",
        ],
    );
}

#[test]
fn a_moment_unfolds_only_where_its_words_go_past_the_lines_it_stands_in() {
    const ASKED: &str = "Send the invoices";
    let [laid, press] = ["laid", "press"].map(|part| format!("moment-42-1-0-{part}"));
    for (tall, unfolds) in [(22., false), (200., true)] {
        let (mut cx, _) = opened(under_way(), true);
        assert!(cx.find(&press).is_none(), "nothing says yet that it would");
        cx.simulate_bounds(&laid, (0., 0.), (300., tall));
        cx.run_until_parked();
        assert_eq!(cx.find(&press).is_some(), unfolds, "{tall}");
        assert!(cx.find(&laid).is_none(), "it is laid once");
        tells(&cx, PAGE, &["Before that", ASKED]);
        if unfolds {
            presses(&mut cx, &[&press]);
            tells(&cx, PAGE, &["Before that", ASKED, "Show less"]);
        }
    }
}

#[test]
fn a_step_taken_draws_the_line_that_says_it_and_nothing_else_of_the_page() {
    let (mut cx, shared) = opened(under_way(), true);
    cx.memo_checks(false);
    {
        let mut net = shared.borrow_mut();
        net.frames
            .push((INVOICES, at(8, 57, calls(7, "forge_tree"))));
        let row = row_of(&mut net, INVOICES);
        (row.frames, row.last_time) = (7, time(8, 57));
        net.turns = vec![runs("listing a folder")];
    }
    cx.host().stand::<harness::Harness>().moved();
    let lowered = cx.drawn_until_parked();
    tells(&cx, PAGE, &["Working now", "listing a folder"]);
    let is_drawn = |part: &str| lowered.contains(part);
    assert!(is_drawn("conversation-stood"), "{lowered:?}");
    let others = [
        "conversation-head",
        "conversation-said",
        "conversation-made",
        "moment-line-1",
        "moment-42-1-0",
    ];
    let drawn: Vec<&str> = others.into_iter().filter(|part| is_drawn(part)).collect();
    assert_eq!(drawn, [""; 0], "{lowered:?}");
}

#[test]
fn a_tool_that_starts_draws_no_word_that_was_said_and_no_hour_again() {
    let (mut cx, shared) = opened(a_night(), true);
    cx.memo_checks(false);
    shared.borrow_mut().turns = vec![runs("listing a folder")];
    cx.host().stand::<harness::Harness>().moved();
    let lowered = cx.drawn_until_parked();
    tells(&cx, PAGE, &["Working now", "listing a folder"]);
    for part in ["conversation-said", "conversation-hours"] {
        assert!(cx.find(part).is_some(), "{part}: {:?}", cx.texts());
        assert!(!lowered.contains(part), "{part}: {lowered:?}");
    }
}
