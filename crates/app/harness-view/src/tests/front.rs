//! Everyone's work under a hand: what stopped and what goes on by itself, what waits on whom, who is
//! at what, and the day by the hour.
use super::coding_agent::{UNTAKEN, run_by_a_program};
use super::work::{
    INVOICES, LEDGER, RECEIPTS, REMINDERS, at_a_task, by_work, goes_on, in_order, spent_in, working,
};
use super::*;
use view::methods::LinkVisit;

const HOUR: u64 = 3_600_000;
const OVERLOADED: &str = "the model refused the request (529): {\"type\":\"overloaded\"}";
const REFUSED: &str = "the model refused the request (400): {\"type\":\"error\"}";

fn row_of(conversation: u64) -> String {
    format!("work-ducktape-industries/task task {conversation}")
}

fn every_line_slides_once(cx: &TestAppContext) {
    use view::wire::Node;
    fn walk(node: &Node, boxes: usize, wrong: &mut Vec<(usize, String)>) {
        let motion = node.interactivity().and_then(|own| own.motion.as_ref());
        let slides = motion.is_some_and(|motion| motion.moves.is_some());
        let boxes = boxes + usize::from(slides);
        let is_a_line_astray = matches!(node, Node::Text(_)) && boxes != 1;
        if is_a_line_astray {
            wrong.push((boxes, format!("{node:?}")));
        }
        let children = node.children().iter();
        children.for_each(|child| walk(child, boxes, wrong));
    }
    let mut wrong = Vec::new();
    walk(cx.node("front"), 0, &mut wrong);
    assert!(wrong.is_empty(), "{wrong:?}");
}

fn receipts_failed(text: &str) -> Net {
    let mut net = working();
    net.failing = vec![harness::FinalError {
        text: text.into(),
        ..failing::failing(RECEIPTS, 1)
    }];
    net
}

#[test]
fn what_is_asked_again_by_itself_is_at_work_and_not_stopped() {
    let mut net = receipts_failed(REFUSED);
    net.wakes = vec![(RECEIPTS, harness::Wake::Retry { at: 9100 })];
    let (cx, _) = seated_wearing(net, EDDY, by_work);
    assert!(!cx.has_text("1 stopped"), "{:?}", cx.texts());
    in_order(
        &cx,
        &[
            "2 being worked on now",
            "Keep receipts for seven years",
            "asking again by itself",
        ],
    );
}

#[test]
fn a_providers_own_answer_stands_behind_the_words_it_was_refused_in() {
    let (mut cx, _) = seated_wearing(receipts_failed(REFUSED), EDDY, by_work);
    assert!(cx.has_text("The model refused the request (400)"));
    assert!(!cx.has_text(REFUSED), "{:?}", cx.texts());
    cx.simulate_click("The whole error: Keep receipts for seven years");
    cx.run_until_parked();
    assert!(cx.has_text(REFUSED), "{:?}", cx.texts());
    every_line_slides_once(&cx);
    cx.host().handle::<ClipboardWrite>(|_| Ok(()));
    cx.simulate_click("Copy the whole error: Keep receipts for seven years");
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<ClipboardWrite>(), [REFUSED]);
    assert_eq!(cx.answers(), [(1, "Copied")]);
    cx.simulate_click("The whole error: Keep receipts for seven years");
    cx.run_until_parked();
    assert!(!cx.has_text(REFUSED), "{:?}", cx.texts());
}

#[test]
fn a_press_asks_the_model_of_what_stopped_again() {
    let (mut cx, _) = seated_wearing(receipts_failed(REFUSED), EDDY, by_work);
    cx.simulate_click("Try again: Keep receipts for seven years");
    cx.run_until_parked();
    let sent = cx.host().requests::<Submit<harness::Harness>>();
    assert_eq!(sent, [harness::Op::Retry { thread: RECEIPTS }]);
}

#[test]
fn what_stopped_with_no_account_ready_leads_to_models() {
    let mut net = receipts_failed(REFUSED);
    net.serving = Vec::new();
    let (mut cx, _) = seated_wearing(net, EDDY, by_work);
    assert!(again(&cx, RECEIPTS).is_none(), "it would stop the same way");
    cx.simulate_click("Open Models: Keep receipts for seven years");
    assert_eq!(cx.host().visited(LinkPlace::Here), [MODELS]);
}

