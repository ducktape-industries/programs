//! The three looks: the work page's shelves and one piece of work, an agent's asks and answers, the
//! log as it was, and what one look kept opened by another.
use super::*;
use view::{Point, ScrollDelta, ScrollSource, TouchPhase};

type Dress = fn(&mut Agents);

const LEDGER: u64 = 41;
const INVOICES: u64 = 42;
const RECEIPTS: u64 = 43;
const REMINDERS: u64 = 44;

fn task_of(conversation: u64) -> &'static str {
    match conversation {
        LEDGER => "Move the ledger to the new store",
        INVOICES => "Send invoices on the first of the month",
        RECEIPTS => "Keep receipts for seven years",
        REMINDERS => "Remind whoever pays late",
        other => panic!("no task is worked on in conversation {other}"),
    }
}

fn at_a_task(conversation: u64, agent: u64) -> ThreadRow {
    let place = format!("ducktape-industries/task task {conversation}");
    thread(conversation, agent, EDDY, &place)
}

fn spent_in(agent: u64, conversation: u64) -> harness::UsageRecord {
    harness::UsageRecord {
        agent,
        conversation,
        ..interval_usage::sample()
    }
}

pub(super) fn waiting_for(
    id: u64,
    thread: u64,
    agent: u64,
    event: harness::WaitFor,
) -> harness::WaitRow {
    harness::WaitRow {
        id,
        agent,
        thread,
        made: 9000,
        event,
        ended: None,
    }
}

pub(super) fn posts(seq: u64, text: &str) -> Frame {
    let input = serde_json::json!({ "text": text }).to_string();
    frame(
        seq,
        Body::Turn {
            model: SONNET.into(),
            config: SNAPSHOT,
            said: vec![Said::ToolUse {
                id: format!("toolu_post_{seq}"),
                name: "post".into(),
                input,
            }],
            stop: Stop::EndTurn,
            usage: Usage::default(),
        },
    )
}

fn invoices_asked_again(net: &mut Net) {
    let row = net.threads.iter_mut().find(|row| row.id == INVOICES);
    row.expect("the invoices' conversation").frames = 4;
    net.frames.extend([
        (INVOICES, post(3, "Do reminders go out?")),
        (INVOICES, posts(4, "Reminders go out too.")),
    ]);
}

fn of_frames(query: &harness::Query) -> bool {
    matches!(query, harness::Query::Gists { .. })
}

fn working() -> Net {
    let mut net = Net::default();
    let mut invoices = at_a_task(INVOICES, SCOUT);
    invoices.closed = true;
    invoices.frames = 2;
    net.threads.extend([
        at_a_task(LEDGER, ATLAS),
        invoices,
        at_a_task(RECEIPTS, ATLAS),
    ]);
    net.frames.extend([
        (INVOICES, post(1, "Send the invoices on time")),
        (INVOICES, posts(2, "**Invoices** go out on the first.")),
    ]);
    net.usage = vec![
        spent_in(SCOUT, 7),
        spent_in(ATLAS, LEDGER),
        spent_in(SCOUT, INVOICES),
        spent_in(ATLAS, RECEIPTS),
    ];
    let eddys_answer = harness::WaitFor::Message {
        channel: "general".into(),
        from: Some(EDDY),
        mentions_me: false,
    };
    let a_change = harness::WaitFor::Change {
        repo: "payments".into(),
        n: 12,
    };
    net.armed = vec![
        waiting_for(1, LEDGER, ATLAS, eddys_answer),
        waiting_for(2, RECEIPTS, ATLAS, a_change),
    ];
    net.topics = vec![(7, "Finding why payments is slow".into())];
    net
}

pub(super) fn answers_places(cx: &TestAppContext) {
    cx.host()
        .handle::<Query<::conversations::Conversations>>(|query| match query {
            ::conversations::Query::PlaceLabel { at } => {
                let task: u64 = at.resource.id.parse().expect("a task's number");
                Ok(::conversations::Reply::Label(Some(
                    ::conversations::Label {
                        path: vec![task.to_string()],
                        title: task_of(task).into(),
                    },
                )))
            }
            other => panic!("unexpected query: {other:?}"),
        });
}

