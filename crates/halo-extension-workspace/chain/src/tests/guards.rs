//! What the owner of a computer who has a guard opens there to an agent: by that guard alone, and closed by
//! any key of theirs.

use ::program::code;

use super::reach::{AGENT, account_of};
use super::route::{NODE_A, world};
use super::*;

const FACE: &[u8] = b"the owner's face";

#[test]
fn a_computer_opens_to_an_agent_by_its_owners_guard_alone_and_closes_by_any_key() {
    let world = world();
    let chain = &world.chain;
    let owner = account_of(chain, OWNER_KEY);
    let mut identity = chain.host(identity::PROGRAM).borrow_mut();
    identity.verifier = Some(Box::new(|_, _, _, _, _| true));
    drop(identity);
    let consent = identity::Consent {
        key: FACE.to_vec(),
        account: owner,
        expires_at: chain.env(identity::PROGRAM).time + 100,
        proof: vec![1],
    };
    let guard = identity::Op::AddGuard {
        scheme: Scheme::Ed25519,
        label: None,
        consent,
        beside: Vec::new(),
    };
    let signed = |key: &[u8]| Origin::Signed(key.to_vec());
    chain
        .submit(signed(OWNER_KEY), identity::PROGRAM, &guard)
        .unwrap();

    let letters = || {
        vec![Opened {
            path: "/letters".into(),
            writable: false,
        }]
    };
    let whole = |reach| Op::Reach {
        node: NODE_A.to_vec(),
        agent: AGENT,
        reach,
    };
    let change = |open: Vec<Opened>, close: &[&str], connect: &[u16]| Op::ChangeReach {
        node: NODE_A.to_vec(),
        agent: AGENT,
        open,
        close: close.iter().map(|path| (*path).into()).collect(),
        connect: connect.to_vec(),
        disconnect: Vec::new(),
    };
    let full = |opened, connect: &[u16]| {
        let connect = connect.to_vec();
        whole(Some(Reach::Full { opened, connect }))
    };
    let opened = letters();
    let counted = [
        whole(Some(Reach::Unconfined)),
        whole(Some(Reach::Confined { opened })),
        full(letters(), &[]),
        full(Vec::new(), &[443]),
        change(letters(), &[], &[]),
        change(Vec::new(), &[], &[443]),
    ];
    for op in &counted {
        let refused = chain.submit(signed(OWNER_KEY), PROGRAM, op).unwrap_err();
        assert_eq!(refused.code, code::UNAUTHORIZED, "{op:?}");
        assert!(
            refused.message.contains("checked that it's you"),
            "{refused}"
        );
    }

    for op in &counted[..3] {
        chain.submit(signed(FACE), PROGRAM, op).unwrap();
    }
    let opened = Vec::new();
    let closing = [
        change(Vec::new(), &["/letters"], &[]),
        full(Vec::new(), &[]),
        whole(Some(Reach::Confined { opened })),
        whole(None),
    ];
    for op in &closing {
        chain.submit(signed(OWNER_KEY), PROGRAM, op).unwrap();
    }
}