#[test]
fn what_stopped_for_want_of_who_runs_its_agent_is_asked_again_only_once_somebody_does() {
    let mut net = run_by_a_program(receipts_failed(REFUSED));
    net.untaken = Some(UNTAKEN);
    let (mut cx, shared) = seated_wearing(net, EDDY, by_work);
    assert!(again(&cx, RECEIPTS).is_none(), "it would stop the same way");
    assert!(!cx.has_text("Open Models"), "no account mends it");
    shared.borrow_mut().untaken = None;
    cx.host().stand::<harness::Harness>().moved();
    cx.run_until_parked();
    assert!(again(&cx, RECEIPTS).is_some(), "{:?}", cx.texts());
}

#[test]
fn what_stopped_is_asked_again_where_it_would_go_on_though_no_new_one_begins() {
    let mut net = run_by_a_program(receipts_failed(REFUSED));
    net.untaken = Some(UNTAKEN);
    net.begun = vec![RECEIPTS];
    let (cx, _) = seated_wearing(net, EDDY, by_work);
    assert!(again(&cx, RECEIPTS).is_some(), "{:?}", cx.texts());
}

fn again(cx: &TestAppContext, conversation: u64) -> Option<&view::wire::Interactivity> {
    use view::wire::Node;
    fn under<'a>(node: &'a Node, key: &str) -> Option<&'a Node> {
        match node.key() == Some(key) {
            true => Some(node),
            false => (node.children().iter()).find_map(|child| under(child, key)),
        }
    }
    under(cx.node(&row_of(conversation)), "again")?.interactivity()
}

pub(super) fn two_stopped() -> Net {
    let mut net = receipts_failed(REFUSED);
    net.threads.push(three_days_ago(REMINDERS));
    net.failing.push(harness::FinalError {
        text: OVERLOADED.into(),
        ..failing::failing(REMINDERS, 1)
    });
    net
}

#[test]
fn only_the_one_asked_again_is_busy() {
    let (mut cx, _) = seated_wearing(two_stopped(), EDDY, by_work);
    cx.host().never::<Submit<harness::Harness>>();
    cx.simulate_click("Try again: Remind whoever pays late");
    cx.run_until_parked();
    let asked = &again(&cx, REMINDERS).expect("it says it is asked").aria;
    let other = &again(&cx, RECEIPTS).expect("it waits").aria;
    assert_eq!((asked.busy, other.busy), (true, false));
    assert_eq!(other.disabled, Some(true));
}

#[test]
fn a_press_under_what_stopped_says_which_work_it_is_for() {
    let (mut cx, _) = seated_wearing(two_stopped(), EDDY, by_work);
    cx.simulate_click("The whole error: Remind whoever pays late");
    cx.run_until_parked();
    assert!(cx.has_text(OVERLOADED), "{:?}", cx.texts());
    assert!(!cx.has_text(REFUSED), "{:?}", cx.texts());
    cx.simulate_click("Try again: Remind whoever pays late");
    cx.run_until_parked();
    let sent = cx.host().requests::<Submit<harness::Harness>>();
    assert_eq!(sent, [harness::Op::Retry { thread: REMINDERS }]);
}

#[test]
fn more_of_what_finished_and_more_of_what_waits_are_told_apart() {
    let mut net = working();
    let finished = (300..320).map(|conversation| at_a_task(conversation, SCOUT));
    let waiting = (200..220).map(|conversation| thread(conversation, SCOUT, EDDY, ""));
    let held = (200..220).map(|conversation| goes_on(conversation, conversation, SCOUT, 12));
    net.under_way.extend(held);
    for row in finished.chain(waiting) {
        net.usage.push(spent_in(SCOUT, row.id));
        net.threads.push(row);
    }
    let (mut cx, _) = seated_wearing(net, EDDY, by_work);
    cx.simulate_click("work-waiting");
    cx.run_until_parked();
    for more in ["Show more finished", "Show more waiting"] {
        let before = cx.texts().len();
        cx.simulate_click(more);
        cx.run_until_parked();
        assert!(cx.texts().len() > before, "{more}: {:?}", cx.texts());
    }
    every_line_slides_once(&cx);
}

fn three_days_ago(conversation: u64) -> ThreadRow {
    let mut row = at_a_task(conversation, SCOUT);
    row.last_time = LAST_TIME - 72 * HOUR;
    row
}

