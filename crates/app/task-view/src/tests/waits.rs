//! What a waiting task waits on, as a person meets it at a desktop's width and a phone's: what waits on
//! their own answer leads the list, one told whole or all laid out, and opens where to answer; each
//! other waiting row and the opened task say what holds it, and the block that ends a wait takes it away.
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use ::task::WaitState;
use view::methods::{BlobSection, Sectioned};

use super::*;

pub(super) const EDDY: u64 = 18;
pub(super) const ASKS_EDDY: u32 = 1720;
const ALSO_EDDY: u32 = 1638;
const KEVIN: u64 = 99;
const ROOM: &str = "duck://example-0a1b2c3d/@ducktape-industries/chat/channel-1";
const HELD_IN: &str = "duck://example-0a1b2c3d/@ducktape-industries/chat/channel-1/760";
const OTHER_TASK: &str = "duck://example-0a1b2c3d/@ducktape-industries/task/1624";

fn waiting(answered: bool) -> Vec<TaskRow> {
    let first = match answered {
        true => Status::Active,
        false => Status::Waiting,
    };
    let rows = [
        (ASKS_EDDY, "Payment words", first),
        (1702, "File preview", Status::Waiting),
        (ALSO_EDDY, "Role names", Status::Waiting),
        (1601, "Old roles", Status::Waiting),
        (1590, "Old notices", Status::Waiting),
    ];
    rows.map(|(id, title, status)| row(id, title, status, "", 90 * DAY))
        .to_vec()
}

fn waits() -> Vec<(u32, ::task::Wait)> {
    let wait = |link: &str, awaited, state, hours: u64| ::task::Wait {
        link: link.into(),
        awaited,
        state,
        at: at(21, NOW - hours * HOUR),
    };
    vec![
        (ASKS_EDDY, wait(ROOM, Some(EDDY), WaitState::Waiting, 2)),
        (ASKS_EDDY, wait(CHANGE, None, WaitState::Waiting, 1)),
        (1702, wait(CHANGE, None, WaitState::Waiting, 6)),
        (ALSO_EDDY, wait(OTHER_TASK, None, WaitState::Waiting, 5)),
        (ALSO_EDDY, wait(ROOM, Some(KEVIN), WaitState::Waiting, 4)),
        (1601, wait(OTHER_TASK, Some(EDDY), WaitState::Unwoken, 3)),
    ]
}

/// What names the card, or the line, of one thing a task waits on the reader for.
fn named(task: u32, link: &str) -> String {
    format!("{task}/{link}")
}

pub(super) fn hosting(answered: Arc<AtomicBool>) -> TestAppContext {
    asking(&[ASKS_EDDY], answered)
}

fn asking(asks: &'static [u32], answered: Arc<AtomicBool>) -> TestAppContext {
    let asked = move || {
        let mut held = waits();
        for (task, wait) in &mut held {
            let is_theirs = *task == ALSO_EDDY && wait.link == OTHER_TASK;
            if is_theirs && asks.contains(task) {
                wait.awaited = Some(EDDY);
            }
        }
        held
    };
    asking_by(asks, answered, asked)
}

fn asking_by(
    asks: &'static [u32],
    answered: Arc<AtomicBool>,
    waits: impl Fn() -> Vec<(u32, ::task::Wait)> + 'static,
) -> TestAppContext {
    let cx = hosted(false);
    cx.host().handle::<Asked<::task::Task>>(move |query| {
        let answered = answered.load(Ordering::SeqCst);
        let rows = waiting(answered);
        let picked = |held: &dyn Fn(&TaskRow) -> bool| {
            let rows = rows.iter().filter(|row| held(row)).cloned();
            Ok(Reply::Tasks(page(rows.collect())))
        };
        match query {
            Query::NewestInStatus {
                status: status @ (Status::Active | Status::Waiting),
                ..
            } => picked(&|row| row.status == status),
            Query::Numbered { tasks, .. } => picked(&|row| tasks.contains(&row.id)),
            Query::Counts => {
                let of = |word| rows.iter().filter(|row| row.status == word).count() as u64;
                let counts = [Status::Active, Status::Waiting].map(|word| (word, of(word)));
                Ok(Reply::Counts(counts.to_vec()))
            }
            Query::AwaitedBy { account, .. } => picked(&|row| {
                let asks_eddy = asks.contains(&row.id) && account == EDDY;
                let asks_kevin = row.id == ALSO_EDDY && account == KEVIN;
                asks_kevin || (asks_eddy && !answered)
            }),
            Query::Waits { tasks, .. } => {
                let held = waits().into_iter().filter(|(id, _)| tasks.contains(id));
                Ok(Reply::Waits(page(held.collect())))
            }
            Query::Holds { tasks, .. } => {
                let held = waits().into_iter();
                let held = held.filter(|(id, wait)| tasks.contains(id) && wait.link == HELD_IN);
                let held = held.filter_map(|(id, wait)| {
                    let until = wait.awaited?;
                    let ::task::Wait { link, at, .. } = wait;
                    Some((id, Open::of(&::task::Held { link, until, at })))
                });
                Ok(Reply::Holds(page(held.collect())))
            }
            Query::Task { task } => {
                let found = rows.iter().find(|row| row.id == task);
                Ok(Reply::Task(found.cloned()))
            }
            query => answer(query, false),
        }
    });
    cx
}

