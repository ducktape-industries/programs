//! What a request puts before whom, as whoever carries it for somebody is told (the trait `deeds`), and
//! one asked by the trait `approvals` in approvals' own words.
use deeds_trait::{Deed, Query as Asked, Reply as Told};

use super::*;

fn told(asked: Asked) -> Told {
    let asked = Sealed::of::<deeds_trait::Op>(&asked);
    chain().query(PROGRAM, &asked).unwrap()
}

fn does(op: &Op) -> Vec<Deed> {
    match told(Asked::Of {
        op: abi::encode(op),
    }) {
        Told::Of(deeds) => deeds,
        other => panic!("Of answers deeds: {other:?}"),
    }
}

fn asks(target: Target) -> Op {
    Op::AskFrom {
        target,
        why: "let tech write a file".into(),
        signers: vec![EDDY],
        from: TASK.into(),
    }
}

#[test]
fn a_request_puts_the_ops_its_signer_sends_before_them_and_a_vote_puts_none() {
    let one = asks(Target::Op {
        program: "probe".into(),
        payload: vec![7],
    });
    let ops = vec![("probe".into(), vec![7])];
    assert_eq!(does(&one), [Deed::AsksToSign { ops }]);
    let vote = asks(Target::Vote {
        role: "halo".into(),
        op: vec![7],
    });
    assert_eq!(does(&vote), []);
    assert_eq!(does(&Op::Withdraw { n: 1 }), []);
}

#[test]
fn a_request_asked_by_the_trait_is_written_out_as_ask_from() {
    let by_the_trait = approvals_trait::Op::AskToSign(approvals_trait::ToSign {
        target: approvals_trait::Target::Ops(vec![("probe".into(), vec![7])]),
        why: "let tech write a file".into(),
        signers: vec![EDDY],
        from: TASK.into(),
    });
    let op = Sealed::of::<approvals_trait::Op>(&by_the_trait).bytes();
    let Told::InItsOwn(Some(own)) = told(Asked::InItsOwn { op }) else {
        panic!("approvals has an op that asks somebody to sign");
    };
    let sent = crate::ProgramOp {
        program: "probe".into(),
        payload: vec![7],
    };
    assert_eq!(
        abi::decode::<Op>(&own).unwrap(),
        asks(Target::Ops(vec![sent]))
    );
}
