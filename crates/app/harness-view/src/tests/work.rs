//! The three looks: the work page's shelves and one piece of work, an agent's asks and answers, the
//! log as it was, and what one look kept opened by another.
use super::*;

type Dress = fn(&mut Agents);

pub(super) const LEDGER: u64 = 41;
pub(super) const INVOICES: u64 = 42;
pub(super) const RECEIPTS: u64 = 43;
pub(super) const REMINDERS: u64 = 44;
pub(super) const ASKED_OF_PAYMENTS: &str = "Ada: “Why is payments slow?”";

fn task_of(conversation: u64) -> &'static str {
    match conversation {
        LEDGER => "Move the ledger to the new store",
        INVOICES => "Send invoices on the first of the month",
        RECEIPTS => "Keep receipts for seven years",
        REMINDERS => "Remind whoever pays late",
        300..400 => "One of many tasks",
        other => panic!("no task is worked on in conversation {other}"),
    }
}

pub(super) fn at_a_task(conversation: u64, agent: u64) -> ThreadRow {
    let place = format!("ducktape-industries/task task {conversation}");
    thread(conversation, agent, EDDY, &place)
}

pub(super) fn spent_in(agent: u64, conversation: u64) -> harness::UsageRecord {
    harness::UsageRecord {
        agent,
        conversation,
        event: conversation,
        ..interval_usage::sample()
    }
}

pub(super) fn goes_on(
    ticket: u64,
    conversation: u64,
    agent: u64,
    change: u64,
) -> harness::UnderWay {
    let change = change.to_string();
    let path = ["payments", "change", change.as_str()];
    harness::UnderWay {
        ticket,
        program: forge::PROGRAM.into(),
        waiter: harness::Waiter::Call {
            thread: conversation,
            call: format!("toolu_{ticket}"),
            at: 0,
        },
        agent,
        conversation: Some(conversation),
        tool: Some("forge_merge".into()),
        about: ducklink::mint("garage#0a1b2c3d", forge::PROGRAM, &path),
        since: 9000,
    }
}

pub(super) fn posts(seq: u64, text: &str) -> Frame {
    posted(seq, serde_json::json!({ "text": text }))
}

pub(super) fn posts_in(room: &str, seq: u64, text: &str) -> Frame {
    posted(seq, serde_json::json!({ "room": room, "text": text }))
}

fn posted(seq: u64, input: serde_json::Value) -> Frame {
    let input = input.to_string();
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
    matches!(query, harness::Query::Moments { .. })
}

pub(super) fn working() -> Net {
    let mut net = Net::default();
    let mut invoices = at_a_task(INVOICES, SCOUT);
    invoices.closed = true;
    invoices.frames = 2;
    net.threads.extend([
        at_a_task(LEDGER, ATLAS),
        invoices,
        at_a_task(RECEIPTS, ATLAS),
    ]);
    net.frames[0] = (7, post(1, "Why is payments slow?"));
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
    net.under_way = vec![goes_on(2, RECEIPTS, ATLAS, 12)];
    net.runs_task = true;
    net.owed = |program, number| match (program, number) {
        (task::PROGRAM, "41") => Some(EDDY),
        _ => None,
    };
    net.topics = vec![(7, "Finding why payments is slow".into())];
    net
}

/// What a thing with a number is called, as the task of that number.
pub(super) fn is_called(id: &str) -> Option<String> {
    let task = id.parse::<u64>().ok();
    Some(task.map_or_else(|| id.to_owned(), |task| task_of(task).into()))
}

fn dressed(net: Net, dress: Dress) -> TestAppContext {
    seated_wearing(net, EDDY, dress).0
}

pub(super) fn by_work(agents: &mut Agents) {
    agents.wear(Look::Work);
}

pub(super) fn by_asks(agents: &mut Agents) {
    agents.wear(Look::Activity);
}

pub(super) fn in_order(cx: &TestAppContext, texts: &[&str]) {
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
            "1 thing waits on you",
            "Move the ledger to the new store",
            "Atlas waits on you",
            "Answer",
            "1 being worked on now",
            "Scout",
            "Finding why payments is slow",
            "1 finished",
            "in the last 24 hours",
            "Send invoices on the first of the month",
            "Scout · Invoices go out on the first.",
            "1 waiting on something else",
        ],
    );
    assert!(!cx.has_text("Keep receipts for seven years"));
}