#[test]
fn everything_that_stopped_is_told_whatever_day_it_stopped() {
    let mut net = receipts_failed(REFUSED);
    net.threads.push(three_days_ago(REMINDERS));
    net.failing.push(harness::FinalError {
        text: "no answer to it is coming".into(),
        ..failing::failing(REMINDERS, 1)
    });
    let (mut cx, _) = seated_wearing(net, EDDY, by_work);
    assert!(cx.has_text("2 stopped"), "{:?}", cx.texts());
    for conversation in [RECEIPTS, REMINDERS] {
        assert!(cx.find(&row_of(conversation)).is_some(), "{conversation}");
    }
    assert!(cx.has_text("The model refused the request (400)"));
    cx.simulate_click("Remind whoever pays late stopped");
    cx.run_until_parked();
    assert!(cx.find("conversation-back").is_some(), "{:?}", cx.texts());
}

#[test]
fn what_waits_on_the_reader_stays_until_it_is_answered_whatever_day_it_last_moved() {
    let mut net = working();
    net.threads.push(three_days_ago(REMINDERS));
    net.due = vec![REMINDERS];
    net.owed = |_, number| matches!(number, "41" | "44").then_some(EDDY);
    let (mut cx, shared) = seated_wearing(net, EDDY, by_work);
    assert!(cx.has_text("2 things wait on you"), "{:?}", cx.texts());
    let card = format!("asks-card-ducktape-industries/task task {REMINDERS}");
    assert!(cx.find(&card).is_some(), "{:?}", cx.texts());
    shared.borrow_mut().due.clear();
    cx.host().stand::<notifications_trait::Asked>().moved();
    cx.run_until_parked();
    assert!(cx.has_text("1 thing waits on you"), "{:?}", cx.texts());
    assert!(cx.find(&card).is_none(), "{:?}", cx.texts());
    assert!(cx.has_text("1 finished"), "what left is not finished");
}

#[test]
fn one_agent_that_moves_at_work_due_the_reader_is_asked_about_at_that_work_alone() {
    let mut net = working();
    net.threads.push(three_days_ago(REMINDERS));
    net.due = vec![RECEIPTS, REMINDERS];
    let (cx, shared) = seated_wearing(net, EDDY, by_work);
    let moves = task_link(&three_days_ago(REMINDERS));
    let ends = |row: &mut ThreadRow| row.closed |= row.id == REMINDERS;
    shared.borrow_mut().threads.iter_mut().for_each(ends);
    let node = cx.host().stand::<agents_trait::Asked>();
    let asked: Vec<String> = (node.moved().into_iter())
        .filter_map(|asked| match asked {
            agents_trait::Query::Standing {
                of: agents_trait::Which::Link(link),
                ..
            } => Some(link),
            _ => None,
        })
        .collect();
    assert_eq!(asked, Vec::from_iter(moves));
}

#[test]
fn what_waits_is_counted_as_waiting_though_no_row_of_it_is_drawn() {
    let mut net = working();
    for conversation in 300..320 {
        net.threads.push(at_a_task(conversation, SCOUT));
        net.usage.push(spent_in(SCOUT, conversation));
    }
    net.owed = |program, number| {
        let last: u64 = number.parse().ok()?;
        match (program, last) {
            (::task::PROGRAM, 300..=302) => Some(EDDY),
            (::task::PROGRAM, 303..=306) => Some(ADA),
            _ => None,
        }
    };
    let (cx, _) = seated_wearing(net, EDDY, by_work);
    in_order(
        &cx,
        &[
            "3 things wait on you",
            "4 waiting on others",
            "from the last 24 hours",
            "4 things, the oldest for ",
        ],
    );
    assert!(cx.has_text("15 finished"), "{:?}", cx.texts());
}

#[test]
fn what_waits_on_someone_else_is_one_line_that_opens_to_what_waits() {
    let mut net = working();
    net.owed = |program, number| ((program, number) == (::task::PROGRAM, "41")).then_some(ADA);
    let (mut cx, _) = seated_wearing(net, EDDY, by_work);
    assert!(!cx.has_text("1 thing waits on you"), "{:?}", cx.texts());
    in_order(&cx, &["1 waiting on others", "Ada", "1 thing, for "]);
    assert!(cx.find(&row_of(LEDGER)).is_none());
    cx.simulate_click(&format!("work-on-{ADA}"));
    cx.run_until_parked();
    in_order(&cx, &["Ada", "Move the ledger to the new store"]);
    every_line_slides_once(&cx);
}