fn dressed(net: Net, dress: Dress) -> TestAppContext {
    seated_wearing(net, EDDY, dress).0
}

fn by_work(agents: &mut Agents) {
    agents.wear(Look::Work);
}

fn by_asks(agents: &mut Agents) {
    agents.wear(Look::Activity);
}

fn in_order(cx: &TestAppContext, texts: &[&str]) {
    let drawn = cx.texts();
    let mut from = 0;
    for text in texts {
        let at = drawn[from..].iter().position(|drawn| drawn.contains(text));
        let at = at.unwrap_or_else(|| panic!("{text} in its order: {drawn:?}"));
        from += at + 1;
    }
}

fn holds_each_shelf(cx: &TestAppContext) {
    in_order(
        cx,
        &[
            "Waiting on a person",
            "Only waits an agent recorded.",
            "Move the ledger to the new store",
            "Atlas · Waiting on Eddy’s answer in #general",
            "Working now",
            "Finding why payments is slow",
            "Scout · #general",
            "Finished in the last day",
            "Send invoices on the first of the month",
            "Scout · Invoices go out on the first.",
            "Waiting on something else",
            "Show",
        ],
    );
    assert!(!cx.has_text("Keep receipts for seven years"));
}

#[test]
fn everyones_work_opens_first_what_needs_a_person_above_and_what_waits_folded() {
    let mut cx = dressed(working(), by_work);
    holds_each_shelf(&cx);
    cx.simulate_click("work-waiting-more");
    cx.run_until_parked();
    in_order(
        &cx,
        &[
            "Keep receipts for seven years",
            "Atlas · Waiting on payments #12 · Refund once · open",
        ],
    );
}

#[test]
fn a_phone_opens_with_the_same_work() {
    let mut cx = dressed(working(), by_work);
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    holds_each_shelf(&cx);
}

#[test]
fn a_day_in_which_no_agent_moved_says_so() {
    let mut net = Net::default();
    net.usage.clear();
    for thread in &mut net.threads {
        thread.asking = Asking::Idle;
        thread.last_time = 1;
    }
    let cx = dressed(net, by_work);
    assert!(cx.has_text("Nothing in the last day"), "{:?}", cx.texts());
}

#[test]
fn a_row_opens_what_was_asked_in_that_work_and_what_came_of_it() {
    let mut cx = dressed(working(), by_work);
    cx.simulate_click("work-ducktape-industries/task task 42");
    cx.run_until_parked();
    in_order(
        &cx,
        &[
            "Write to Scout",
            "Send invoices on the first of the month",
            "Task 42",
            "Ada",
            "Send the invoices on time",
            "Scout",
            "Answered",
            "Invoices go out on the first.",
        ],
    );
    assert!(!cx.has_text("Move the ledger to the new store"));
}

#[test]
fn an_agents_first_tab_goes_by_what_it_was_asked() {
    let mut cx = dressed(working(), by_asks);
    assert!(!cx.has_text("Waiting on a person"), "{:?}", cx.texts());
    cx.simulate_click("agent-12");
    cx.run_until_parked();
    in_order(
        &cx,
        &[
            "Working now",
            "Why is payments slow?",
            "Before that",
            "Send the invoices on time",
        ],
    );
}

#[test]
fn what_stopped_on_an_error_stands_apart_from_what_waits_on_a_person() {
    let mut net = working();
    net.failing = vec![failing::failing(RECEIPTS, 1)];
    let cx = dressed(net, by_work);
    in_order(
        &cx,
        &[
            "Stopped on an error",
            "Keep receipts for seven years",
            "Waiting on a person",
            "Move the ledger to the new store",
        ],
    );
}

