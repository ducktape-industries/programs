//! Harness's own runs, refused whole as the kernel refuses one that ran out of fuel: whatever waited
//! on the run ends, and says why.
use std::cell::RefCell;
use std::marker::PhantomData;

use super::final_errors::final_errors;
use ::program::{ExecCtx, MessageId, Outcome, Program, QueryCtx};
use scheduler_role::When;

use super::*;

pub(super) const WHY: &str = "the run ran out of fuel";

pub(super) fn runs_are_refused(chain: &MockChain) {
    let next = chain.env(harness()).height;
    let mut refused = 0;
    for height in [next, next + 1] {
        let asked = scheduler::Query::Due {
            height,
            after: None,
            limit: None,
        };
        let answered = chain.query(scheduler::PROGRAM, &asked).unwrap();
        let scheduler::Reply::Due { entries, .. } = answered else {
            panic!("the scheduler answers what is due")
        };
        for entry in entries {
            let receipt = abi::Receipt {
                program: entry.target,
                outcome: abi::Outcome::Rejected(abi::Refusal::new(abi::reason::EXHAUSTED, WHY)),
                events: Vec::new(),
                nested: Vec::new(),
            };
            let ran = abi::kernel::scheduler::Ask::Ran {
                entry: entry.id,
                receipt,
            };
            let told = abi::kernel::Ask::Scheduler(ran);
            chain.kernel(scheduler::PROGRAM, told).unwrap();
            refused += 1;
        }
    }
    assert!(refused > 0, "a run was booked");
    let time = chain.env(harness()).time;
    chain.at(next + 1, time);
}

/// The scheduler, behind something of a test's own that meets each op first.
struct Behind<M>(PhantomData<M>);

trait Meets {
    fn meets(ctx: &ExecCtx, op: scheduler::Op) -> scheduler::Op;
}

/// The scheduler of a network whose block has no room left: what is booked for its end runs as the next
/// one's.
struct NoRoomLeft;

impl Meets for NoRoomLeft {
    fn meets(ctx: &ExecCtx, op: scheduler::Op) -> scheduler::Op {
        match op {
            scheduler::Op::Book {
                when: When::ThisBlock,
                target,
                payload,
                told,
            } => scheduler::Op::Book {
                when: When::Height(ctx.env().height + 1),
                target,
                payload,
                told,
            },
            op => op,
        }
    }
}

thread_local! {
    static BOOKED: RefCell<Vec<(When, Option<AccountNumber>)>> = const { RefCell::new(Vec::new()) };
}

/// Notes when each run harness books is due, and the account it is booked as.
struct NotesWhoBooks;

impl Meets for NotesWhoBooks {
    fn meets(ctx: &ExecCtx, op: scheduler::Op) -> scheduler::Op {
        let env = ctx.env();
        let by_harness = env.origin == Origin::Program(harness());
        if let scheduler::Op::Book { when, .. } = &op
            && by_harness
        {
            let account = env.sender.as_ref().and_then(Principal::account);
            BOOKED.with_borrow_mut(|booked| booked.push((*when, account)));
        }
        op
    }
}

impl<M: Meets> Program for Behind<M> {
    const NAME: &'static str = scheduler::PROGRAM;
    type Op = scheduler::Op;
    type Query = scheduler::Query;
    type Reply = scheduler::Reply;
    const TABLES: &'static [::program::schema::Table] = scheduler::Scheduler::TABLES;

    fn execute(ctx: &ExecCtx, op: scheduler::Op) -> Result<(), Error> {
        scheduler::Scheduler::execute(ctx, M::meets(ctx, op))
    }

    fn reply(ctx: &ExecCtx, id: &MessageId, told: &Outcome) -> Result<(), Error> {
        scheduler::Scheduler::reply(ctx, id, told)
    }

    fn kernel(ctx: &ExecCtx, ask: abi::kernel::Ask) -> Result<(), Error> {
        scheduler::Scheduler::kernel(ctx, ask)
    }

