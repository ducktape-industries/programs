//! The one line of work nobody waits for: a run a block for the whole network, the programs in turn.
use program::ExecCtx;
use scheduler_contract::again_in_turn;

use super::rules::waiting;
use super::*;
use crate::Op;
use crate::state::{DUE, ENTRIES, NOTED};

#[derive(Clone, Debug, BorshSerialize, BorshDeserialize)]
enum Step {
    /// One page of so many: it asks for the next while any is left.
    Page(u64),
    RefusedInItsTurn,
}

struct Mover;

impl Program for Mover {
    const NAME: &'static str = "mover";
    type Op = Step;
    type Query = ();
    type Reply = Vec<u64>;

    fn execute(ctx: &ExecCtx, op: Step) -> Result<(), Error> {
        let env = ctx.env();
        match op {
            Step::Page(left) => {
                let mut ran: Vec<u64> = ctx.record("ran")?.unwrap_or_default();
                ran.push(env.height);
                ctx.put("ran", &ran);
                if left > 1 {
                    again_in_turn(ctx, &Step::Page(left - 1));
                }
                Ok(())
            }
            Step::RefusedInItsTurn => {
                again_in_turn(ctx, &Step::RefusedInItsTurn);
                match env.cause {
                    Cause::Scheduled { .. } => Err(invalid("asked to refuse")),
                    _ => Ok(()),
                }
            }
        }
    }

    fn query(ctx: &QueryCtx, (): ()) -> Result<Vec<u64>, Error> {
        Ok(ctx.record("ran")?.unwrap_or_default())
    }
}

const START: u64 = 10;

fn movers() -> MockChain {
    let mut chain = chain(true);
    for (program, account) in [("mover", 903), ("second", 904), ("third", 905)] {
        chain.seat::<Mover>(program);
        chain.register(program, account);
    }
    chain.at(START, 0);
    chain
}

fn does(chain: &MockChain, program: &str, step: Step) {
    let signed = Origin::Signed(KEY.to_vec());
    chain.submit(signed, program, &step).unwrap();
}

fn ran(chain: &MockChain, program: &str) -> Vec<u64> {
    chain.query(program, &()).unwrap()
}

fn ends(chain: &MockChain, heights: std::ops::RangeInclusive<u64>) {
    for height in heights {
        chain.at(height + 1, 0);
    }
}

fn line(chain: &MockChain) -> Vec<String> {
    let Reply::Line(programs) = chain.query(PROGRAM, &Query::Line).unwrap() else {
        panic!("Line answers the line");
    };
    programs
}

#[test]
fn each_block_takes_one_run_however_many_programs_stand_in_the_line_and_they_take_turns() {
    let chain = movers();
    does(&chain, "mover", Step::Page(4));
    does(&chain, "second", Step::Page(3));
    does(&chain, "third", Step::Page(2));
    assert_eq!(line(&chain), ["mover", "second", "third"]);
    ends(&chain, 10..=20);
    assert_eq!(ran(&chain, "mover"), [10, 11, 14, 16]);
    assert_eq!(ran(&chain, "second"), [10, 12, 15]);
    assert_eq!(ran(&chain, "third"), [10, 13]);
    assert!(line(&chain).is_empty());
}

#[test]
fn a_program_asked_for_again_while_it_waits_keeps_its_one_place_and_the_last_ask_counts() {
    let chain = movers();
    for left in [3, 3, 2] {
        does(&chain, "mover", Step::Page(left));
    }
    assert_eq!(line(&chain), ["mover", "mover"], "its turn and its place");
    ends(&chain, 10..=20);
    assert_eq!(ran(&chain, "mover"), [10, 10, 10, 11, 12]);
    assert!(line(&chain).is_empty());
}

#[test]
fn a_refused_run_leaves_the_line_and_keeps_nobody_waiting() {
    let chain = movers();
    does(&chain, "mover", Step::RefusedInItsTurn);
    does(&chain, "second", Step::Page(2));
    let (listed, _) = waiting(&chain, None, None);
    ends(&chain, 10..=12);
    let refused = entry(&chain, listed[0]).unwrap().receipt.expect("it ran");
    assert!(matches!(refused.outcome, abi::Outcome::Rejected(_)));
    assert_eq!(ran(&chain, "second"), [10, 12]);
    assert!(line(&chain).is_empty());
    does(&chain, "mover", Step::Page(2));
    ends(&chain, 13..=14);
    assert_eq!(ran(&chain, "mover"), [13, 14]);
}

#[test]
fn a_cancelled_run_passes_its_turn_on() {
    let chain = movers();
    let page = Op::ScheduleInTurn {
        payload: abi::encode(&Step::Page(1)),
    };
    for program in ["mover", "second"] {
        let itself = Origin::Program(program.into());
        chain.submit(itself, PROGRAM, &page).unwrap();
    }
    let (listed, _) = waiting(&chain, None, None);
    let cancel = Op::Cancel { entry: listed[0] };
    let mover = Origin::Program("mover".into());
    chain.submit(mover, PROGRAM, &cancel).unwrap();
    ends(&chain, 10..=12);
    assert!(ran(&chain, "mover").is_empty());
    assert_eq!(ran(&chain, "second"), [11]);
}

#[test]
fn a_program_renamed_in_the_line_keeps_its_place() {
    let chain = movers();
    does(&chain, "second", Step::Page(2));
    does(&chain, "mover", Step::Page(2));
    chain.rename("mover", "third").unwrap();
    assert_eq!(line(&chain), ["second", "third"]);
    ends(&chain, 10..=12);
    assert_eq!(ran(&chain, "third").last(), Some(&12));
}

#[test]
fn only_a_program_stands_in_the_line() {
    let chain = movers();
    let page = Op::ScheduleInTurn {
        payload: abi::encode(&Step::Page(1)),
    };
    let signed = Origin::Signed(KEY.to_vec());
    let refused = chain.submit(signed, PROGRAM, &page).unwrap_err();
    assert_eq!(refused.code, program::code::UNAUTHORIZED);
}

#[test]
fn a_turn_an_older_scheduler_ended_and_did_not_pass_on_holds_up_nobody() {
    let chain = movers();
    does(&chain, "mover", Step::Page(2));
    let (listed, _) = waiting(&chain, None, None);
    let older = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    ENTRIES.remove(&older, &listed[0]);
    DUE.remove(&older, &(START + 1, listed[0]));
    NOTED.remove(&older);
    drop(older);
    assert!(line(&chain).is_empty());
    does(&chain, "second", Step::Page(2));
    ends(&chain, 10..=11);
    assert_eq!(ran(&chain, "second"), [10, 11]);
}
