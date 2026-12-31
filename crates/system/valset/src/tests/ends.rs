//! How a passed op's own end reaches whoever asked the validators for it: valset beside approvals,
//! subscriptions, awaits, a program that asks and one the vote sends to.
use ::program::{Awaiting, Cause, Ctx, ExecCtx, MockChain, Program, ProgramId, QueryCtx};
use awaits::{AwaitedCall, CallBrought, CallCame, Ending, Ends as _, WorkEnd};
use borsh::{BorshDeserialize, BorshSerialize};
use store::Item;

use super::asked::{ADAS, BOBS, asks_for, core, opens, sends};
use super::together::{APP, MOVED, beside_programs, sets};
use super::*;

const ASKER: &str = "asker";
const YARD: &str = "yard";
const SIGNER: u64 = 15;
const HEARD: Item<Vec<WorkEnd>> = Item::new("heard");

#[derive(Clone, Debug, BorshSerialize, BorshDeserialize)]
enum Asked {
    Ask(ProgramId, Vec<u8>),
    Came(CallBrought),
}

struct Asker;

impl Program for Asker {
    const NAME: &'static str = ASKER;
    type Op = Asked;
    type Query = ();
    type Reply = Vec<WorkEnd>;

    fn query(ctx: &QueryCtx, (): ()) -> Result<Vec<WorkEnd>, Error> {
        Ok(HEARD.get(ctx)?.unwrap_or_default())
    }
}

impl Awaiting for Asker {
    async fn execute(ctx: Ctx, asked: Asked) -> Result<(), Error> {
        let (program, op) = match asked {
            Asked::Ask(program, op) => (program, op),
            Asked::Came(brought) => {
                let CallCame::End(end) = brought.came else {
                    panic!("the run that asked is over: only the end is brought");
                };
                let mut heard = HEARD.get(&ctx)?.unwrap_or_default();
                heard.push(end);
                HEARD.put(&ctx, &heard);
                return Ok(());
            }
        };
        let mut call = ctx.call_raw(program.clone(), op);
        let sent = AwaitedCall {
            program,
            ticket: call.ticket()?,
        };
        ctx.hold(sent, CallBrought::to_op(Asked::Came))?;
        ctx.set_return_data(call.await?);
        Ok(())
    }
}

#[derive(Clone, Debug, BorshSerialize, BorshDeserialize)]
enum Work {
    AtOnce,
    Refused,
    Begun,
    Over(WorkEnd),
}

struct Yard;

impl Program for Yard {
    const NAME: &'static str = YARD;
    type Op = Work;
    type Query = ();
    type Reply = ();

