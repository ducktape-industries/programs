//! What approvals announces of a request: once as it is asked and once as nobody is waited on for it
//! any more, which is also what a wait on its link hears.
use ::program::{ExecCtx, ProgramId};
use store::Item;
use store::ends::{LinkEnds, WaitEnd};
use subscriptions_trait::{Announced, Hears, NAME, Place, Subscriptions};

use super::*;

const LISTENER: &str = "listener";
const HEARD: Item<Vec<Announced>> = Item::new("heard");

struct Listener;

impl Program for Listener {
    const NAME: &'static str = LISTENER;
    type Op = ();
    type Query = ();
    type Reply = Vec<Announced>;
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Listener: subscriptions_trait));

    fn execute(_: &ExecCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }

    fn query(ctx: &QueryCtx, (): ()) -> Result<Self::Reply, Error> {
        Ok(HEARD.get(ctx)?.unwrap_or_default())
    }
}

impl Subscriptions for Listener {
    fn announce(
        ctx: &ExecCtx,
        announced: Announced,
        readers: Option<Vec<AccountNumber>>,
    ) -> Result<(), Error> {
        ctx.sent_by(PROGRAM)?;
        assert_eq!(readers, None, "anyone may read a request");
        let mut heard = HEARD.get(ctx)?.unwrap_or_default();
        heard.push(announced);
        HEARD.put(ctx, &heard);
        Ok(())
    }

    fn subscribe(_: &ExecCtx, _: Place, _: Hears) -> Result<(), Error> {
        Ok(())
    }

    fn unsubscribe(_: &ExecCtx, _: Place) -> Result<(), Error> {
        Ok(())
    }

    fn is_heard(_: &QueryCtx, _: String, _: Option<ProgramId>) -> Result<bool, Error> {
        Ok(true)
    }

    subscriptions_trait::nobody_did_anything!();
}

fn listened_to() -> MockChain {
    let mut chain = chain_of(MockHost::roles_and(roles(), NAME, LISTENER));
    chain.register(&MockHost::role(abi::role::VALIDATORS), 904);
    chain.seat::<scheduler::Scheduler>(scheduler::PROGRAM);
    chain.seat::<Listener>(LISTENER);
    chain
}

fn said(chain: &MockChain) -> Vec<(String, AccountNumber)> {
    chain.at(chain.env(PROGRAM).height + 2, 0);
    let heard: Vec<Announced> = chain.query(LISTENER, &()).unwrap();
    let its_own = ducklink::path(PROGRAM, &["1"]).unwrap();
    let read = heard.into_iter().map(|said| {
        assert_eq!(said.addresses.first(), Some(&its_own));
        (said.kind, said.by.expect("whose act it was"))
    });
    read.collect()
}

pub(super) fn end(chain: &MockChain, path: &str) -> Option<WaitEnd> {
    let asked = Query::LinkEnds(LinkEnds {
        paths: vec![vec![path.to_owned()]],
        page: PageRequest::default(),
    });
    let Reply::LinkEnds(mut page) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("what ends a wait at {path}");
    };
    page.items.remove(0).1.map(|end| end.read().unwrap())
}

#[test]
fn a_request_is_announced_as_it_is_asked_and_as_it_is_answered_or_taken_back() {
    let over = [
        (ORTHORY, Op::Ran { n: 1 }, "ended"),
        (ORTHORY, Op::Decline { n: 1 }, "ended"),
        (ASKER, Op::Withdraw { n: 1 }, "withdrawn"),
    ];
    for (by, op, kind) in over {
        let chain = listened_to();
        ask(&chain, probe(), vec![ORTHORY, EDDY]);
        let asked = || ("asked".to_owned(), ASKER);
        assert_eq!(said(&chain), [asked()]);
        assert_eq!(end(&chain, "1"), Some(WaitEnd::Comes));
        answer(&chain, by, op).unwrap();
        assert_eq!(said(&chain), [asked(), (kind.to_owned(), by)]);
        assert!(matches!(end(&chain, "1"), Some(WaitEnd::Came { .. })));
    }
}

#[test]
fn a_vote_is_over_once_as_its_last_signer_answers_and_not_again_as_it_passes() {
    let chain = listened_to();
    let vote = Target::Vote {
        role: "egress".into(),
        op: vec![7],
    };
    ask(&chain, vote, vec![ORTHORY, EDDY]);
    answer(&chain, ORTHORY, Op::Ran { n: 1 }).unwrap();
    let asked = || ("asked".to_owned(), ASKER);
    assert_eq!(said(&chain), [asked()], "a signer is waited on");
    answer(&chain, EDDY, Op::Ran { n: 1 }).unwrap();
    let over = [asked(), ("ended".to_owned(), EDDY)];
    assert_eq!(said(&chain), over);
    let decided = Op::Decided {
        role: "egress".into(),
        op: vec![7],
        refused: None,
    };
    let validators = Origin::Program(MockHost::role(abi::role::VALIDATORS));
    chain.submit(validators, PROGRAM, &decided).unwrap();
    assert_eq!(said(&chain), over);
}

#[test]
fn nothing_ends_a_wait_where_no_request_is_announced() {
    let chain = listened_to();
    ask(&chain, probe(), vec![ORTHORY]);
    for path in ["01", "2", "one"] {
        assert_eq!(end(&chain, path), None, "{path}");
    }
}