#[test]
fn an_answer_is_given_where_the_thing_that_waits_is() {
    let (mut cx, _) = seated_wearing(working(), EDDY, by_work);
    cx.host().handle::<LinkVisit>(|_| Ok(()));
    cx.simulate_click("asks-answer");
    cx.run_until_parked();
    let link = ducklink::mint("garage#0a1b2c3d", ::task::PROGRAM, &["41"]);
    assert_eq!(cx.host().visited(LinkPlace::Beside), Vec::from_iter(link));
}

#[test]
fn an_agent_at_many_things_shows_the_first_of_them_until_asked_for_all() {
    let mut net = working();
    for id in 200..207 {
        let mut row = thread(id, SCOUT, EDDY, "");
        row.asking = Asking::Asked { upto: 1 };
        net.threads.push(row);
        net.topics.push((id, format!("Piece {id}")));
    }
    let (mut cx, _) = seated_wearing(net, EDDY, by_work);
    in_order(
        &cx,
        &[
            "8 being worked on now",
            "8 things at once",
            "Piece 203",
            "3 more",
        ],
    );
    assert!(!cx.has_text("Piece 204"), "{:?}", cx.texts());
    let rest = format!("work-now-of-{SCOUT}");
    let heard = |cx: &TestAppContext| {
        let label = cx.interactivity(&rest).aria.label.clone();
        label.map(|label| label.to_string())
    };
    assert_eq!(heard(&cx).as_deref(), Some("3 more: Scout"));
    cx.simulate_click(&rest);
    cx.run_until_parked();
    in_order(&cx, &["Piece 204", "Piece 206", "Fewer"]);
    every_line_slides_once(&cx);
    assert_eq!(heard(&cx).as_deref(), Some("Fewer: Scout"));
}

#[test]
fn a_press_on_an_hour_lists_what_finished_in_it_until_the_next_press() {
    let mut net = working();
    let mut early = at_a_task(REMINDERS, SCOUT);
    early.last_time = LAST_TIME - 5 * HOUR;
    net.threads.push(early);
    net.usage.push(harness::UsageRecord {
        time: LAST_TIME - 5 * HOUR,
        ..spent_in(SCOUT, REMINDERS)
    });
    let (mut cx, _) = seated_wearing(net, EDDY, by_work);
    let stand = |cx: &TestAppContext| {
        [REMINDERS, INVOICES].map(|conversation| cx.find(&row_of(conversation)).is_some())
    };
    assert!(cx.has_text("2 finished"), "{:?}", cx.texts());
    assert_eq!(stand(&cx), [true, true]);
    let began = design::clock((LAST_TIME - 5 * HOUR) / HOUR * HOUR);
    let hour = format!("1 at {}", began.replacen(":00", "", 1));
    cx.simulate_click(&hour);
    cx.run_until_parked();
    assert!(cx.has_text(&hour), "{:?}", cx.texts());
    assert_eq!(stand(&cx), [true, false], "{:?}", cx.texts());
    assert!(cx.has_text("2 finished"), "the day is counted whole");
    cx.simulate_click(&hour);
    cx.run_until_parked();
    assert_eq!(stand(&cx), [true, true]);
}

#[test]
fn a_step_an_agent_takes_draws_its_line_again_and_no_other() {
    let (mut cx, shared) = seated_wearing(working(), EDDY, by_work);
    let node = cx.host().stand::<harness::Harness>();
    cx.memo_checks(false);
    cx.drawn_until_parked();
    shared.borrow_mut().turns = vec![harness::TurnNow {
        conversation: 7,
        tools: 2,
        latest: "Reading the deploy log".into(),
        kind: None,
        icon: Default::default(),
        is_on_its_way: Default::default(),
        computer: Default::default(),
    }];
    node.moved();
    let drawn = cx.drawn_until_parked();
    assert!(cx.has_text("Reading the deploy log"), "{:?}", cx.texts());
    let in_the_list = ["agents-listed".to_owned(), format!("agent-{SCOUT}")];
    let on_the_page = drawn.iter().filter(|id| !in_the_list.contains(id));
    let on_the_page: Vec<&String> = on_the_page.collect();
    assert_eq!(on_the_page, ["work-now-7"], "{drawn:?}");
}