    fn execute(ctx: &ExecCtx, work: Work) -> Result<(), Error> {
        match work {
            Work::AtOnce => Ok(()),
            Work::Refused => Err(Error::new(code::NOT_FOUND, "no such work")),
            Work::Begun => ctx.ending(Ending::later(&YARD, None)),
            Work::Over(end) => ctx.end(&YARD, end),
        }
    }

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

fn network() -> MockChain {
    let roles = MockHost::roles_and(
        MockHost::roles_with(YARD, YARD),
        abi::role::APPROVALS,
        approvals::PROGRAM,
    );
    let roles = MockHost::roles_and(roles, subscriptions_trait::NAME, subscriptions::PROGRAM);
    let mut chain = MockChain::founded(roles);
    chain.seat_awaiting::<Valset>(crate::PROGRAM);
    chain.seat::<approvals::Approvals>(approvals::PROGRAM);
    chain.seat::<subscriptions::Subscriptions>(subscriptions::PROGRAM);
    chain.seat::<awaits::Awaits>(awaits::PROGRAM);
    chain.seat::<scheduler::Scheduler>(scheduler::PROGRAM);
    chain.seat_awaiting::<Asker>(ASKER);
    chain.seat::<Yard>(YARD);
    for (program, account) in [
        (crate::PROGRAM, 900),
        (approvals::PROGRAM, 901),
        (subscriptions::PROGRAM, 903),
        (ASKER, 902),
    ] {
        chain.register(program, account);
    }
    chain.hold(key(SIGNER as u8), SIGNER);
    chain.hold(key(1), SIGNER);
    identity_role::mock::answer_identity(&chain);
    let genesis = Genesis {
        validators: [1, 2].map(member).to_vec(),
        member_cap: 8,
        queries: valset_contract::QueryPolicy::Signed,
    };
    chain.init(crate::PROGRAM, &genesis).unwrap();
    chain
}

fn motion(work: &Work) -> Motion {
    Motion::Role {
        role: YARD.into(),
        op: abi::encode(work),
    }
}

fn votes(chain: &MockChain, voter: u8, op: &Op) {
    let signed = Origin::Signed(key(voter));
    chain.submit(signed, crate::PROGRAM, op).unwrap();
}

pub(super) fn heard(chain: &MockChain) -> Vec<WorkEnd> {
    let height = chain.env(ASKER).height;
    chain.at(height + 4, 0);
    chain.query(ASKER, &()).unwrap()
}

fn asked(work: &Work) -> MockChain {
    let chain = network();
    let ask = approvals::Op::AskFrom {
        target: approvals::Target::Vote {
            role: YARD.into(),
            op: abi::encode(work),
        },
        why: "the yard is wanted".into(),
        signers: vec![SIGNER],
        from: "duck://example-0a1b2c3d/@ducktape-industries/task/7".into(),
    };
    let signed = || Origin::Signed(key(SIGNER as u8));
    let ask = Asked::Ask(approvals::PROGRAM.into(), abi::encode(&ask));
    chain.submit(signed(), ASKER, &ask).unwrap();
    votes(&chain, 1, &Op::Vote(motion(work)));
    let ran = approvals::Op::Ran { n: 1 };
    chain.submit(signed(), approvals::PROGRAM, &ran).unwrap();
    assert_eq!(heard(&chain), [], "the vote is still open");
    chain
}

fn became(chain: &MockChain, work: &Work) -> Option<Outcome> {
    let motion = motion(work);
    match chain.query(crate::PROGRAM, &Query::Decision { motion }) {
        Ok(Reply::Decision(decision)) => decision.map(|decision| decision.outcome),
        other => panic!("{other:?}"),
    }
}

#[test]
fn whoever_asked_for_a_vote_hears_what_its_op_came_to() {
    let refusal = "it was approved, and its op was refused: no such work";
    let refused = Outcome::Refused {
        code: code::NOT_FOUND.into(),
        why: "no such work".into(),
    };
    for (work, outcome, end) in [
        (
            Work::AtOnce,
            Outcome::Applied,
            WorkEnd::done("it was approved, and its op applied"),
        ),
        (Work::Refused, refused, WorkEnd::failed(refusal)),
    ] {
        let chain = asked(&work);
        votes(&chain, 2, &Op::Vote(motion(&work)));
        assert_eq!(became(&chain, &work), Some(outcome));
        let request = ducklink::path(approvals::PROGRAM, &["1"]);
        assert_eq!(heard(&chain), [end.at(request)]);
    }
}

#[test]
fn a_passed_op_whose_work_goes_on_ends_the_request_with_the_works_own_end() {
    let chain = asked(&Work::Begun);
    votes(&chain, 2, &Op::Vote(motion(&Work::Begun)));
    assert_eq!(became(&chain, &Work::Begun), Some(Outcome::Applied));
    assert_eq!(heard(&chain), [], "the yard is still at it");
    let built = WorkEnd::done("the yard is built").at("@yard/1".to_owned());
    let over = Work::Over(built.clone());
    chain.submit(Origin::Signed(key(9)), YARD, &over).unwrap();
    assert_eq!(heard(&chain), [built]);
}

#[test]
fn a_motion_nobody_votes_for_any_more_ends_the_request_its_signers_answered() {
    let chain = asked(&Work::AtOnce);
    votes(&chain, 1, &Op::Unvote(motion(&Work::AtOnce)));
    let came = heard(&chain);
    assert_eq!(came.len(), 1);
    assert_eq!(came[0].went, awaits::WorkWent::Failed);
}

/// Ada has one of the four validators and Bob two, so nothing passes without Bob.
fn has_valset_ask(motion: impl FnOnce(&MockChain) -> Motion) -> (MockChain, Motion) {
    let mut chain = beside_programs();
    let motion = motion(&chain);
    asks_by_a_call(&mut chain, &motion);
    (chain, motion)
}

pub(super) fn asks_by_a_call(chain: &mut MockChain, motion: &Motion) {
    chain.seat_awaiting::<Asker>(ASKER);
    chain.register(ASKER, 903);
    let ask = Asked::Ask(crate::PROGRAM.into(), abi::encode(&asks_for(motion)));
    chain
        .submit(Origin::Signed(key(ADAS)), ASKER, &ask)
        .unwrap();
    assert_eq!(heard(chain), [], "nobody has voted");
}

#[test]
fn whoever_has_valset_ask_for_a_vote_hears_that_it_passed() {
    let (chain, motion) = has_valset_ask(|_| opens());
    sends(&chain, BOBS, &Op::Vote(motion.clone())).unwrap();
    assert_eq!(heard(&chain), [], "the vote is still open");
    sends(&chain, ADAS, &Op::Vote(motion)).unwrap();
    let passed = WorkEnd::done("the motion passed and was enacted");
    assert_eq!(heard(&chain), [passed]);
}

#[test]
fn whoever_has_valset_ask_for_a_vote_hears_how_much_of_it_was_done() {
    let left_out = "The change of the program acme/moved was left out.";
    let nothing = format!("the motion passed, and nothing of it was carried out: {left_out}");
    let in_part = format!("the motion passed, and part of it was left out: {left_out}");
    let whole = "the motion passed, and all of it was carried out";
    for (names, end) in [
        (&[MOVED][..], WorkEnd::failed(nothing)),
        (&[APP, MOVED][..], WorkEnd::done(in_part)),
        (&[APP][..], WorkEnd::done(whole)),
    ] {
        for alone in [false, true] {
            let (chain, motion) = has_valset_ask(|chain| {
                let part = sets(chain, names);
                match alone {
                    true => part.motion(),
                    false => Motion::Together(vec![part]),
                }
            });
            for voter in [BOBS, ADAS] {
                sends(&chain, voter, &Op::Vote(motion.clone())).unwrap();
            }
            assert_eq!(heard(&chain), std::slice::from_ref(&end), "{names:?}");
        }
    }
}

#[test]
fn whoever_has_valset_ask_for_a_vote_hears_of_a_decline_it_cannot_pass_without() {
    let (chain, motion) = has_valset_ask(|_| opens());
    sends(&chain, ADAS, &Op::Decline(motion.clone())).unwrap();
    assert_eq!(heard(&chain), [], "it passes without Ada");
    sends(&chain, BOBS, &Op::Decline(motion)).unwrap();
    let [end] = heard(&chain).try_into().unwrap();
    assert_eq!(end.went, awaits::WorkWent::Failed);
    assert!(end.said.contains("declined"), "{}", end.said);
}

#[test]
fn whoever_has_valset_ask_for_a_vote_hears_that_another_took_its_place() {
    let (chain, _) = has_valset_ask(|chain| core(chain, 1));
    let newer = core(&chain, 2);
    sends(&chain, ADAS, &asks_for(&newer)).unwrap();
    let [end] = heard(&chain).try_into().unwrap();
    assert_eq!(end.went, awaits::WorkWent::Failed);
}

#[test]
fn nobody_else_sends_a_passed_op_on_tells_of_a_vote_or_ends_one() {
    let chain = network();
    for op in [
        Op::Carry {
            role: YARD.into(),
            op: abi::encode(&Work::AtOnce),
        },
        Op::Lapse,
        Op::Tell,
        Op::EpochOpened,
        Op::TellAsked {
            after: Some(vec![1]),
        },
        Op::TellAskers { vote: vec![1] },
        Op::TellEnded { after: None },
        Op::EndedTold { height: 1 },
    ] {
        let forged = chain.submit(Origin::Signed(key(1)), crate::PROGRAM, &op);
        assert_eq!(forged.unwrap_err().code, code::UNAUTHORIZED);
    }
    for op in [
        Op::Lapse,
        Op::Tell,
        Op::EpochOpened,
        Op::TellAsked { after: None },
    ] {
        let itself = Origin::Program(crate::PROGRAM.into());
        chain.submit(itself, crate::PROGRAM, &op).unwrap();
    }
}

#[test]
fn a_vote_that_passes_an_op_says_its_work_goes_on_before_the_op_is_sent() {
    let store = found(&[1], 8).unwrap();
    let called = Env {
        cause: Cause::Call { ticket: 7 },
        roles: MockHost::roles_with(YARD, YARD),
        ..env(Origin::Signed(key(1)))
    };
    let vote = Op::Vote(motion(&Work::AtOnce));
    <Valset as Program>::execute(&store.exec(called), vote).unwrap();
    let sent: Vec<String> = store
        .take_emissions()
        .into_iter()
        .map(|message| message.target)
        .collect();
    assert_eq!(sent, [awaits::PROGRAM, crate::PROGRAM]);
}