    fn kernel_read(ctx: &QueryCtx, read: abi::kernel::Read) -> Result<Vec<u8>, Error> {
        scheduler::Scheduler::kernel_read(ctx, read)
    }

    fn query(ctx: &QueryCtx, query: scheduler::Query) -> Result<scheduler::Reply, Error> {
        scheduler::Scheduler::query(ctx, query)
    }
}

fn meets_first<M: Meets>(world: &mut World) {
    let booked = world.chain.host(scheduler::PROGRAM).borrow().state.clone();
    let behind = world.chain.seat::<Behind<M>>(scheduler::PROGRAM);
    behind.borrow_mut().state = booked;
}

pub(super) fn runs_come_a_block_later(world: &mut World) {
    meets_first::<NoRoomLeft>(world);
}

#[test]
fn a_run_an_agent_books_is_booked_as_the_agent_and_harness_books_its_own_as_itself() {
    let mut world = super::schedule::schemed();
    meets_first::<NotesWhoBooks>(&mut world);
    world.opened("m1", "wake yourself at block 10", Some(WINDOW));
    let wake = super::schedule::book(10, "general", "wake");
    super::schedule::turn(&world, 3, &[("b1", "schedule_run", wake)]);
    let agent = Some(world.agent);
    let (of_the_agent, of_harness): (Vec<_>, Vec<_>) = BOOKED
        .take()
        .into_iter()
        .partition(|(_, account)| *account == agent);
    assert_eq!(of_the_agent, [(When::Height(10), agent)]);
    assert!(!of_harness.is_empty(), "harness goes on in runs of its own");
}

fn posts(chain: &MockChain) {
    chain.at(3, 0);
    let post = json!({ "at": room_at("general"), "text": "hello" });
    let post = tool_use("toolu_a", "post", post);
    model_says(chain, json!([post]), "tool_use");
    chain.at(4, 0);
}

#[test]
fn a_call_runs_as_the_block_that_wrote_it_ends() {
    let world = world();
    let thread = world.opened("m1", "say hello", Some(WINDOW));
    posts(&world.chain);
    let (text, failed) = result_of(&world.chain, thread, "toolu_a");
    assert!(!failed, "{text}");
}

#[test]
fn in_a_block_with_no_room_left_a_call_runs_a_block_later() {
    let mut world = world();
    let thread = world.opened("m1", "say hello", Some(WINDOW));
    runs_come_a_block_later(&mut world);
    let chain = &world.chain;
    posts(chain);
    assert_eq!(placed_state(chain, "toolu_a"), Some(CallState::Relaying));
    chain.at(5, 0);
    let (text, failed) = result_of(chain, thread, "toolu_a");
    assert!(!failed, "{text}");
}

#[test]
fn a_call_whose_own_run_is_refused_fails_with_why_and_the_turn_goes_on() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "say hello", Some(WINDOW));
    chain.at(3, 0);
    let post = json!({ "at": room_at("general"), "text": "hello" });
    model_says(
        chain,
        json!([tool_use("toolu_a", "post", post)]),
        "tool_use",
    );
    assert_eq!(placed_state(chain, "toolu_a"), Some(CallState::Relaying));
    runs_are_refused(chain);
    let (text, failed) = result_of(chain, thread, "toolu_a");
    assert!(failed && text.contains(WHY), "{text}");
    assert_eq!(called(chain).len(), 1, "the model hears it");
}

#[test]
fn a_wake_that_is_refused_gives_the_turn_up_with_why_and_retry_asks_again() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 0);
    let (call, _) = open_request(chain);
    lost_after_an_event(chain, &call, "the node restarted");
    assert!(called(chain).is_empty(), "it asks again a block later");
    runs_are_refused(chain);
    let errors = final_errors(&world);
    let [error] = &errors[..] else {
        panic!("{errors:?}")
    };
    assert!(error.text.contains(WHY), "{}", error.text);
    let host = chain.host(&harness());
    let exec = host.exec(::program::MockHost::env(harness()));
    assert!(
        !crate::state::REPORTING.has(&exec, &world.ada),
        "a refused report is not booked for ever"
    );
    chain
        .submit(signed(ADA), PROGRAM, &Op::Retry { thread })
        .unwrap();
    assert_eq!(called(chain).len(), 1);
}

