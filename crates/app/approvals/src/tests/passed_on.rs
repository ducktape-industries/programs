//! A signer whose signature the op does not take passes the request on to whoever it needs: the same
//! request waits for them in the signer's place, and nobody is asked it twice.
use abi::open::Later;

use super::*;
use crate::{Moved, PassedOn};

fn passed(chain: &MockChain, n: u64) {
    let to = vec![EDDY];
    answer(chain, ORTHORY, Op::PassOn { n, to }).unwrap();
}

fn waits_for(chain: &MockChain, signer: AccountNumber) -> bool {
    !waiting_for(chain, signer).is_empty()
}

fn refused(chain: &MockChain, by: AccountNumber, n: u64, to: &[AccountNumber]) -> Error {
    let to = to.to_vec();
    answer(chain, by, Op::PassOn { n, to }).unwrap_err()
}

#[test]
fn a_request_passed_on_waits_for_whom_it_names_and_for_the_passer_no_more() {
    let chain = chain();
    let n = ask(&chain, probe(), vec![ORTHORY]);
    let (target, why) = (approval(&chain, n).target, approval(&chain, n).why);
    chain.at(7, 7_000);
    passed(&chain, n);
    let request = approval(&chain, n);
    assert_eq!((request.target, request.why), (target, why));
    assert_eq!(request.state, State::Open);
    assert_eq!(request.signers, [EDDY]);
    assert!(answered(&chain, n).is_empty());
    let handed = PassedOn {
        by: ORTHORY,
        height: 7,
        to: vec![EDDY],
    };
    let suggested = suggestions::suggested(&chain, n);
    assert_eq!(suggested.passed_on, Later(vec![handed]));
    let moved = Moved {
        height: 7,
        time: 7_000,
    };
    assert_eq!(suggested.moved, Some(moved));
    let waits = [ORTHORY, EDDY].map(|signer| waits_for(&chain, signer));
    assert_eq!(waits, [false, true]);
    assert!(actions(&chain, n, ORTHORY).is_empty());
    assert_eq!(actions(&chain, n, EDDY).len(), 2);
    assert_eq!(reasons_to(&chain, n, EDDY), [Reason::Mention]);
    assert!(reasons_to(&chain, n, ORTHORY).is_empty());
    assert!(told(&chain, ASKER).is_empty(), "it is not over");
}

#[test]
fn whoever_it_was_passed_on_to_ends_it_and_the_asker_hears_what_they_did() {
    let chain = chain();
    let n = ask(&chain, probe(), vec![ORTHORY]);
    passed(&chain, n);
    let again = answer(&chain, ORTHORY, Op::Ran { n }).unwrap_err();
    assert_eq!(again.code, code::WRONG_STATE);
    assert!(
        (again.message).starts_with(&format!("account 15 passed request {n} on to 18")),
        "{}",
        again.message
    );
    answer(&chain, EDDY, Op::Decline { n }).unwrap();
    assert_eq!(approval(&chain, n).state, State::Closed);
    let heard = "declined by 18".as_bytes().to_vec();
    let heard = (Reason::Result, heard, Actor::Account(EDDY));
    assert_eq!(told(&chain, ASKER), [heard]);
}

#[test]
fn it_is_passed_on_only_to_somebody_else_who_did_not_pass_it_on() {
    let chain = chain();
    let n = ask(&chain, probe(), vec![ORTHORY]);
    assert_eq!(
        refused(&chain, STRANGER, n, &[EDDY]).code,
        code::UNAUTHORIZED
    );
    assert_eq!(refused(&chain, ORTHORY, n, &[]).code, code::INVALID_INPUT);
    assert_eq!(
        refused(&chain, ORTHORY, n, &[ORTHORY]).code,
        code::INVALID_INPUT
    );
    passed(&chain, n);
    let back = refused(&chain, EDDY, n, &[ORTHORY]);
    assert_eq!(back.code, code::WRONG_STATE, "{}", back.message);
    let waits = [ORTHORY, EDDY].map(|signer| waits_for(&chain, signer));
    assert_eq!(waits, [false, true]);
}

#[test]
fn a_vote_and_a_choice_are_nobodys_to_pass_on() {
    let chain = chain();
    let vote = Target::Vote {
        role: "egress".into(),
        op: vec![7],
    };
    let vote = ask(&chain, vote, vec![ORTHORY]);
    assert_eq!(
        refused(&chain, ORTHORY, vote, &[EDDY]).code,
        code::INVALID_INPUT
    );
    let made = from_probe(&chain, &asked_choice("7")).unwrap();
    let made: u64 = abi::decode(&made).unwrap();
    assert_eq!(
        refused(&chain, ORTHORY, made, &[EDDY]).code,
        code::INVALID_INPUT
    );
}