#[test]
fn work_that_moves_is_drawn_with_its_new_answer_and_its_new_name() {
    let (mut cx, shared) = seated_wearing(working(), EDDY, by_work);
    let node = cx.host().stand::<harness::Harness>();
    {
        let mut net = shared.borrow_mut();
        invoices_asked_again(&mut net);
        net.threads.push(at_a_task(REMINDERS, SCOUT));
        net.usage.push(spent_in(SCOUT, REMINDERS));
        net.topics = vec![(7, "Payments is fixed".into())];
    }
    assert!(!cx.has_text("Remind whoever pays late"));
    node.moved();
    cx.run_until_parked();
    for text in [
        "Remind whoever pays late",
        "Scout · Reminders go out too.",
        "Payments is fixed",
    ] {
        assert!(cx.has_text(text), "{text}: {:?}", cx.texts());
    }
}

#[test]
fn a_block_that_moves_none_of_the_work_asks_nothing() {
    let (mut cx, _) = seated_wearing(working(), EDDY, by_work);
    let node = cx.host().stand::<harness::Harness>();
    let before = cx.host().requests::<Query<harness::Harness>>().len();
    node.moved();
    cx.run_until_parked();
    let asked = cx.host().requests::<Query<harness::Harness>>();
    assert_eq!(asked.len(), before, "{:?}", &asked[before..]);
}

#[test]
fn a_conversation_that_moves_reads_only_the_frames_it_gained() {
    let (mut cx, shared) = seated_wearing(working(), EDDY, by_work);
    let node = cx.host().stand::<harness::Harness>();
    let before = cx.host().requests::<Query<harness::Harness>>().len();
    invoices_asked_again(&mut shared.borrow_mut());
    node.moved();
    cx.run_until_parked();
    let asked = cx.host().requests::<Query<harness::Harness>>();
    let gained = harness::Query::Gists {
        thread: INVOICES,
        from: 3,
        page: harness::PageRequest {
            after: None,
            limit: Some(2),
        },
    };
    assert_eq!(asked[before..], [gained]);
    assert!(cx.has_text("Scout · Reminders go out too."));
}

#[test]
fn how_the_days_conversations_stand_is_asked_by_the_block() {
    let mut net = working();
    let more = 200..260;
    net.threads
        .extend(more.clone().map(|id| thread(id, SCOUT, EDDY, "")));
    net.usage.extend(more.map(|id| spent_in(SCOUT, id)));
    let of_a_block = harness::PageRequest::default().limit();
    let moved = net.usage.iter().map(|record| record.conversation);
    let blocks: std::collections::BTreeSet<u64> = moved.map(|id| id / of_a_block).collect();
    let cx = dressed(net, by_work);
    let asked = cx.host().requests::<Query<harness::Harness>>();
    let stand = asked
        .iter()
        .filter(|query| matches!(query, harness::Query::StandingOf { .. }));
    let stand: Vec<&harness::Query> = stand.collect();
    assert_eq!(stand.len(), blocks.len(), "{stand:?}");
}

#[test]
fn a_block_of_conversations_that_is_refused_holds_back_no_other() {
    const FAR: u64 = 900;
    let mut net = working();
    net.threads.push(thread(FAR, SCOUT, EDDY, ""));
    net.usage.push(spent_in(SCOUT, FAR));
    let (mut cx, shared) = seated_wearing(net, EDDY, by_work);
    let node = cx.host().stand::<harness::Harness>();
    assert!(cx.find("work-held").is_some(), "{:?}", cx.texts());
    {
        let mut net = shared.borrow_mut();
        net.refuses = Some(|query| match query {
            harness::Query::StandingOf { conversations, .. } => conversations.contains(&FAR),
            _ => false,
        });
        net.armed.clear();
    }
    node.moved();
    cx.run_until_parked();
    assert!(cx.find("work-held").is_none(), "{:?}", cx.texts());
}

#[test]
fn a_day_that_was_refused_is_read_when_asked_again() {
    let mut net = working();
    net.refuses = Some(|query| matches!(query, harness::Query::UsageThreadHours { .. }));
    let (mut cx, shared) = seated_wearing(net, EDDY, by_work);
    assert!(cx.find("work-refused").is_some(), "{:?}", cx.texts());
    shared.borrow_mut().refuses = None;
    cx.simulate_click("work-retry");
    cx.run_until_parked();
    holds_each_shelf(&cx);
}