#[test]
fn only_the_scheduler_says_a_run_was_refused() {
    let world = world();
    let thread = world.opened("m1", "hello", Some(WINDOW));
    let refused = Op::Unran {
        run: OwnRun::Wake { thread },
        refused: scheduler_role::RunRefused {
            entry: 1,
            refusal: abi::Refusal::new(abi::reason::EXHAUSTED, WHY),
        },
    };
    let sent = world.chain.submit(signed(ADA), PROGRAM, &refused);
    assert_eq!(sent.unwrap_err().code, code::UNAUTHORIZED);
}

fn runs_out(chain: &MockChain) {
    chain.runs_out(PROGRAM, Error::new(abi::reason::EXHAUSTED, WHY));
}

fn runs_under_way(chain: &MockChain) -> usize {
    let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
    crate::own_runs::BEGUN.all(&ctx).unwrap().len()
}

fn gave_up_with_why(world: &World, thread: u64) {
    let errors = final_errors(world);
    let [error] = &errors[..] else {
        panic!("{errors:?}")
    };
    assert!(error.text.contains(WHY), "{}", error.text);
    assert_eq!(thread_row(&world.chain, thread).asking, Asking::Idle);
    assert_eq!(runs_under_way(&world.chain), 0);
}

#[test]
fn an_answer_harness_cannot_take_in_is_told_and_the_next_message_is_answered() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 0);
    runs_out(chain);
    model_says(
        chain,
        json!([{ "type": "text", "text": "Hi." }]),
        "end_turn",
    );
    gave_up_with_why(&world, thread);
    assert!(called(chain).is_empty(), "the same is not asked again");
    world.mention("m2", "still there?");
    chain.at(4, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "Yes." }]),
        "end_turn",
    );
    assert!(final_errors(&world).is_empty());
    assert_eq!(runs_under_way(chain), 0);
}

#[test]
fn what_was_said_while_the_model_wrote_is_asked_once_its_answer_was_too_much_to_take_in() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "hello", Some(WINDOW));
    world.mention("m2", "and the build?");
    assert_eq!(thread_row(chain, thread).held, 1);
    chain.at(3, 0);
    runs_out(chain);
    model_says(
        chain,
        json!([{ "type": "text", "text": "Hi." }]),
        "end_turn",
    );
    let (request, _) = open_request(chain);
    let asked = super::adapted::provider_body(chain, &request).to_string();
    assert!(asked.contains("and the build?"), "{asked}");
}

#[test]
fn a_reply_with_calls_harness_cannot_take_in_runs_none_of_them_and_says_so() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "say hello", Some(WINDOW));
    chain.at(3, 0);
    runs_out(chain);
    let post = json!({ "at": room_at("general"), "text": "hello" });
    let post = tool_use("toolu_a", "post", post);
    model_says(chain, json!([post]), "tool_use");
    gave_up_with_why(&world, thread);
    chain.at(5, 0);
    let row = thread_row(chain, thread);
    assert_eq!(row.open_calls, 0, "no call is waited for");
}

#[test]
fn a_summary_harness_cannot_take_in_is_told_and_the_next_message_is_answered() {
    let world = world();
    let chain = &world.chain;
    let thread = super::refusals::refused_twice(&world);
    assert!(matches!(
        thread_row(chain, thread).asking,
        Asking::Compacting { .. }
    ));
    chain.at(6, 0);
    runs_out(chain);
    summarized(chain, "Ada set out the plan.");
    gave_up_with_why(&world, thread);
    world.mention("m3", "still there?");
    assert_eq!(called(chain).len(), 1);
}

