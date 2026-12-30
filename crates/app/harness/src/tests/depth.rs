//! A turn woken by a chain of messages as deep as one goes: harness asks the model in a run of its
//! own, at a depth of its own and on the account its cache is on. Where the chain is too deep for the
//! scheduler to book that run, the next op harness runs books it.
use super::accounts::{
    agent_on, configured_as, mention_of, model_read, on, route_now, says_as, turn_open, turns_open,
};
use super::*;

const RESUMER: &str = "resumer";

struct Resumer;

impl ::program::Program for Resumer {
    const NAME: &'static str = RESUMER;
    type Op = (u32, u64);
    type Query = ();
    type Reply = ();

    fn execute(ctx: &::program::ExecCtx, (left, thread): (u32, u64)) -> Result<(), Error> {
        match left.checked_sub(1) {
            Some(left) => ctx.emit(RESUMER, &(left, thread), ::program::Reply::None),
            None => ctx.emit(PROGRAM, &Op::Resume { thread }, ::program::Reply::None),
        };
        Ok(())
    }

    fn query(_: &::program::QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

fn seated<P: ::program::Program>(world: &mut World, name: &str) {
    world.chain.seat::<P>(name);
    let register = abi::kernel::identity::Ask::RegisterProgram {
        program: name.into(),
    };
    world
        .chain
        .kernel(identity::PROGRAM, abi::kernel::Ask::Identity(register))
        .unwrap();
}

#[test]
fn a_turn_woken_too_deep_to_ask_asks_in_a_run_of_its_own_preferring_the_account_that_answered() {
    let mut world = world();
    seated::<Resumer>(&mut world, RESUMER);
    super::accounts::offered(&mut world, &["a", "b"]);
    let chain = &world.chain;
    let thread = world.mention("m1", "hello");
    chain.at(2, 0);
    model_read(chain);
    chain.at(3, 0);
    says_as(chain, thread, "a");
    assert_eq!(route_now(chain, thread), on("a"));
    world.post_owing(ADA, "general", "m2", &format!("<@{}> merged", world.agent));
    chain.at(4, 0);
    let (request, _) = turn_open(chain, thread);
    let invalid =
        json!({ "type": "error", "error": { "type": "invalid_request_error", "message": "bad" } });
    answer(chain, &request, Answer::Output(response(400, invalid)));
    resumed_at_the_cap(&world, thread);
    let ranger = agent_on(&world, "Ranger", MODEL, PROVIDER);
    mention_of(&world, ranger, "m3", "anyone there?");
    chain.at(6, 0);
    let (_, pinned) = turn_open(chain, thread);
    assert_eq!(
        pinned.as_deref(),
        Some("a"),
        "it prefers the account that answered"
    );
    assert_eq!(route_now(chain, thread), on("a"));
}

fn gave_up(world: &mut World) -> u64 {
    seated::<Resumer>(world, RESUMER);
    let chain = &world.chain;
    configured_as(chain, CONFIG, MODEL, PROVIDER);
    let thread = world.mention("m1", "hello");
    chain.at(2, 0);
    model_read(chain);
    chain.at(3, 0);
    let (request, _) = turn_open(chain, thread);
    let invalid =
        json!({ "type": "error", "error": { "type": "invalid_request_error", "message": "bad" } });
    answer(chain, &request, Answer::Output(response(400, invalid)));
    assert!(
        turns_open(chain, thread).is_empty(),
        "a refusal ends the turn"
    );
    thread
}

fn resumed_at_the_cap(world: &World, thread: u64) {
    let chain = &world.chain;
    let before = notices(chain, thread).len();
    let left = ::program::MAX_DEPTH - 1;
    chain.submit(signed(ADA), RESUMER, &(left, thread)).unwrap();
    let told = notices(chain, thread).split_off(before);
    let refused = told.iter().any(|text| text.contains("refused"));
    assert!(!refused, "{told:?}");
    let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
    assert!(
        crate::unbooked::WAKES.has(&ctx, &thread),
        "it is kept for the next op"
    );
    assert!(
        crate::state::REPORTS.all(&ctx).unwrap().is_empty(),
        "a person who manages is sent nothing"
    );
    assert!(turns_open(chain, thread).is_empty(), "nothing asked yet");
}

fn booked(chain: &MockChain, height: u64, op: &Op) -> usize {
    let asked = scheduler::Query::Due {
        height,
        after: None,
        limit: None,
    };
    let scheduler::Reply::Due { entries, .. } = chain.query(scheduler::PROGRAM, &asked).unwrap()
    else {
        panic!("the scheduler answers what is due")
    };
    entries
        .iter()
        .filter(|entry| entry.height == height && entry.receipt.is_none())
        .filter(|entry| abi::decode::<Op>(&entry.payload).is_ok_and(|due| due == *op))
        .count()
}

#[test]
fn a_wake_the_scheduler_refused_for_its_depth_is_booked_by_the_next_op_harness_runs() {
    let mut world = world();
    let thread = gave_up(&mut world);
    world.chain.at(4, 0);
    resumed_at_the_cap(&world, thread);
    let chain = &world.chain;
    chain.at(1_000, 0);
    assert!(
        turns_open(chain, thread).is_empty(),
        "blocks alone ask nothing"
    );
    let ranger = agent_on(&world, "Ranger", MODEL, PROVIDER);
    mention_of(&world, ranger, "m2", "anyone there?");
    let kept = booked(chain, 1_001, &Op::Resume { thread });
    assert_eq!(kept, 1, "another agent's message booked the kept wake");
    chain.at(1_002, 0);
    assert_eq!(turns_open(chain, thread).len(), 1, "its booking asked");
    let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
    assert!(crate::state::REPORTS.all(&ctx).unwrap().is_empty());
}
