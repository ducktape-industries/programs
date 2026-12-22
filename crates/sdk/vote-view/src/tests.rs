use super::*;
use view::methods::{Receipt, Tx};

const FRAME: [u8; 32] = [4; 32];
const VOTER: &str = "validators";

fn receipt(program: &str, outcome: Outcome, nested: Vec<Receipt>) -> Receipt {
    Receipt {
        program: program.into(),
        outcome,
        nested,
        events: vec![],
    }
}

fn applied() -> Outcome {
    Outcome::Applied { output: vec![] }
}

fn refusal() -> Error {
    Error::new("denied", "room rules are not yours to edit")
}

fn landed(voted: Voted, nested: Vec<Receipt>) -> Located {
    let vote = Outcome::Applied {
        output: abi::encode(&voted),
    };
    Located {
        tx: Tx {
            hash: FRAME,
            target: VOTER.into(),
            receipt: Some(receipt(VOTER, vote, nested)),
            ..Tx::default()
        },
        ..Located::default()
    }
}

#[test]
fn passage_does_not_mean_the_change_took_effect() {
    let refused = receipt("chat", Outcome::Rejected(refusal()), vec![]);
    let reply = receipt(VOTER, applied(), vec![]);
    let tx = landed(Voted::Enacted, vec![refused.clone(), reply.clone()]);
    let vote = result(VOTER, FRAME, tx.clone());
    assert_eq!(vote, RoleVote::ChangeRefused(refusal()));
    assert!(vote.message().contains("room rules are not yours to edit"));
    assert_eq!(result("other", FRAME, tx.clone()), RoleVote::Unknown);
    assert_eq!(result(VOTER, [1; 32], tx), RoleVote::Unknown);
    let handled = receipt("chat", applied(), vec![refused]);
    let success = landed(Voted::Enacted, vec![handled, reply]);
    assert_eq!(result(VOTER, FRAME, success), RoleVote::Applied);
}

#[test]
fn incomplete_and_unreadable_receipts_are_not_application() {
    let parked = receipt("chat", applied(), vec![]);
    let mut missing = landed(Voted::Enacted, vec![]);
    missing.tx.receipt = None;
    let mut unreadable = landed(
        Voted::Enacted,
        vec![parked.clone(), receipt(VOTER, applied(), vec![])],
    );
    unreadable.tx.receipt.as_mut().unwrap().outcome = applied();
    for tx in [
        missing,
        unreadable,
        landed(Voted::Enacted, vec![]),
        landed(Voted::Enacted, vec![parked]),
    ] {
        assert_eq!(result(VOTER, FRAME, tx), RoleVote::Unknown);
    }
}

#[test]
fn refusing_the_vote_is_distinct_from_counting_it_or_refusing_the_change() {
    let counted = Voted::Counted {
        votes: 1,
        needed: 2,
    };
    let mut tx = landed(counted, vec![]);
    assert_eq!(
        result(VOTER, FRAME, tx.clone()),
        RoleVote::Counted {
            votes: 1,
            needed: 2
        }
    );
    tx.tx.receipt.as_mut().unwrap().outcome = Outcome::Rejected(refusal());
    assert_eq!(result(VOTER, FRAME, tx), RoleVote::VoteRefused(refusal()));
}

#[test]
fn a_bulk_is_done_only_when_every_vote_in_it_ran_its_change() {
    let vote = |change: Outcome| {
        let output = abi::encode(&Voted::Enacted);
        let nested = vec![
            receipt("programs", change, vec![]),
            receipt(valset_contract::PROGRAM, applied(), vec![]),
        ];
        receipt(
            valset_contract::PROGRAM,
            Outcome::Applied { output },
            nested,
        )
    };
    for (second, answer) in [
        (applied(), Ok(())),
        (
            Outcome::Rejected(refusal()),
            Err(RoleVote::ChangeRefused(refusal()).message()),
        ),
    ] {
        let steps = vec![
            receipt("programs", applied(), vec![]),
            vote(applied()),
            vote(second),
        ];
        let bulk = receipt("kernel/bulk", applied(), steps);
        assert_eq!(each_vote(&bulk), answer);
    }
}