#[test]
fn a_read_whose_answer_harness_cannot_take_in_fails_with_why_and_the_turn_goes_on() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "who is here?", Some(WINDOW));
    chain.at(3, 0);
    let read = tool_use("toolu_r", "thread_search", json!({ "pattern": "here" }));
    model_says(chain, json!([read]), "tool_use");
    chain.at(4, 0);
    runs_out(chain);
    let_call_run(chain, "toolu_r");
    let (text, failed) = result_of(chain, thread, "toolu_r");
    assert!(failed && text.contains(WHY), "{text}");
    assert_eq!(called(chain).len(), 1, "the model hears it");
    assert!(final_errors(&world).is_empty(), "the turn goes on");
    assert_eq!(runs_under_way(chain), 1, "the one that asks");
}

const PAGES: u64 = 4;

/// Heard while the model writes, so that every one of them is held.
fn holds_pages(world: &World, thread: u64) -> Vec<String> {
    let many = PAGES * store::LISTED + 5;
    let said: Vec<String> = (0..many)
        .map(|n| format!("this is number {n:03}"))
        .collect();
    for (n, text) in said.iter().enumerate() {
        world.mention(&format!("held-{n}"), text);
    }
    assert_eq!(thread_row(&world.chain, thread).held, many);
    said
}

fn asked_in_order(chain: &MockChain, said: &[String]) {
    let (request, _) = open_request(chain);
    let asked = super::adapted::provider_body(chain, &request).to_string();
    let mut from = 0;
    for text in said {
        let at = asked[from..].find(text);
        from += at.unwrap_or_else(|| panic!("{text} is asked in its turn: {asked}"));
    }
}

#[test]
fn what_was_held_is_heard_a_page_a_run_and_asked_with_what_came_meanwhile_at_once() {
    let mut world = world();
    let thread = world.opened("m1", "hello", Some(WINDOW));
    runs_come_a_block_later(&mut world);
    let chain = &world.chain;
    chain.at(3, 0);
    let mut said = holds_pages(&world, thread);
    let words = json!([{ "type": "text", "text": "Hi." }]);
    model_says(chain, words, "end_turn");
    let left = thread_row(chain, thread).held;
    assert!(
        left > store::LISTED,
        "one run takes in a page or two of them, not all"
    );
    said.push("this is the last word".into());
    world.mention("last", said.last().unwrap());
    for height in 4..4 + PAGES {
        if thread_row(chain, thread).held > 0 {
            assert!(
                called(chain).is_empty(),
                "the model is asked once all is heard"
            );
            assert!(!is_at_rest(chain, thread));
        }
        chain.at(height, 0);
    }
    assert_eq!(thread_row(chain, thread).held, 0);
    asked_in_order(chain, &said);
}

#[test]
fn pages_of_held_messages_are_asked_though_the_answer_before_them_was_too_much_to_take_in() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 0);
    let said = holds_pages(&world, thread);
    runs_out(chain);
    let words = json!([{ "type": "text", "text": "Hi." }]);
    model_says(chain, words, "end_turn");
    for height in 4..4 + PAGES {
        chain.at(height, 0);
    }
    asked_in_order(chain, &said);
}

#[test]
fn a_conversation_closed_with_pages_of_held_messages_keeps_each_and_then_lets_go() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 0);
    let said = holds_pages(&world, thread);
    let close = Op::Close { thread };
    chain.submit(signed(ADA), PROGRAM, &close).unwrap();
    for height in 4..8 + PAGES {
        chain.at(height, 0);
    }
    assert_eq!(thread_row(chain, thread).held, 0);
    let kept: Vec<String> = frames(chain, thread).iter().map(Body::text).collect();
    let kept = kept.concat();
    let lost = said.iter().find(|text| !kept.contains(text.as_str()));
    assert_eq!(lost, None);
    let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
    assert!(!crate::leaving::LEAVING.has(&ctx, &thread));
}