pub(super) fn seat(cx: &mut TestAppContext, account: Option<u64>, touch: bool) {
    cx.simulate_touch(touch);
    let (width, height) = match touch {
        true => (390., 844.),
        false => (1600., 900.),
    };
    cx.simulate_resize(width, height);
    cx.host().stream::<HostSession>().send(Session {
        chain_id: "example#0a1b2c3d".into(),
        account,
        ..Session::default()
    });
    head_at(cx, NOW);
}

pub(super) fn seen_by(account: Option<u64>, touch: bool) -> TestAppContext {
    sees(hosting(Arc::default()), account, touch)
}

fn sees(mut cx: TestAppContext, account: Option<u64>, touch: bool) -> TestAppContext {
    cx.open::<Tasks>();
    seat(&mut cx, account, touch);
    cx
}

pub(super) fn open_task(cx: &mut TestAppContext, task: u32) {
    route(cx, &task.to_string());
}

#[test]
fn what_waits_on_the_reader_leads_the_list_and_answer_opens_where_to_answer() {
    for touch in [false, true] {
        let mut cx = seen_by(Some(EDDY), touch);
        reads_in_order(
            &cx,
            &[
                "1 thing waits on you",
                "Payment words",
                "Answer",
                "In a conversation,",
                "2 hours ago",
                "Nothing is under way",
                "4 waiting",
            ],
        );
        assert!(cx.find("task-1720").is_none(), "it is told once");
        press(&mut cx, "asks-answer");
        assert_eq!(cx.host().visited(LinkPlace::Beside), [ROOM]);
        assert!(!shows_task(&cx), "the place opens, not the task");
        press(&mut cx, "asks-told");
        assert!(shows_task(&cx));
    }
}

#[test]
fn folding_waiting_leaves_what_asks_for_the_reader_above_it() {
    let mut cx = seen_by(Some(EDDY), true);
    press(&mut cx, "section-waiting");
    has(&cx, &["1 thing waits on you", "Payment words", "4 waiting"]);
    assert!(cx.find("task-1702").is_none());
    press(&mut cx, "asks-answer");
    assert_eq!(cx.host().visited(LinkPlace::Beside), [ROOM]);
}

#[test]
fn a_question_asked_inside_a_task_is_answered_there() {
    let wait = |link: &str| {
        let wait = ::task::Wait {
            link: format!("duck://example-0a1b2c3d/@ducktape-industries/{link}"),
            awaited: Some(EDDY),
            state: WaitState::Waiting,
            at: at(21, NOW - 2 * HOUR),
        };
        vec![(ASKS_EDDY, wait)]
    };
    let in_the_talk = "conversations/%40ducktape-industries/task/task/1720/9";
    let cases = [
        ("task/1720/9", false),
        ("task/1720/9", true),
        (in_the_talk, false),
        (in_the_talk, true),
    ];
    for (link, touch) in cases {
        let cx = asking_by(&[ASKS_EDDY], Arc::default(), move || wait(link));
        let mut cx = sees(cx, Some(EDDY), touch);
        reads_in_order(
            &cx,
            &["What does the card say?", "Answer", "Payment words,"],
        );
        lacks(&cx, &["In this task,"]);
        let shown = cx.texts();
        let answer = shown.iter().position(|said| said == "Answer");
        let above = &shown[..answer.unwrap_or(shown.len())];
        assert!(above.iter().all(|text| !text.is_empty()), "{shown:?}");
        press(&mut cx, "asks-answer");
        assert!(shows_task(&cx), "the task opens, where it is answered");
        assert!(cx.host().visited(LinkPlace::Beside).is_empty());
        has(&cx, &["Waits for your answer"]);
        assert!(cx.find("task-answer").is_none(), "the field is under it");
        details(&mut cx);
        has(&cx, &["Waits for your answer in this task"]);
        assert!(!cx.interactivity("task-wait-0").focusable);
    }
}

