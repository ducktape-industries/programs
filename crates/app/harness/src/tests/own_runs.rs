//! Harness's own runs, refused whole as the kernel refuses one that ran out of fuel: whatever waited
//! on the run ends, and says why.
use super::final_errors::final_errors;
use ::program::{ExecCtx, MessageId, Outcome, Program, QueryCtx};

use super::*;

pub(super) const WHY: &str = "the run ran out of fuel";

pub(super) fn runs_are_refused(chain: &MockChain) {
    let next = chain.env(harness()).height;
    let mut refused = 0;
    for height in [next, next + 1] {
        let asked = scheduler_contract::Query::Due {
            height,
            after: None,
            limit: None,
        };
        let answered = chain.query(scheduler_contract::PROGRAM, &asked).unwrap();
        let scheduler_contract::Reply::Due { entries, .. } = answered else {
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
            chain.kernel(scheduler_contract::PROGRAM, told).unwrap();
            refused += 1;
        }
    }
    assert!(refused > 0, "a run was booked");
}

struct OlderScheduler;

impl Program for OlderScheduler {
    const NAME: &'static str = scheduler::PROGRAM;
    type Op = scheduler::Op;
    type Query = scheduler::Query;
    type Reply = scheduler::Reply;
    const TABLES: &'static [::program::schema::Table] = scheduler::Scheduler::TABLES;

    fn execute(ctx: &ExecCtx, op: scheduler::Op) -> Result<(), Error> {
        let here = matches!(
            op,
            scheduler::Op::ScheduleTold {
                when: scheduler_contract::When::ThisBlock,
                ..
            }
        );
        match here {
            true => Err(::program::invalid("a scheduler from before ThisBlock")),
            false => scheduler::Scheduler::execute(ctx, op),
        }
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

pub(super) fn runs_come_a_block_later(world: &mut World) {
    let booked = world.chain.host(scheduler::PROGRAM).borrow().state.clone();
    let older = world.chain.seat::<OlderScheduler>(scheduler::PROGRAM);
    older.borrow_mut().state = booked;
}

fn posting(world: &World) -> u64 {
    let chain = &world.chain;
    let thread = world.opened("m1", "say hello", Some(WINDOW));
    chain.at(3, 0);
    let post = json!({ "at": room_at("general"), "text": "hello" });
    let post = tool_use("toolu_a", "post", post);
    model_says(chain, json!([post]), "tool_use");
    chain.at(4, 0);
    thread
}

#[test]
fn a_call_runs_as_the_block_that_wrote_it_ends() {
    let world = world();
    let thread = posting(&world);
    let (text, failed) = result_of(&world.chain, thread, "toolu_a");
    assert!(!failed, "{text}");
}

#[test]
fn beside_a_scheduler_that_books_only_later_blocks_a_call_runs_a_block_later() {
    let mut world = world();
    runs_come_a_block_later(&mut world);
    let thread = posting(&world);
    let chain = &world.chain;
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
        refused: scheduler_contract::RunRefused {
            entry: 1,
            refusal: abi::Refusal::new(abi::reason::EXHAUSTED, WHY),
        },
    };
    let sent = world.chain.submit(signed(ADA), PROGRAM, &refused);
    assert_eq!(sent.unwrap_err().code, code::UNAUTHORIZED);
}