fn pressed(cx: &mut TestAppContext, key: &str) -> Option<String> {
    cx.simulate_focus(key);
    cx.simulate_enter(key);
    cx.run_until_parked();
    cx.focused()?.key().map(str::to_owned)
}

fn stands_in_the_agents_beside_it(cx: &mut TestAppContext) {
    cx.simulate_focus("agents-others-rows");
    cx.simulate_key_down("agents-others-rows", "down");
    cx.run_until_parked();
}

#[test]
fn the_press_that_opened_a_piece_of_work_has_the_keys_again_as_its_page_is_left() {
    let finished = row_of(INVOICES);
    let presses = ["opens", "asks-told", "work-now-7", &finished];
    for opened_by in presses {
        let (mut cx, _) = seated_wearing(receipts_failed(REFUSED), EDDY, by_work);
        stands_in_the_agents_beside_it(&mut cx);
        let back = pressed(&mut cx, opened_by);
        assert_eq!(back.as_deref(), Some("conversation-back"), "{opened_by}");
        let left = pressed(&mut cx, "conversation-back");
        assert_eq!(left.as_deref(), Some(opened_by));
    }
}

fn stops_being_at_work(cx: &mut TestAppContext, net: &Shared) {
    {
        let mut net = net.borrow_mut();
        let row = net.threads.iter_mut().find(|row| row.id == 7);
        row.expect("the conversation at work").asking = Asking::Idle;
    }
    cx.host().stand::<harness::Harness>().moved();
    cx.run_until_parked();
}

#[test]
fn work_that_ended_meanwhile_gives_the_keys_to_the_first_press_of_the_page() {
    let (mut cx, net) = seated_wearing(working(), EDDY, by_work);
    pressed(&mut cx, "work-now-7");
    stops_being_at_work(&mut cx, &net);
    let left = pressed(&mut cx, "conversation-back");
    assert!(cx.find("work-now-7").is_none(), "{:?}", cx.texts());
    assert_eq!(left.as_deref(), Some("asks-told"));
}

fn keys_as_who_is_at_work_is_read_late(acts: fn(&mut TestAppContext)) -> Option<String> {
    let (mut cx, net) = seated_wearing(working(), EDDY, by_work);
    pressed(&mut cx, "work-now-7");
    net.borrow_mut().holds = Some(|query| matches!(query, harness::Query::AtWork { .. }));
    pressed(&mut cx, "conversation-back");
    assert!(cx.find("work-now-7").is_none(), "{:?}", cx.texts());
    acts(&mut cx);
    net.borrow_mut().holds = None;
    answer_held(&cx.host());
    cx.run_until_parked();
    assert!(cx.find("work-now-7").is_some(), "{:?}", cx.texts());
    cx.focused()?.key().map(str::to_owned)
}

#[test]
fn the_keys_wait_for_the_line_left_and_stay_where_the_person_went_on() {
    let waited = keys_as_who_is_at_work_is_read_late(|_| {});
    assert_eq!(waited.as_deref(), Some("work-now-7"));
    let went_on = keys_as_who_is_at_work_is_read_late(stands_in_the_agents_beside_it);
    assert_eq!(went_on.as_deref(), Some("agents-others-rows"));
}

#[test]
fn a_line_is_heard_with_how_long_ago_it_moved() {
    let (cx, _) = seated_wearing(working(), EDDY, by_work);
    let line = cx.interactivity(&row_of(INVOICES));
    let heard = line.aria.description.as_deref().unwrap_or_default();
    assert!(heard.contains(" ago. Scout"), "{heard}");
    assert!(is_aged_in_words(heard), "{heard}");
}

#[test]
fn in_large_letters_the_words_of_everyones_work_are_read_whole() {
    let (mut cx, _) = seated_wearing(receipts_failed(REFUSED), EDDY, by_work);
    let words = [
        "Keep receipts for seven years",
        "Finding why payments is slow",
        "Send invoices on the first of the month",
        "Scout · Invoices go out on the first.",
        "in the last 24 hours",
    ];
    let held = |cx: &TestAppContext| {
        let cut = cx.cut();
        words.map(|words| {
            assert!(cx.has_text(words), "{words}: {:?}", cx.texts());
            cut.iter().any(|cut| cut == words)
        })
    };
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    assert_eq!(held(&cx), [true; 5]);
    cx.simulate_resize(125., 271.);
    cx.run_until_parked();
    assert_eq!(held(&cx), [false; 5]);
}