#[test]
fn a_card_tells_its_own_and_pressed_again_answers_it() {
    let cx = asking(&[ASKS_EDDY, ALSO_EDDY], Arc::default());
    let mut cx = sees(cx, Some(EDDY), true);
    has(&cx, &["2 things wait on you", "In a conversation,"]);
    let card = format!("asks-card-{}", named(ALSO_EDDY, OTHER_TASK));
    press(&mut cx, &card);
    has(&cx, &["On another task,", "5 hours ago"]);
    assert!(cx.host().visited(LinkPlace::Beside).is_empty());
    press(&mut cx, &card);
    assert_eq!(cx.host().visited(LinkPlace::Beside), [OTHER_TASK]);
}

#[test]
fn a_question_says_its_own_words_and_what_waits_for_an_act_beside_it_has_a_card_of_its_own() {
    let asked_in = "duck://example-0a1b2c3d/@ducktape-industries/task/1720/7";
    let waits = move || {
        let wait = |link: &str, awaited, hours: u64| ::task::Wait {
            link: link.into(),
            awaited: Some(awaited),
            state: WaitState::Waiting,
            at: at(21, NOW - hours * HOUR),
        };
        vec![
            (ASKS_EDDY, wait(asked_in, EDDY, 2)),
            (ASKS_EDDY, wait(CHANGE, KEVIN, 3)),
            (ASKS_EDDY, wait(OTHER_TASK, EDDY, 4)),
        ]
    };
    for touch in [false, true] {
        let cx = asking_by(&[ASKS_EDDY], Arc::default(), waits);
        let mut cx = sees(cx, Some(EDDY), touch);
        has(&cx, &["2 things wait on you", "4 waiting"]);
        reads_in_order(&cx, &[ASKED_FOR, "Answer", "Payment words,"]);
        lacks(&cx, &["In this task,", "Payment words"]);
        // The words it turned from stay in the tree to be rolled off, so what is told is read by its name.
        let told = |cx: &TestAppContext| cx.interactivity("asks-told").aria.label.clone();
        assert_eq!(told(&cx).as_deref(), Some(ASKED_FOR));
        press(&mut cx, "asks-lay");
        reads_in_order(&cx, &[ASKED_FOR, "Payment words,", "2 hours ago"]);
        lacks(&cx, &["In this task,"]);
        press(&mut cx, "asks-lay");
        let card = format!("asks-card-{}", named(ASKS_EDDY, OTHER_TASK));
        press(&mut cx, &card);
        reads_in_order(&cx, &["Payment words", "On another task,"]);
        assert_eq!(told(&cx).as_deref(), Some("Payment words"));
    }
}

fn most_lines_told(cx: &TestAppContext) -> usize {
    let mut nodes = vec![cx.node("asks-told")];
    let mut most = 0;
    while let Some(node) = nodes.pop() {
        nodes.extend(node.children());
        let style = node.style().map(|id| &cx.styles()[id]);
        let lines = style.and_then(|style| style.text.line_clamp);
        most = most.max(lines.unwrap_or_default());
    }
    most
}

#[test]
fn the_words_told_keep_their_room_while_a_hand_is_on_the_cards() {
    let cx = asking(&[ASKS_EDDY, ALSO_EDDY], Arc::default());
    let mut cx = sees(cx, Some(EDDY), false);
    let whole = most_lines_told(&cx);
    assert!(whole > 1);
    cx.simulate_bounds("asks-title", (20., 60.), (400., 22.));
    cx.simulate_bounds("asks-said", (20., 86.), (400., 20.));
    cx.simulate_bounds("asks-cards-places", (20., 120.), (52., 32.));
    let position = view::Point {
        x: px(60.),
        y: px(130.),
    };
    let over = view::MouseMoveEvent {
        position,
        ..Default::default()
    };
    cx.simulate_mouse_move("asks-cards", over);
    cx.run_until_parked();
    has(&cx, &["On another task,"]);
    assert_eq!(most_lines_told(&cx), 1);
    cx.simulate_hover("asks-cards", false);
    cx.run_until_parked();
    assert_eq!(most_lines_told(&cx), whole);
    press(&mut cx, "asks-place");
    assert_eq!(cx.host().visited(LinkPlace::Beside), [OTHER_TASK]);
}