#[test]
fn answers_that_were_refused_say_so_and_are_read_at_harness_next_block() {
    let mut net = working();
    net.refuses = Some(of_frames);
    let (mut cx, shared) = seated_wearing(net, EDDY, by_work);
    let node = cx.host().stand::<harness::Harness>();
    assert!(
        cx.find("work-answers-refused").is_some(),
        "{:?}",
        cx.texts()
    );
    shared.borrow_mut().refuses = None;
    node.moved();
    cx.run_until_parked();
    assert!(cx.find("work-answers-refused").is_none());
    holds_each_shelf(&cx);
}

#[test]
fn an_answer_given_off_screen_is_read_when_its_row_is_drawn_again() {
    let (mut cx, shared) = seated_wearing(working(), EDDY, by_work);
    let node = cx.host().stand::<harness::Harness>();
    cx.simulate_click("work-ducktape-industries/task task 41");
    cx.run_until_parked();
    invoices_asked_again(&mut shared.borrow_mut());
    shared.borrow_mut().refuses = Some(of_frames);
    node.moved();
    cx.run_until_parked();
    shared.borrow_mut().refuses = None;
    cx.simulate_click("work-back");
    cx.run_until_parked();
    assert!(
        cx.has_text("Scout · Reminders go out too."),
        "{:?}",
        cx.texts()
    );
}

#[test]
fn an_ask_nobody_answered_does_not_wear_the_answer_before_it() {
    let mut net = working();
    invoices_asked_again(&mut net);
    net.frames.pop();
    net.threads
        .iter_mut()
        .filter(|row| row.id == INVOICES)
        .for_each(|row| row.frames = 3);
    let cx = dressed(net, by_work);
    assert!(!cx.has_text("Invoices go out on the first."));
    assert!(cx.has_text("Send invoices on the first of the month"));
}

#[test]
fn work_its_agent_never_named_is_drawn_by_where_it_is() {
    let mut net = working();
    net.topics.clear();
    net.threads.push(thread(REMINDERS, ATLAS, EDDY, ""));
    net.usage.push(spent_in(ATLAS, REMINDERS));
    net.failing = vec![failing::failing(REMINDERS, 1)];
    let cx = dressed(net, by_work);
    in_order(
        &cx,
        &[
            "Stopped on an error",
            "Conversation 44",
            "Working now",
            "#general",
        ],
    );
}

#[test]
fn a_name_that_was_refused_is_read_again_and_its_work_stands_meanwhile() {
    let mut net = working();
    net.refuses = Some(|query| matches!(query, harness::Query::Topic { thread: INVOICES }));
    let (mut cx, shared) = seated_wearing(net, EDDY, by_work);
    let node = cx.host().stand::<harness::Harness>();
    in_order(&cx, &["Finished in the last day", "Task 42"]);
    shared.borrow_mut().refuses = None;
    node.moved();
    cx.run_until_parked();
    holds_each_shelf(&cx);
}

#[test]
fn a_wait_on_an_agent_harness_does_not_run_is_not_a_wait_on_a_person() {
    let mut net = working();
    net.armed[0].event = harness::WaitFor::Message {
        channel: "general".into(),
        from: Some(PAGER),
        mentions_me: false,
    };
    let cx = dressed(net, by_work);
    assert!(!cx.has_text("Waiting on a person"), "{:?}", cx.texts());
    assert!(cx.has_text("Waiting on something else"));
}

#[test]
fn a_room_that_only_a_wait_names_is_called_by_its_title() {
    const ROOM: &str = "channel-18df5a416a71b5fa-1792250406982472";
    let mut net = working();
    net.rooms.push((ROOM.to_owned(), "payroll".to_owned()));
    net.armed[0].event = harness::WaitFor::Message {
        channel: ROOM.into(),
        from: Some(EDDY),
        mentions_me: false,
    };
    let cx = dressed(net, by_work);
    let held = "Atlas · Waiting on Eddy’s answer in #payroll";
    assert!(cx.has_text(held), "{:?}", cx.texts());
}