#[test]
fn everyones_work_opens_first_what_needs_the_reader_above_and_what_waits_folded() {
    let mut cx = dressed(working(), by_work);
    holds_each_shelf(&cx);
    assert!(
        cx.find("work-waiting-more").is_none(),
        "folded, it has no first rows"
    );
    cx.simulate_click("work-waiting");
    cx.run_until_parked();
    in_order(
        &cx,
        &[
            "Keep receipts for seven years",
            "Atlas · Waiting on payments #12 · Refund once",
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
fn a_model_call_more_in_a_known_hour_draws_nothing_on_everyones_work() {
    let (mut cx, net) = seated_wearing(working(), EDDY, by_work);
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    holds_each_shelf(&cx);
    let changes = cx.host().stand::<harness::Harness>();
    let renders = cx.renders();
    for _ in 0..3 {
        net.borrow_mut().usage.push(spent_in(SCOUT, 7));
        changes.moved();
        cx.run_until_parked();
    }
    assert_eq!(cx.renders(), renders, "{:?}", cx.memos_lowered_for());
}

#[test]
fn what_stopped_until_someone_moves_it_stands_first_and_says_why() {
    let mut net = working();
    net.failing = vec![failing::failing(RECEIPTS, 1)];
    let cx = dressed(net, by_work);
    in_order(
        &cx,
        &[
            "1 stopped",
            "Keep receipts for seven years",
            "Invalid_request_error: prompt is too long",
            "Try again",
            "1 thing waits on you",
            "Move the ledger to the new store",
        ],
    );
    assert!(
        !cx.has_text("The whole error"),
        "the words above are all of it"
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
    }
    assert!(!cx.has_text("Remind whoever pays late"));
    node.moved();
    cx.run_until_parked();
    for text in ["Remind whoever pays late", "Scout · Reminders go out too."] {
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
    assert!(cx.find("work-waiting").is_some(), "{:?}", cx.texts());
    {
        let mut net = shared.borrow_mut();
        net.refuses = Some(|query| match query {
            harness::Query::StandingOf { conversations, .. } => conversations.contains(&FAR),
            _ => false,
        });
        net.under_way.clear();
    }
    node.moved();
    cx.run_until_parked();
    assert!(cx.find("work-waiting").is_none(), "{:?}", cx.texts());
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
    cx.simulate_click("asks-told");
    cx.run_until_parked();
    invoices_asked_again(&mut shared.borrow_mut());
    shared.borrow_mut().refuses = Some(of_frames);
    node.moved();
    cx.run_until_parked();
    shared.borrow_mut().refuses = None;
    cx.simulate_click("conversation-back");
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
    assert!(cx.has_text("Send invoices on the first of the month"));
    let drawn = cx.texts();
    let wears = drawn.iter().any(|text| text.contains("Invoices go out"));
    assert!(!wears, "{drawn:?}");
}

#[test]
fn work_no_ask_is_read_of_is_drawn_by_where_it_is() {
    let mut net = working();
    net.frames.retain(|(id, frame)| *id != 7 || frame.seq > 1);
    net.threads.push(thread(REMINDERS, ATLAS, EDDY, ""));
    net.usage.push(spent_in(ATLAS, REMINDERS));
    net.failing = vec![failing::failing(REMINDERS, 1)];
    let cx = dressed(net, by_work);
    in_order(
        &cx,
        &[
            "1 stopped",
            "Conversation 44",
            "1 being worked on now",
            "Finding why payments is slow",
        ],
    );
}

#[test]
fn a_name_that_was_refused_is_read_again_and_its_work_stands_meanwhile() {
    let mut net = working();
    net.refuses = Some(|query| matches!(query, harness::Query::Topic { thread: INVOICES }));
    let (mut cx, shared) = seated_wearing(net, EDDY, by_work);
    let node = cx.host().stand::<harness::Harness>();
    in_order(&cx, &["1 finished", "Task 42"]);
    shared.borrow_mut().refuses = None;
    node.moved();
    cx.run_until_parked();
    holds_each_shelf(&cx);
}

#[test]
fn a_wait_on_an_agent_harness_does_not_run_is_not_a_wait_on_a_person() {
    let mut net = working();
    net.owed = |program, number| match (program, number) {
        (task::PROGRAM, "41") => Some(PAGER),
        _ => None,
    };
    let cx = dressed(net, by_work);
    assert!(!cx.has_text("1 thing waits on you"), "{:?}", cx.texts());
    assert!(
        cx.has_text("2 waiting on something else"),
        "{:?}",
        cx.texts()
    );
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
    net.under_way = vec![goes_on(1, LEDGER, ATLAS, 13)];
    net.owed = |_, _| None;
    let mut cx = dressed(net, by_work);
    cx.simulate_click("work-waiting");
    cx.run_until_parked();
    in_order(
        &cx,
        &["Move the ledger to the new store", "Atlas · Waiting on"],
    );
}

#[test]
fn a_row_names_the_agent_that_stopped_and_not_the_newest_at_that_work() {
    let mut net = working();
    scout_came_to_the_ledger_last(&mut net);
    net.failing = vec![failing::failing(LEDGER, 1)];
    let cx = dressed(net, by_work);
    let row = cx.interactivity("opens");
    let said = row.aria.description.as_deref().unwrap_or_default();
    let stopped = "Atlas: Invalid_request_error: prompt is too long";
    assert!(said.ends_with(stopped), "{said}");
}

#[test]
fn work_no_agent_waits_in_is_named_by_the_newest_at_it() {
    let mut net = working();
    scout_came_to_the_ledger_last(&mut net);
    net.under_way.clear();
    net.owed = |_, _| None;
    let cx = dressed(net, by_work);
    in_order(
        &cx,
        &["Move the ledger to the new store", "Scout · At rest"],
    );
}

#[test]
fn a_task_at_neither_work_nor_a_wait_says_it_stopped() {
    let mut net = working();
    net.owed = |_, _| None;
    net.stages = |program, number| {
        let ledger = program == task::PROGRAM && number == "41";
        ledger.then_some(::store::standings::Stage::UnderWay)
    };
    let mut cx = dressed(net, by_work);
    cx.simulate_click("work-waiting");
    cx.run_until_parked();
    in_order(
        &cx,
        &[
            "Move the ledger to the new store",
            "Atlas · Stopped, and nothing says what it waits on",
        ],
    );
}

#[test]
fn a_task_under_way_with_no_conversation_left_open_is_stopped() {
    use ::store::standings::{Stage, Standing};
    let owner = Standing {
        stage: Stage::UnderWay,
        since: NOW,
    };
    let none = (Default::default(), Default::default());
    let (stands, _) = crate::work::stood(&[], &none.0, &none.1, Some(&owner));
    assert_eq!(stands, crate::work::Stands::Stopped);
}

#[test]
fn work_held_by_several_accounts_waits_on_a_person_when_one_of_them_is() {
    use ::store::standings::{On, Stage, Standing};
    let accounts = Net::default().accounts;
    let accounts = accounts.iter().map(identity_role::Known::of);
    let names = view::accounts::Names::of(accounts);
    let shelved = |accounts: &[u64]| {
        let on = On::Accounts(accounts.to_vec());
        let owner = Standing {
            stage: Stage::Waiting { on },
            since: NOW,
        };
        let none = (Default::default(), Default::default());
        let (stands, _) = crate::work::stood(&[], &none.0, &none.1, Some(&owner));
        crate::work::shelf(&stands, &names, Some(ADA))
    };
    assert_eq!(shelved(&[SCOUT, ADA]), crate::work::Shelf::Yours);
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
        (by_work, "conversation-progress"),
        (by_asks, "conversation-progress"),
        (|agents| agents.wear(Look::Log), "conversation-record"),
    ];
    for (dress, opens) in looks {
        cx.restore_dressed::<Agents>(&kept, dress).unwrap();
        cx.host().stream::<HostSession>().send(Session {
            account: Some(EDDY),
            chain_id: "garage#0a1b2c3d".into(),
            ..Session::default()
        });
        cx.host().stream::<ChainHeads>().send(Head {
            height: 9010,
            time: NOW,
            ..Head::default()
        });
        cx.run_until_parked();
        assert!(cx.find(opens).is_some(), "{opens}: {:?}", cx.texts());
        let asked = "Send the invoices on time";
        assert!(cx.has_text(asked), "{opens}: {:?}", cx.texts());
    }
}

/// Every account of `net` in a face with a picture for each look, as its network lends one.
pub(super) fn in_lent_faces(mut net: Net) -> Net {
    use identity_role::Look::{Asking, Asleep, Glad, Stuck, Working, WorkingOn};
    let picture = |byte| BlobId::Sha256([byte; 32]);
    for account in &mut net.accounts {
        account.card.avatar = Some(picture(1));
        let looks = [Asleep, Working, WorkingOn, Asking, Glad, Stuck];
        let shown = (2..).zip(looks).map(|(byte, look)| identity_role::Shown {
            look,
            picture: picture(byte),
        });
        net.looks.extend(shown.map(|shown| (account.number, shown)));
    }
    net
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
    wears(cx, &format!("agent-{agent}-face"))
}

/// How many pictures the face `key` wears by turns, and whether they go on turning.
pub(super) fn wears(cx: &TestAppContext, key: &str) -> (usize, bool) {
    fn walk(node: &view::wire::Node, found: &mut (usize, bool)) {
        let is_picture =
            |child: &&view::wire::Node| matches!(child, view::wire::Node::Image { .. });
        let pictures = node.children().iter().filter(is_picture).count();
        let motion = node.interactivity().and_then(|own| own.motion.as_ref());
        let repeats = motion.is_some_and(|motion| motion.repeat.is_some());
        found.0 += pictures;
        found.1 |= repeats && pictures > 0;
        let boxes = node.children().iter().filter(|child| !is_picture(child));
        boxes.for_each(|child| walk(child, found));
    }
    let mut found = (0, false);
    walk(cx.node(key), &mut found);
    found
}

#[test]
fn an_agent_sleeps_while_it_has_no_work_and_swells_as_it_is_called() {
    const AT_WORK: (usize, bool) = (2, true);
    const GLAD_THEN_ASLEEP: (usize, bool) = (2, false);
    const ASKS: (usize, bool) = (1, false);
    for touch in [false, true] {
        let mut net = in_lent_faces(working());
        net.under_way = vec![goes_on(1, LEDGER, ATLAS, 13)];
        net.owed = |program, _| (program == forge::PROGRAM).then_some(EDDY);
        let (mut cx, shared) = seated_wearing(net, EDDY, by_asks);
        let node = cx.host().stand::<harness::Harness>();
        cx.simulate_touch(touch);
        cx.run_until_parked();
        assert_eq!(stirs(&cx, SCOUT), AT_WORK, "touch {touch}");
        assert_eq!(stirs(&cx, ATLAS), ASKS, "touch {touch}");
        assert!(cx.find("swells").is_none(), "it was at work already");

        payments_answered(&mut shared.borrow_mut());
        node.moved();
        cx.run_until_parked();
        assert_eq!(stirs(&cx, SCOUT), GLAD_THEN_ASLEEP, "touch {touch}");

        let payments = |row: &&mut harness::ThreadRow| row.id == 7;
        let mut net = shared.borrow_mut();
        let row = net.threads.iter_mut().find(payments);
        row.expect("the payments conversation").asking = Asking::Running;
        drop(net);
        node.moved();
        cx.run_until_parked();
        assert_eq!(stirs(&cx, SCOUT), AT_WORK, "touch {touch}");
        assert!(cx.find("swells").is_some(), "called, touch {touch}");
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
    let (cx, _) = seated(in_lent_faces(net), EDDY);
    let looks: Vec<usize> = (101..=112).map(|agent| stirs(&cx, agent).0).collect();
    let (dozes, sleeps) = looks.split_at(10);
    assert_eq!((dozes, sleeps), ([2; 10].as_slice(), [1; 2].as_slice()));
}

#[test]
fn a_conversation_that_moves_is_drawn_with_its_new_answer_and_asks_nothing_more() {
    let (mut cx, shared) = seated_wearing(working(), EDDY, by_work);
    let node = cx.host().stand::<harness::Harness>();
    let before = cx.host().requests::<Query<harness::Harness>>().len();
    invoices_asked_again(&mut shared.borrow_mut());
    node.moved();
    cx.run_until_parked();
    let asked = cx.host().requests::<Query<harness::Harness>>();
    assert_eq!(asked[before..], [], "what it follows is told to it");
    assert!(cx.has_text("Scout · Reminders go out too."));
}

#[test]
fn whose_move_an_agents_wait_is_draws_its_row_and_not_the_view() {
    const ASKS: (usize, bool) = (1, false);
    let mut net = in_lent_faces(working());
    net.under_way = vec![goes_on(1, LEDGER, ATLAS, 13)];
    net.owed = |program, _| (program == forge::PROGRAM).then_some(EDDY);
    let (mut cx, shared) = seated_wearing(net, EDDY, by_asks);
    let forge = cx.host().stand::<forge::Forge>();
    cx.memo_checks(false);
    cx.drawn_until_parked();
    assert_eq!(stirs(&cx, ATLAS), ASKS);
    let face = |cx: &TestAppContext| cx.node(&format!("agent-{ATLAS}-face")).clone();
    let asks = face(&cx);
    shared.borrow_mut().owed = |_, _| None;
    forge.moved();
    let drawn = cx.drawn_until_parked();
    assert_ne!(face(&cx), asks);
    assert!(!drawn.contains(TestAppContext::THE_VIEW), "{drawn:?}");
}

#[test]
fn a_task_that_moves_draws_its_work_and_not_the_view() {
    const WAITS: &str = "1 thing waits on you";
    let (mut cx, shared) = seated_wearing(working(), EDDY, by_work);
    let tasks = cx.host().stand::<task::Task>();
    cx.memo_checks(false);
    cx.drawn_until_parked();
    assert!(cx.has_text(WAITS), "{:?}", cx.texts());
    shared.borrow_mut().owed = |program, number| {
        let is_the_ledger = (program == task::PROGRAM) & (number == "41");
        is_the_ledger.then_some(SCOUT)
    };
    tasks.moved();
    let drawn = cx.drawn_until_parked();
    assert!(!cx.has_text(WAITS), "{:?}", cx.texts());
    assert!(!drawn.contains(TestAppContext::THE_VIEW), "{drawn:?}");
}