#[test]
fn all_that_waits_on_the_reader_is_laid_out_a_line_each_and_stays_so() {
    let host = || asking(&[ASKS_EDDY, ALSO_EDDY], Arc::default());
    let mut cx = sees(host(), Some(EDDY), false);
    press(&mut cx, "asks-lay");
    assert!(cx.find("asks-cards").is_none());
    has(&cx, &["Payment words", "Role names"]);
    let snapshot = cx.snapshot().unwrap();
    let mut restored = host();
    restored.restore::<Tasks>(&snapshot).unwrap();
    seat(&mut restored, Some(EDDY), false);
    let lines = [named(ASKS_EDDY, ROOM), named(ALSO_EDDY, OTHER_TASK)];
    let lines = lines.map(|named| format!("asks-{named}"));
    for line in &lines {
        assert!(restored.find(line).is_some(), "{line}");
    }
    press(&mut restored, &lines[1]);
    assert_eq!(restored.host().visited(LinkPlace::Beside), [OTHER_TASK]);
    press(&mut restored, "asks-lay");
    assert!(restored.find("asks-cards").is_some());
}

#[test]
fn a_reader_nothing_waits_on_reads_whose_answer_a_task_waits_for() {
    for account in [None, Some(15)] {
        let cx = seen_by(account, false);
        assert!(cx.find("asks").is_none());
        has(&cx, &["5 waiting", "Payment words", "eddy’s answer"]);
    }
}

#[test]
fn each_waiting_row_says_what_it_waits_on_and_one_that_names_nothing_is_stopped() {
    for touch in [false, true] {
        let cx = seen_by(None, touch);
        has(
            &cx,
            &[
                "eddy’s answer",
                "After: a code change",
                "After: another task",
                "What it waited for is over, and tech could not be told.",
                "Nothing says what it waits for.",
            ],
        );
    }
}

#[test]
fn a_wait_on_a_tag_is_never_called_a_code_change() {
    const TAG: &str = "duck://example-0a1b2c3d/@ducktape-industries/forge/app/ref/refs/tags/v1";
    let waits = || {
        let wait = ::task::Wait {
            link: TAG.into(),
            awaited: None,
            state: WaitState::Waiting,
            at: at(21, NOW - 6 * HOUR),
        };
        vec![(1702, wait)]
    };
    let labelled = |cx: &TestAppContext| {
        cx.host().handle::<Asked<programs_role::Contract>>(|query| {
            let programs_role::Query::Program(program) = query else {
                return Err(Error::new("unavailable", "The node is away."));
            };
            Ok(programs_role::Reply::Program {
                height: 1,
                entry: Some(programs_role::Entry {
                    program,
                    code: abi::BlobId::Sha256([1; 32]),
                    params: Vec::new(),
                }),
            })
        });
        cx.host().handle::<BlobSection>(|_| {
            let interface = ::program::schema::interface::<forge::Forge>();
            Ok(Some(Sectioned {
                section: Some(abi::encode(&interface)),
            }))
        });
        cx.host().handle::<Asked<forge::Forge>>(|query| {
            let forge::Query::LinkPreviews(asked) = query else {
                return Err(Error::new("unavailable", "The node is away."));
            };
            let tag = |path| (path, Some("tag v1 in app".to_owned()));
            let items = asked.paths.into_iter().map(tag);
            Ok(forge::Reply::LinkPreviews(page(items.collect())))
        });
    };
    for touch in [false, true] {
        let unread = sees(asking_by(&[], Arc::default(), waits), None, touch);
        has(&unread, &["After: Forge · app/ref/refs/tags/v1"]);
        lacks(&unread, &["After: a code change"]);

        let cx = asking_by(&[], Arc::default(), waits);
        labelled(&cx);
        let mut cx = sees(cx, None, touch);
        has(&cx, &["After: tag v1 in app"]);
        open_task(&mut cx, 1702);
        has(&cx, &["Waits for tag v1 in app"]);
        press(&mut cx, "turn-21");
        assert_eq!(cx.host().visited(LinkPlace::Beside), [TAG]);
    }
}

#[test]
fn a_waiting_task_says_beside_who_does_it_what_holds_it_and_a_press_opens_it() {
    let untold = "What it waited for is over, and tech could not be told.";
    let cases = [
        (ASKS_EDDY, "Waits for eddy and programs #1490", ROOM),
        (1702, "Waits for programs #1490", CHANGE),
        (1601, untold, OTHER_TASK),
    ];
    for touch in [false, true] {
        for (task, said, link) in &cases {
            let mut cx = seen_by(None, touch);
            open_task(&mut cx, *task);
            let beside = |two: &[String]| two == ["tech", said];
            assert!(cx.texts().windows(2).any(beside), "{:?}", cx.texts());
            press(&mut cx, "turn-21");
            assert_eq!(cx.host().visited(LinkPlace::Beside), [*link]);
        }
    }
}