fn scout_came_to_the_ledger_last(net: &mut Net) {
    const BESIDE: u64 = 45;
    let mut beside = at_a_task(LEDGER, SCOUT);
    beside.id = BESIDE;
    net.threads.push(beside);
    net.usage.push(spent_in(SCOUT, BESIDE));
}

#[test]
fn a_row_names_the_agent_that_waits_and_not_the_newest_at_that_work() {
    let mut net = working();
    scout_came_to_the_ledger_last(&mut net);
    let cx = dressed(net, by_work);
    holds_each_shelf(&cx);
}

#[test]
fn a_row_names_the_agent_that_stopped_and_not_the_newest_at_that_work() {
    let mut net = working();
    scout_came_to_the_ledger_last(&mut net);
    net.failing = vec![failing::failing(LEDGER, 1)];
    let cx = dressed(net, by_work);
    let stopped = "Atlas · Stopped: invalid_request_error: prompt is too long";
    assert!(cx.has_text(stopped), "{:?}", cx.texts());
}

#[test]
fn work_no_agent_waits_in_is_named_by_the_newest_at_it() {
    let mut net = working();
    scout_came_to_the_ledger_last(&mut net);
    net.armed.clear();
    let cx = dressed(net, by_work);
    in_order(
        &cx,
        &["Move the ledger to the new store", "Scout · Answered"],
    );
}

#[test]
fn work_held_by_several_accounts_waits_on_a_person_when_one_of_them_is() {
    use ::store::standings::{On, Stage, Standing};
    let accounts = Net::default().accounts;
    let faces = accounts.iter().map(|account| account.face());
    let names = view::accounts::Names::of(faces);
    let shelved = |accounts: &[u64]| {
        let on = On::Accounts(accounts.to_vec());
        let owner = Standing {
            stage: Stage::Waiting { on },
            since: NOW,
        };
        let none = (Default::default(), Default::default());
        let (stands, _) = crate::work::stood(&[], &none.0, &none.1, Some(&owner), "");
        crate::work::shelf(&stands, &names)
    };
    assert_eq!(shelved(&[SCOUT, EDDY]), crate::work::Shelf::Held);
    assert_eq!(shelved(&[SCOUT, ATLAS]), crate::work::Shelf::Waiting);
}

#[test]
fn what_one_look_kept_another_opens() {
    let mut cx = dressed(working(), by_work);
    cx.simulate_click("work-ducktape-industries/task task 42");
    cx.run_until_parked();
    let kept = cx.snapshot().unwrap();
    let looks: [(Dress, &str); 3] = [
        (by_work, "Send the invoices on time"),
        (by_asks, "Token use"),
        (|agents| agents.wear(Look::Log), "Token use"),
    ];
    for (dress, opens) in looks {
        cx.restore_dressed::<Agents>(&kept, dress).unwrap();
        cx.host().stream::<ChainHeads>().send(Head {
            height: 9010,
            time: NOW,
            ..Head::default()
        });
        cx.run_until_parked();
        assert!(cx.has_text(opens), "{opens}: {:?}", cx.texts());
    }
}

fn payments_answered(net: &mut Net) {
    let row = net.threads.iter_mut().find(|row| row.id == 7);
    let row = row.expect("the payments conversation");
    row.asking = Asking::Idle;
    row.frames = 4;
    net.frames
        .push((7, posts(4, "The timeout was cut to 0.8 seconds.")));
}

fn stirs(cx: &TestAppContext, agent: u64) -> (usize, bool) {
    fn walk(node: &view::wire::Node, found: &mut (usize, bool)) {
        let pictures = node.children().iter();
        let pictures = pictures.filter(|child| matches!(child, view::wire::Node::Image { .. }));
        let pictures = pictures.count();
        let motion = node.interactivity().and_then(|own| own.motion.as_ref());
        let repeats = motion.is_some_and(|motion| motion.repeat.is_some());
        found.0 += pictures;
        found.1 |= repeats && pictures > 0;
        node.children().iter().for_each(|child| walk(child, found));
    }
    let mut found = (0, false);
    walk(cx.node(&format!("agent-{agent}-face")), &mut found);
    found
}

