//! Two answer one request at the same moment, or one person answers it from two devices: the first
//! in chain order stands, and the second is told how it stands and who did it.
use super::*;

fn refused(chain: &MockChain, by: AccountNumber, op: Op) -> String {
    let refused = answer(chain, by, op).unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE, "{}", refused.message);
    refused.message
}

fn at(chain: &MockChain, n: u64) -> u64 {
    let answers = approval(chain, n).answers;
    answers.last().expect("an answer").height
}

fn asked(chain: &MockChain) -> u64 {
    ask(chain, probe(), vec![ORTHORY, EDDY])
}

fn vote() -> Target {
    Target::Vote {
        role: "egress".into(),
        op: vec![7],
    }
}

#[test]
fn the_second_to_approve_reads_who_approved() {
    let chain = chain();
    let n = asked(&chain);
    answer(&chain, ORTHORY, Op::Ran { n }).unwrap();
    let block = at(&chain, n);
    let why = refused(&chain, EDDY, Op::Ran { n });
    assert_eq!(
        why,
        format!("request {n} is over: run by account 15 at block {block}")
    );
    assert_eq!(answered(&chain, n), [(ORTHORY, Answered::Ran)]);
}

#[test]
fn an_approval_from_a_second_device_is_refused_so_its_op_is_undone() {
    let chain = chain();
    let n = asked(&chain);
    answer(&chain, ORTHORY, Op::Ran { n }).unwrap();
    refused(&chain, ORTHORY, Op::Ran { n });
    let voted = ask(&chain, vote(), vec![ORTHORY, EDDY]);
    answer(&chain, ORTHORY, Op::Ran { n: voted }).unwrap();
    let block = at(&chain, voted);
    let why = refused(&chain, ORTHORY, Op::Ran { n: voted });
    assert_eq!(
        why,
        format!("account 15 answered request {voted} at block {block}: ran")
    );
}

#[test]
fn a_decline_after_an_approval_names_who_approved() {
    let chain = chain();
    let n = asked(&chain);
    answer(&chain, ORTHORY, Op::Ran { n }).unwrap();
    let why = refused(&chain, EDDY, Op::Decline { n });
    assert!(why.contains("run by account 15"), "{why}");
    assert_eq!(answered(&chain, n), [(ORTHORY, Answered::Ran)]);
}

#[test]
fn an_approval_after_a_decline_names_who_declined() {
    let chain = chain();
    let n = asked(&chain);
    answer(&chain, ORTHORY, Op::Decline { n }).unwrap();
    let why = refused(&chain, EDDY, Op::Ran { n });
    assert!(why.contains("declined by account 15"), "{why}");
    assert_eq!(answered(&chain, n), [(ORTHORY, Answered::Declined)]);
}

#[test]
fn a_request_taken_back_and_one_answered_say_who_was_first() {
    let chain = chain();
    let (back, ran) = (asked(&chain), asked(&chain));
    answer(&chain, ASKER, Op::Withdraw { n: back }).unwrap();
    for late in [Op::Ran { n: back }, Op::Decline { n: back }] {
        let why = refused(&chain, ORTHORY, late);
        assert_eq!(
            why,
            format!("request {back} is over: account 21, who asked it, took it back")
        );
    }
    answer(&chain, ORTHORY, Op::Ran { n: ran }).unwrap();
    let why = refused(&chain, ASKER, Op::Withdraw { n: ran });
    assert!(why.contains("run by account 15"), "{why}");
    assert_eq!(approval(&chain, ran).state, State::Closed);
}

#[test]
fn declining_what_is_declined_writes_nothing() {
    let chain = chain();
    let n = asked(&chain);
    answer(&chain, ORTHORY, Op::Decline { n }).unwrap();
    let (stood, heard) = (approval(&chain, n), told(&chain, ASKER));
    for signer in [ORTHORY, EDDY] {
        answer(&chain, signer, Op::Decline { n }).unwrap();
    }
    assert_eq!(approval(&chain, n), stood);
    assert_eq!(told(&chain, ASKER), heard);
    let stranger = answer(&chain, STRANGER, Op::Decline { n }).unwrap_err();
    assert_eq!(stranger.code, code::WRONG_STATE);
}

#[test]
fn a_vote_one_signer_declined_still_takes_the_others_own_answer() {
    let chain = chain();
    let n = ask(&chain, vote(), vec![ORTHORY, EDDY]);
    answer(&chain, ORTHORY, Op::Decline { n }).unwrap();
    answer(&chain, ORTHORY, Op::Decline { n }).unwrap();
    assert_eq!(answered(&chain, n), [(ORTHORY, Answered::Declined)]);
    answer(&chain, EDDY, Op::Decline { n }).unwrap();
    let both = [(ORTHORY, Answered::Declined), (EDDY, Answered::Declined)];
    assert_eq!(answered(&chain, n), both);
}

#[test]
fn taking_back_what_is_taken_back_writes_nothing() {
    let chain = chain();
    let n = asked(&chain);
    answer(&chain, ASKER, Op::Withdraw { n }).unwrap();
    let (stood, heard) = (approval(&chain, n), told(&chain, ORTHORY));
    answer(&chain, ASKER, Op::Withdraw { n }).unwrap();
    assert_eq!(approval(&chain, n), stood);
    assert_eq!(told(&chain, ORTHORY), heard);
}
