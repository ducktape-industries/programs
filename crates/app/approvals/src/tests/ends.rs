//! An asker that asked by a call of its own hears its request's end by that call, and only so; what
//! comes before the end still reaches it as a notice.
use ::program::{Awaiting, Ctx, Program, QueryCtx};
use awaits::{AwaitedCall, CallBrought, CallCame, Ends as _, WorkEnd};
use borsh::{BorshDeserialize, BorshSerialize};
use store::Item;

use super::*;

const CALLER: &str = "caller";
const CALLING: AccountNumber = 905;
const HEARD: Item<Vec<WorkEnd>> = Item::new("heard");

#[derive(Clone, Debug, BorshSerialize, BorshDeserialize)]
enum Called {
    Approvals(Op),
    Came(CallBrought),
}

struct Caller;

impl Program for Caller {
    const NAME: &'static str = CALLER;
    type Op = Called;
    type Query = ();
    type Reply = Vec<WorkEnd>;

    fn query(ctx: &QueryCtx, (): ()) -> Result<Vec<WorkEnd>, Error> {
        Ok(HEARD.get(ctx)?.unwrap_or_default())
    }
}

impl Awaiting for Caller {
    async fn execute(ctx: Ctx, called: Called) -> Result<(), Error> {
        let op = match called {
            Called::Approvals(op) => op,
            Called::Came(brought) => {
                let CallCame::End(end) = brought.came else {
                    panic!("the run that asked is over: only the end is brought");
                };
                let mut heard = HEARD.get(&ctx)?.unwrap_or_default();
                heard.push(end);
                HEARD.put(&ctx, &heard);
                return Ok(());
            }
        };
        let mut call = ctx.call_raw(PROGRAM, abi::encode(&op));
        let sent = AwaitedCall {
            program: PROGRAM.into(),
            ticket: call.ticket()?,
        };
        ctx.hold(sent, CallBrought::to_op(Called::Came))?;
        ctx.set_return_data(call.await?);
        Ok(())
    }
}

fn asked(target: Target, signers: Vec<AccountNumber>) -> MockChain {
    let mut chain = chain();
    chain.register(&MockHost::role(abi::role::VALIDATORS), 904);
    chain.seat::<scheduler::Scheduler>(scheduler::PROGRAM);
    chain.seat_awaiting::<Caller>(CALLER);
    chain.register(CALLER, CALLING);
    let ask = Op::AskFrom {
        target,
        why: "let tech write a file".into(),
        signers,
        from: "duck://example-0a1b2c3d/@ducktape-industries/task/7".into(),
    };
    chain
        .submit(signed(STRANGER), CALLER, &Called::Approvals(ask))
        .unwrap();
    assert_eq!(heard(&chain), []);
    chain
}

fn told_anew(chain: &MockChain) -> Vec<Vec<u8>> {
    let asked = attribution::Query::Notices {
        recipient: CALLING,
        after: 0,
        page: PageRequest::default(),
    };
    let attribution::Reply::Notices(page) = chain.query(attribution::PROGRAM, &asked).unwrap()
    else {
        panic!("attribution answers the notices of an account");
    };
    let added = |notice: &attribution::Notice| notice.change.kind == attribution::Kind::Added;
    let told = page.items.into_iter().filter(added);
    told.map(|notice| notice.change.detail).collect()
}

fn heard(chain: &MockChain) -> Vec<WorkEnd> {
    let height = chain.env(CALLER).height;
    chain.at(height + 2, 0);
    chain.query(CALLER, &()).unwrap()
}

#[test]
fn an_asker_hears_the_end_once_by_its_own_call() {
    let request = ducklink::path(PROGRAM, &["1"]);
    for (answered, end) in [
        (Op::Ran { n: 1 }, WorkEnd::done(RAN_BY_15)),
        (Op::Decline { n: 1 }, WorkEnd::failed("declined by 15")),
    ] {
        let chain = asked(probe(), vec![ORTHORY]);
        answer(&chain, ORTHORY, answered).unwrap();
        assert_eq!(heard(&chain), [end.at(request.clone())]);
        assert!(told_anew(&chain).is_empty(), "no notice says it again");
    }
}

#[test]
fn a_vote_its_signers_cast_is_told_by_notice_and_its_end_by_the_call() {
    let vote = || Target::Vote {
        role: "egress".into(),
        op: vec![7],
    };
    let chain = asked(vote(), vec![ORTHORY]);
    answer(&chain, ORTHORY, Op::Ran { n: 1 }).unwrap();
    assert_eq!(heard(&chain), [], "the vote is still open");
    assert_eq!(told_anew(&chain), [b"ran by 15"]);
    let decided = Op::Decided {
        role: "egress".into(),
        op: vec![7],
        refused: Some("no such change".into()),
    };
    let validators = Origin::Program(MockHost::role(abi::role::VALIDATORS));
    chain.submit(validators, PROGRAM, &decided).unwrap();
    let why = "it was approved, and its op was refused: no such change";
    let request = ducklink::path(PROGRAM, &["1"]);
    assert_eq!(heard(&chain), [WorkEnd::failed(why).at(request)]);
    assert_eq!(told_anew(&chain), [b"ran by 15"]);
}

#[test]
fn the_original_call_and_the_one_that_replaced_it_hear_the_same_answer_once() {
    let mut chain = decisions::desk();
    chain.seat_awaiting::<Caller>(CALLER);
    chain.register(CALLER, CALLING);
    for instead in [None, Some(1)] {
        let op = decisions::question(|d| d.instead_of = instead);
        chain
            .submit(signed(STRANGER), CALLER, &Called::Approvals(op))
            .unwrap();
        assert!(heard(&chain).is_empty());
    }
    answer(
        &chain,
        ORTHORY,
        Op::AnswerDecision {
            n: 2,
            answer: crate::DecisionAnswer::single(true),
        },
    )
    .unwrap();
    assert_eq!(heard(&chain).len(), 1);
    let ends = heard(&chain);
    assert_eq!(ends.len(), 2);
    assert_eq!(ends[0], ends[1]);
    assert_eq!(heard(&chain), ends);
}