#[test]
fn an_agent_sleeps_while_it_has_no_work_and_starts_awake_as_it_is_called() {
    const BLINKS: (usize, bool) = (2, true);
    const GLAD_AND_NODS_OFF: (usize, bool) = (4, false);
    const STARTS: (usize, bool) = (3, true);
    const ASKS: (usize, bool) = (1, false);
    for touch in [false, true] {
        let mut net = working();
        net.armed.truncate(1);
        let (mut cx, shared) = seated_wearing(net, EDDY, by_asks);
        let node = cx.host().stand::<harness::Harness>();
        cx.simulate_touch(touch);
        cx.run_until_parked();
        assert_eq!(stirs(&cx, SCOUT), BLINKS, "touch {touch}");
        assert_eq!(stirs(&cx, ATLAS), ASKS, "touch {touch}");

        payments_answered(&mut shared.borrow_mut());
        node.moved();
        cx.run_until_parked();
        assert_eq!(stirs(&cx, SCOUT), GLAD_AND_NODS_OFF, "touch {touch}");

        let payments = |row: &&mut harness::ThreadRow| row.id == 7;
        let mut net = shared.borrow_mut();
        let row = net.threads.iter_mut().find(payments);
        row.expect("the payments conversation").asking = Asking::Running;
        drop(net);
        node.moved();
        cx.run_until_parked();
        assert_eq!(stirs(&cx, SCOUT), STARTS, "touch {touch}");
    }
}

#[test]
fn only_the_first_few_of_a_long_list_doze_as_it_opens_and_the_rest_are_drawn_asleep() {
    let mut net = Net::default();
    net.setups.clear();
    for agent in 101..=112 {
        let name = format!("Agent {agent}");
        net.accounts.push(super::agent(agent, &name, EDDY, true));
        let window = Window::Tokens(200_000);
        net.setups.push(setup(agent, &name, EDDY, window));
        let mut row = thread(1000 + agent, agent, EDDY, "chat/general");
        row.asking = Asking::Idle;
        net.threads.push(row);
        net.topics.push((1000 + agent, name));
    }
    let (cx, _) = seated(net, EDDY);
    let looks: Vec<usize> = (101..=112).map(|agent| stirs(&cx, agent).0).collect();
    let (dozes, sleeps) = looks.split_at(10);
    assert_eq!((dozes, sleeps), ([3; 10].as_slice(), [2; 2].as_slice()));
}

#[test]
fn an_asks_steps_stand_while_it_is_worked_on_and_fold_into_a_line_that_opens_them() {
    let (mut cx, shared) = seated_wearing(working(), EDDY, by_asks);
    let node = cx.host().stand::<harness::Harness>();
    cx.simulate_click("agent-12");
    cx.run_until_parked();
    in_order(
        &cx,
        &["Working now", "Working since", "Forge log", "Thinking"],
    );
    payments_answered(&mut shared.borrow_mut());
    node.moved();
    cx.run_until_parked();
    in_order(
        &cx,
        &[
            "Ada asked Scout",
            "Why is payments slow?",
            "The timeout was cut to 0.8 seconds.",
        ],
    );
    cx.simulate_click("entry-7-1");
    cx.run_until_parked();
    in_order(
        &cx,
        &[
            "after 1 minute",
            "1 step",
            "The timeout was cut to 0.8 seconds.",
        ],
    );
    assert!(!cx.has_text("Forge log"), "{:?}", cx.texts());
    cx.simulate_click("steps-7-1");
    cx.run_until_parked();
    in_order(&cx, &["1 step", "Forge log", "Open the full log"]);
    cx.simulate_click("entry-7-1");
    cx.run_until_parked();
    in_order(&cx, &["Ada asked Scout", "Why is payments slow?"]);
}

