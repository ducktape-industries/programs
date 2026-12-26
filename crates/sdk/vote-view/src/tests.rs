use super::*;
use valset_contract::{Decision, Outcome as Became};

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

fn vote(outcome: Outcome) -> Receipt {
    receipt(valset_contract::PROGRAM, outcome, vec![])
}

fn voted(voted: Voted) -> Receipt {
    vote(Outcome::Applied {
        output: abi::encode(&voted),
    })
}

fn decision(height: u64, outcome: Became) -> Vec<u8> {
    abi::encode(&Reply::Decision(Some(Decision { height, outcome })))
}

fn refusal() -> Error {
    Error::new("denied", "room rules are not yours to edit")
}

#[test]
fn a_vote_that_did_not_pass_says_how_it_stands_by_itself() {
    let counted = Voted::Counted {
        votes: 1,
        needed: 2,
    };
    assert_eq!(
        not_passed(&voted(counted)),
        Some(RoleVote::Counted {
            votes: 1,
            needed: 2
        })
    );
    assert_eq!(
        not_passed(&vote(Outcome::Rejected(refusal()))),
        Some(RoleVote::VoteRefused(refusal()))
    );
    let unreadable = vote(Outcome::Applied { output: vec![] });
    assert_eq!(not_passed(&unreadable), Some(RoleVote::Unknown));
    assert_eq!(not_passed(&voted(Voted::Enacted)), None);
}

#[test]
fn a_spent_press_is_told_from_a_refusal() {
    let of = |refused: Error| Undone::of(&Err(refused)).unwrap();
    let spent = Error::new(view::methods::refusal::NEEDS_GESTURE, "needs a press");
    assert!(of(spent).needs_press);
    assert!(!of(refusal()).needs_press);
}

#[test]
fn passage_does_not_mean_the_change_took_effect() {
    let refused = Became::Refused {
        code: "denied".into(),
        why: "room rules are not yours to edit".into(),
    };
    let vote = decided(&decision(7, refused), 7);
    assert_eq!(vote, RoleVote::ChangeRefused(refusal()));
    assert!(vote.message().contains("room rules are not yours to edit"));
    assert_eq!(decided(&decision(7, Became::Applied), 7), RoleVote::Applied);
    let answered_later = decision(9, Became::Applied);
    assert_eq!(decided(&answered_later, 7), RoleVote::Applied);
}

#[test]
fn a_vote_that_names_the_block_it_was_read_at_is_answered_by_what_others_passed_since() {
    let motion = || Motion::Role {
        role: "programs".into(),
        op: vec![1],
    };
    let passed_beside = decision(6, Became::Applied);
    let stands = |vote: Op| decided(&passed_beside, Cast::of(vote).unwrap().answered_from(7));
    let read = |read_at| Waits {
        read_at,
        motions: vec![abi::encode(&motion())],
    };
    let read_before = read(5).vote(motion());
    let named = Op::VoteSince {
        motion: motion(),
        since: 5,
    };
    assert_eq!(read_before, named);
    assert_eq!(stands(read_before.clone()), RoleVote::Applied);
    assert_eq!(stands(Op::Vote(motion())), RoleVote::Unknown);
    let read_after = read(6).vote(motion());
    assert_eq!(stands(read_after), RoleVote::Unknown);
    let opens = Waits::default().vote(motion());
    assert_eq!(opens, Op::Vote(motion()));
    let bytes = abi::encode(&read_before);
    assert!(is_role_vote(valset_contract::PROGRAM, &bytes));
    assert!(!is_role_vote("chat", &bytes));
}

#[test]
fn an_unanswered_older_or_missing_decision_is_not_application() {
    for answer in [
        decision(7, Became::Sent),
        decision(6, Became::Applied),
        abi::encode(&Reply::Decision(None)),
        vec![],
    ] {
        assert_eq!(decided(&answer, 7), RoleVote::Unknown);
    }
}

fn enacted(change: Outcome) -> Receipt {
    let output = abi::encode(&Voted::Enacted);
    let change = receipt("programs", change, vec![]);
    let reply = vote(applied());
    let nested = vec![change, reply];
    receipt(
        valset_contract::PROGRAM,
        Outcome::Applied { output },
        nested,
    )
}

fn counted() -> Receipt {
    voted(Voted::Counted {
        votes: 1,
        needed: 2,
    })
}

fn refused() -> Outcome {
    Outcome::Rejected(refusal())
}

#[test]
fn a_bulk_refused_by_the_step_that_ends_it_names_each_change_not_taken_with_its_own_reason() {
    let steps = vec![
        enacted(applied()),
        enacted(refused()),
        counted(),
        receipt("updates", refused(), vec![]),
    ];
    let counted = RoleVote::Counted {
        votes: 1,
        needed: 2,
    };
    let refused = RoleVote::ChangeRefused(refusal());
    assert_eq!(
        undone(&steps, 3, 4),
        [(1, refused.message()), (2, counted.message())]
    );
}

#[test]
fn a_bulk_that_stopped_at_a_change_names_that_change_alone() {
    let by_vote = receipt(valset_contract::PROGRAM, refused(), vec![]);
    let by_holder = receipt("programs", refused(), vec![]);
    let vote = RoleVote::VoteRefused(refusal()).message();
    for (stopped, why) in [(by_vote, vote), (by_holder, refusal().message)] {
        let steps = [counted(), stopped];
        assert_eq!(undone(&steps, 3, 4), [(1, why)]);
    }
}
