//! The scheduler role's suite on this second program, and programs that book by the role's helpers.
use program::{Cause, MockChain, MockHost, Origin};
use scheduler_role::again_in_turn;

use super::*;

struct Fixture;

impl conformance::scheduler::Fixture for Fixture {
    type Program = Diary;

    fn host(&self) -> MockHost {
        MockHost::default()
    }
}

#[test]
fn fills_the_scheduler_role() {
    conformance::scheduler::run(&Fixture);
}

#[test]
fn answers_what_the_scheduler_role_is_asked() {
    conformance::answers::<scheduler_role::Contract, Diary>();
}

#[derive(Debug, BorshSerialize, BorshDeserialize)]
enum Step {
    Page(u64),
    Refused { when: When },
    Refuse,
    Heard(RunRefused),
}

struct Mover;

impl Program for Mover {
    const NAME: &'static str = "mover";
    type Op = Step;
    type Query = ();
    type Reply = (Vec<u64>, Option<String>);

    fn execute(ctx: &ExecCtx, step: Step) -> Result<(), Error> {
        match step {
            Step::Page(left) => {
                let mut ran: Vec<u64> = ctx.record("ran")?.unwrap_or_default();
                ran.push(ctx.env().height);
                ctx.put("ran", &ran);
                if left > 1 {
                    again_in_turn(ctx, &Step::Page(left - 1));
                }
                Ok(())
            }
            Step::Refused { when } => {
                let scheduler = ctx.env().role(abi::role::SCHEDULER)?.clone();
                let books = Op::Book {
                    when,
                    target: ctx.env().program.clone(),
                    payload: abi::encode(&Step::Refuse),
                    told: Some(RunRefused::told_as(Step::Heard)),
                };
                ctx.emit(scheduler, &books, program::Reply::None);
                Ok(())
            }
            Step::Refuse => match ctx.env().cause {
                Cause::Scheduled { .. } => Err(invalid("asked to refuse")),
                _ => Ok(()),
            },
            Step::Heard(refused) => {
                ctx.put("heard", &refused.refusal.sentence);
                Ok(())
            }
        }
    }

    fn query(ctx: &QueryCtx, (): ()) -> Result<Self::Reply, Error> {
        let ran = ctx.record("ran")?.unwrap_or_default();
        Ok((ran, ctx.record("heard")?))
    }
}

const START: u64 = 10;

fn chain() -> MockChain {
    let mut chain = MockChain::default();
    chain.seat::<Diary>(&MockHost::role(abi::role::SCHEDULER));
    for (program, account) in [("mover", 903), ("second", 904)] {
        chain.seat::<Mover>(program);
        chain.register(program, account);
    }
    chain.hold(b"ada".to_vec(), 1);
    chain.at(START, 0);
    chain
}

fn does(chain: &MockChain, program: &str, step: &Step) {
    let ada = Origin::Signed(b"ada".to_vec());
    chain.submit(ada, program, step).unwrap();
}

#[test]
fn programs_that_book_by_the_roles_helpers_go_on_beside_it() {
    let chain = chain();
    does(&chain, "mover", &Step::Page(3));
    does(&chain, "second", &Step::Page(2));
    for height in START + 1..START + 6 {
        chain.at(height, 0);
    }
    let ran = |program: &str| -> Vec<u64> {
        let (ran, _): (Vec<u64>, Option<String>) = chain.query(program, &()).unwrap();
        ran
    };
    assert_eq!(ran("mover"), [START, START + 1, START + 3]);
    assert_eq!(ran("second"), [START, START + 2]);
}

#[test]
fn a_program_hears_why_its_run_was_refused() {
    for when in [When::ThisBlock, When::Height(START + 1), When::Time(0)] {
        let chain = chain();
        does(&chain, "mover", &Step::Refused { when });
        for height in START + 1..START + 4 {
            chain.at(height, 0);
        }
        let (_, heard): (Vec<u64>, Option<String>) = chain.query("mover", &()).unwrap();
        assert_eq!(heard.as_deref(), Some("asked to refuse"), "{when:?}");
    }
}