#[test]
fn an_agents_day_stands_as_its_reader_drags_the_hand_back_and_as_now_when_it_is_let_go_there() {
    let mut net = working();
    let hour = crate::tokens::HOUR;
    let moved_earlier = |conversation, hours: u64| harness::UsageRecord {
        time: LAST_TIME - hours * hour,
        ..spent_in(SCOUT, conversation)
    };
    net.usage.push(moved_earlier(REMINDERS, 12));
    net.threads.push(at_a_task(REMINDERS, SCOUT));
    let mut cx = dressed(net, by_work);
    cx.simulate_click("agent-12");
    cx.run_until_parked();
    in_order(&cx, &["Last 24 hours", "Now", "Working now"]);
    cx.simulate_bounds("day-track-sensor", (0., 0.), (240., 26.));
    cx.simulate_drag("day-hand", -60., 0.);
    cx.run_until_parked();
    assert!(cx.has_text("Remind whoever pays late"), "{:?}", cx.texts());
    assert!(!cx.has_text("Working now"), "{:?}", cx.texts());
    assert!(!cx.has_text("Send invoices on the first of the month"));
    cx.simulate_drag("day-hand", -120., 0.);
    cx.run_until_parked();
    assert!(cx.has_text("Nothing yet by then"), "{:?}", cx.texts());
    cx.simulate_drag("day-hand", 240., 0.);
    cx.run_until_parked();
    in_order(&cx, &["Now", "Working now"]);
}

fn point(x: f32, y: f32) -> Point<Pixels> {
    Point { x: px(x), y: px(y) }
}

const SAYS_IT_DRAGS: &str = "Drag back to see its work at an earlier time";

fn day_on(touch: bool) -> TestAppContext {
    let mut cx = dressed(working(), by_work);
    if touch {
        cx.simulate_touch(true);
        cx.simulate_resize(390., 844.);
        cx.run_until_parked();
        cx.simulate_click("agents-tab-agents");
        cx.run_until_parked();
    }
    cx.simulate_click("agent-12");
    cx.run_until_parked();
    cx.simulate_bounds("day-track-sensor", (16., 300.), (240., 26.));
    cx.run_until_parked();
    cx
}

/// What the page says the hand stands at, `across` the track of `day_on` as a share of it.
fn stands_at(cx: &TestAppContext, across: f64) -> bool {
    let begins = NOW / crate::tokens::HOUR * crate::tokens::HOUR - 23 * crate::tokens::HOUR;
    let into = across * (NOW - begins) as f64;
    let time = design::clock(begins + into.round() as u64);
    cx.has_text(&format!("By {time}"))
}

#[test]
fn a_day_says_it_can_be_dragged_back_until_it_is_and_a_press_on_it_puts_the_hand_there() {
    for touch in [false, true] {
        let mut cx = day_on(touch);
        assert!(cx.has_text(SAYS_IT_DRAGS), "touch {touch}");
        let pressed = view::MouseDownEvent {
            position: point(136., 310.),
            ..Default::default()
        };
        cx.simulate_mouse_down("day-track", pressed);
        cx.run_until_parked();
        assert!(stands_at(&cx, 0.5), "touch {touch}: {:?}", cx.texts());
        assert!(!cx.has_text(SAYS_IT_DRAGS), "touch {touch}");
        let pane = cx.style("past").min_size.height;
        assert!(
            pane.is_some(),
            "a page that grew shorter would slide the track away"
        );
    }
}

#[test]
fn a_days_track_ends_short_of_its_pane_which_would_cut_the_hand_at_either_end() {
    for touch in [false, true] {
        let cx = day_on(touch);
        let kept = &cx.style("day-pan").padding;
        assert!(kept.left.is_some(), "touch {touch}");
        assert!(kept.right.is_some(), "touch {touch}");
    }
}

fn pan(cx: &mut TestAppContext, touch_phase: TouchPhase, (x, y): (f32, f32)) {
    let event = ScrollEvent {
        position: point(196., 310.),
        delta: ScrollDelta::Pixels(point(x, y)),
        touch_phase,
        source: ScrollSource::Touch,
        ..Default::default()
    };
    cx.simulate_scroll_wheel("day-pan", event);
    cx.run_until_parked();
}