#[test]
fn a_task_on_hold_until_someone_speaks_asks_them_nothing_and_says_so() {
    let held = || {
        let wait = ::task::Wait {
            link: HELD_IN.into(),
            awaited: Some(EDDY),
            state: WaitState::Waiting,
            at: at(21, NOW - 2 * HOUR),
        };
        vec![(ASKS_EDDY, wait)]
    };
    let readers = [
        (Some(EDDY), "On hold until you speak"),
        (Some(15), "On hold until eddy speaks"),
    ];
    for touch in [false, true] {
        for (reader, said) in readers {
            let cx = asking_by(&[], Arc::default(), held);
            let mut cx = sees(cx, reader, touch);
            assert!(cx.find("asks").is_none());
            has(&cx, &[said]);
            open_task(&mut cx, ASKS_EDDY);
            has(&cx, &[said]);
            assert!(cx.find("task-answer").is_none());
            press(&mut cx, "turn-21");
            assert_eq!(cx.host().visited(LinkPlace::Beside), [HELD_IN]);
            details(&mut cx);
            lacks(&cx, &["Waits for your answer in a conversation"]);
        }
    }
}

#[test]
fn a_task_opened_by_the_one_it_waits_on_offers_the_answer_first() {
    let mut cx = seen_by(Some(EDDY), true);
    open_task(&mut cx, ASKS_EDDY);
    has(&cx, &["Waits for your answer"]);
    press(&mut cx, "task-answer");
    assert_eq!(cx.host().visited(LinkPlace::Beside), [ROOM]);
    open_task(&mut cx, 1702);
    assert!(cx.find("task-answer").is_none(), "it waits on a change");
    open_task(&mut cx, 1601);
    assert!(
        cx.find("task-answer").is_none(),
        "the reader answered already"
    );
}

#[test]
fn a_task_waiting_on_two_things_shows_each_reader_the_one_they_end_and_its_details_list_both() {
    let mut cx = seen_by(Some(KEVIN), true);
    has(&cx, &["1 thing waits on you", "Role names", "4 hours ago"]);
    open_task(&mut cx, ALSO_EDDY);
    reads_in_order(&cx, &["Waits for your answer", "Answer"]);
    lacks(&cx, &["Waits for another task"]);
    details(&mut cx);
    reads_in_order(
        &cx,
        &[
            "Waits for another task",
            "Waits for your answer in a conversation",
        ],
    );
    for (line, link) in [("task-wait-0", OTHER_TASK), ("task-wait-1", ROOM)] {
        press(&mut cx, line);
        let opened = cx.host().visited(LinkPlace::Beside);
        assert_eq!(opened.last().map(String::as_str), Some(link));
    }
}

#[test]
fn a_waiting_task_that_names_nothing_says_so_and_opens_nothing() {
    for touch in [false, true] {
        let mut cx = seen_by(None, touch);
        open_task(&mut cx, 1590);
        has(&cx, &["Nothing says what it waits for."]);
        assert!(!cx.interactivity("turn-21").focusable);
    }
}

#[test]
fn the_block_that_ends_a_wait_takes_its_task_from_what_waits_on_the_reader() {
    let answered = Arc::new(AtomicBool::new(false));
    let mut cx = sees(hosting(answered.clone()), Some(EDDY), false);
    press(&mut cx, "asks-told");
    has(&cx, &["1 thing waits on you"]);
    assert!(cx.find("task-answer").is_some());
    answered.store(true, Ordering::SeqCst);
    parts::a_block_moved_it(&mut cx);
    assert!(cx.find("asks").is_none());
    assert!(cx.find("task-answer").is_none());
    has(&cx, &["1 under way", "Payment words"]);
}

#[test]
fn how_long_the_reader_was_waited_on_grows_older_alone() {
    let mut cx = seen_by(Some(EDDY), true);
    has(&cx, &["2 hours ago"]);
    let renders = cx.renders();
    head_at(&mut cx, NOW + 1000);
    assert_eq!(cx.renders(), renders, "a second moves no age");
    head_at(&mut cx, NOW + HOUR);
    has(&cx, &["3 hours ago"]);
}
