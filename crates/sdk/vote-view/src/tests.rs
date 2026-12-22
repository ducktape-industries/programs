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

fn vote(voted: Voted, nested: Vec<Receipt>) -> Receipt {
    let output = abi::encode(&voted);
    receipt(
        valset_contract::PROGRAM,
        Outcome::Applied { output },
        nested,
    )
}

fn enacted(change: Outcome) -> Receipt {
    let change = receipt("programs", change, vec![]);
    let reply = receipt(valset_contract::PROGRAM, applied(), vec![]);
    vote(Voted::Enacted, vec![change, reply])
}

fn counted() -> Receipt {
    let voted = Voted::Counted {
        votes: 1,
        needed: 2,
    };
    vote(voted, vec![])
}

fn refused() -> Outcome {
    Outcome::Rejected(refusal())
}

#[test]
fn a_kept_bulk_names_each_change_a_passed_vote_did_not_make() {
    let change = receipt("programs", applied(), vec![]);
    let taken = vec![change.clone(), enacted(applied()), counted()];
    let bulk = receipt("$bulk", applied(), taken);
    assert_eq!(untaken(&bulk, 3, 4), []);
    let steps = vec![change, enacted(refused()), enacted(applied())];
    let bulk = receipt("$bulk", applied(), steps);
    let why = RoleVote::ChangeRefused(refusal()).message();
    assert_eq!(untaken(&bulk, 3, 4), [(1, why)]);
}

#[test]
fn a_bulk_refused_by_the_step_that_ends_it_names_each_change_not_taken_with_its_own_reason() {
    let steps = vec![
        enacted(applied()),
        enacted(refused()),
        counted(),
        receipt("updates", refused(), vec![]),
    ];
    let bulk = receipt("$bulk", refused(), steps);
    let counted = RoleVote::Counted {
        votes: 1,
        needed: 2,
    };
    let refused = RoleVote::ChangeRefused(refusal());
    assert_eq!(
        untaken(&bulk, 3, 4),
        [(1, refused.message()), (2, counted.message())]
    );
}

#[test]
fn a_bulk_that_stopped_at_a_change_names_that_change_alone() {
    let by_vote = receipt(valset_contract::PROGRAM, refused(), vec![]);
    let by_holder = receipt("programs", refused(), vec![]);
    let vote = RoleVote::VoteRefused(refusal()).message();
    for (stopped, why) in [(by_vote, vote), (by_holder, refusal().message)] {
        let bulk = receipt("$bulk", refused(), vec![counted(), stopped]);
        assert_eq!(untaken(&bulk, 3, 4), [(1, why)]);
    }
}