#[test]
fn a_finger_that_goes_sideways_anywhere_on_a_day_takes_the_hand_along() {
    let mut cx = day_on(true);
    pan(&mut cx, TouchPhase::Started, (-10., 0.));
    assert!(stands_at(&cx, 170. / 240.), "{:?}", cx.texts());
    pan(&mut cx, TouchPhase::Moved, (-50., 0.));
    assert!(stands_at(&cx, 0.5), "{:?}", cx.texts());
    pan(&mut cx, TouchPhase::Moved, (-200., 0.));
    pan(&mut cx, TouchPhase::Moved, (110., 0.));
    assert!(
        stands_at(&cx, 30. / 240.),
        "past the end and back, it is under the finger: {:?}",
        cx.texts()
    );
    pan(&mut cx, TouchPhase::Ended, (0., 0.));
    pan(&mut cx, TouchPhase::Moved, (60., 0.));
    assert!(
        stands_at(&cx, 30. / 240.),
        "the glide after it is no finger's: {:?}",
        cx.texts()
    );
    pan(&mut cx, TouchPhase::Started, (-8., 0.));
    pan(&mut cx, TouchPhase::Cancelled, (0., 0.));
    pan(&mut cx, TouchPhase::Moved, (-60., 0.));
    assert!(stands_at(&cx, 172. / 240.), "{:?}", cx.texts());
}

#[test]
fn a_finger_that_scrolls_the_page_over_a_day_leaves_the_hand() {
    let mut cx = day_on(true);
    pan(&mut cx, TouchPhase::Started, (0., -12.));
    pan(&mut cx, TouchPhase::Moved, (0., -80.));
    pan(&mut cx, TouchPhase::Moved, (-30., 0.));
    pan(&mut cx, TouchPhase::Ended, (0., 0.));
    assert!(cx.has_text(SAYS_IT_DRAGS), "{:?}", cx.texts());
    let mut cx = day_on(false);
    assert!(
        cx.interactivity("day-pan").on_scroll_wheel.is_none(),
        "a wheel over a day scrolls its page"
    );
    cx.simulate_drag("day-hand", 30., 0.);
    cx.simulate_drag("day-hand", -90., 0.);
    cx.run_until_parked();
    assert!(
        stands_at(&cx, 0.75),
        "past now and back, it is under the pointer: {:?}",
        cx.texts()
    );
    cx.simulate_release("day-hand");
    cx.simulate_drag("day-hand", -60., 0.);
    cx.run_until_parked();
    assert!(stands_at(&cx, 0.5), "{:?}", cx.texts());
    cx.simulate_drag("day-hand", 200., 0.);
    cx.simulate_click("agent-back");
    cx.run_until_parked();
    cx.simulate_click("agent-12");
    cx.run_until_parked();
    cx.simulate_drag("day-hand", -60., 0.);
    cx.run_until_parked();
    assert!(
        stands_at(&cx, 0.75),
        "a page opened anew holds no drag from before: {:?}",
        cx.texts()
    );
}

#[test]
fn the_hand_steps_from_one_whole_hour_to_the_next_and_never_past_now() {
    const HOUR: u64 = crate::tokens::HOUR;
    let mut cx = dressed(working(), by_work);
    cx.simulate_click("agent-12");
    cx.run_until_parked();
    let by = |time| format!("By {}", design::clock(time));
    let under_way = NOW / HOUR * HOUR;
    cx.simulate_focus("day-hand");
    for back in 0..3 {
        cx.simulate_key_down("day-hand", "left");
        cx.run_until_parked();
        let hour = by(under_way - back * HOUR);
        assert!(cx.has_text(&hour), "{hour}: {:?}", cx.texts());
    }
    for _ in 0..3 {
        cx.simulate_key_down("day-hand", "right");
        cx.run_until_parked();
    }
    in_order(&cx, &["Now", "Working now"]);
    cx.simulate_bounds("day-track-sensor", (0., 0.), (240., 26.));
    cx.simulate_drag("day-hand", -1., 0.);
    cx.run_until_parked();
    let day = NOW - (under_way - 23 * HOUR);
    let a_little_ago = by(NOW - day / 240);
    assert!(
        cx.has_text(&a_little_ago),
        "{a_little_ago}: {:?}",
        cx.texts()
    );
}
