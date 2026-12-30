use super::*;
use valset_contract::{Decision, Outcome as Became};

fn vote(outcome: Outcome) -> Receipt {
    Receipt {
        program: valset_contract::PROGRAM.into(),
        outcome,
        nested: vec![],
        events: vec![],
    }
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
fn a_vote_sent_in_one_act_with_other_ops_is_read_from_its_own_step() {
    let of = |program: &str, nested| Receipt {
        program: program.into(),
        nested,
        ..voted(Voted::Enacted)
    };
    let counted = || {
        voted(Voted::Counted {
            votes: 1,
            needed: 2,
        })
    };
    let steps = vec![of("halo", vec![]), counted()];
    let voter = valset_contract::PROGRAM;
    let act = of(abi::bulk::PROGRAM, steps);
    assert_eq!(of_the_vote(act, voter), Some(counted()));
    assert_eq!(of_the_vote(counted(), voter), Some(counted()));
    assert_eq!(of_the_vote(of("halo", vec![]), voter), None);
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
fn several_at_once_are_applied_once_each_is_and_say_why_one_was_left_out() {
    let refused = || Became::Refused {
        code: "denied".into(),
        why: "room rules are not yours to edit".into(),
    };
    let of = |outcomes| decided(&decision(7, Became::Each(outcomes)), 7);
    assert_eq!(
        of(vec![Became::Applied, Became::Applied]),
        RoleVote::Applied
    );
    assert_eq!(of(vec![refused(), Became::Sent]), RoleVote::Unknown);
    let left_out = of(vec![Became::Applied, refused()]);
    assert_eq!(left_out, RoleVote::ChangeRefused(refusal()));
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

#[test]
fn votes_are_enough_only_by_as_many_different_validators() {
    use crate::open::Counted;
    use valset_contract::{Later, Motion, Open, Waiting};

    let motion = Motion::Door { open: true };
    let counted = |voters: &[&[u8]]| Counted {
        needed: 2,
        waiting: vec![Waiting {
            motion: Open::of(&motion),
            voters: voters.iter().map(|voter| voter.to_vec()).collect(),
            from: Later(None),
        }],
        read_at: None,
    };
    let own = [vec![1]];
    let (by_the_reader, by_another) = (counted(&[&[1]]), counted(&[&[2]]));
    assert!(by_the_reader.has_every_vote_of(&own, &motion));
    assert!(!by_the_reader.passes_with(&own, &motion));
    assert!(!by_another.has_every_vote_of(&own, &motion));
    assert!(by_another.passes_with(&own, &motion));
    assert!(!by_another.passes_with(&own, &Motion::Door { open: false }));
}

#[test]
fn a_computer_is_waited_for_only_by_the_vote_that_seats_it() {
    use crate::open::Vote;
    use valset_contract::Motion;

    let vote = |motion: Motion, voters: usize| Vote {
        id: String::new(),
        motion: abi::encode(&motion),
        voters: (0..voters).map(|voter| vec![voter as u8]).collect(),
        from: None,
        request: None,
        unasked: vec![],
        answered_at: None,
    };
    let key = vec![7];
    let seats = Motion::Promote { key: key.clone() };
    assert!(vote(seats.clone(), 2).waits_for_its_computer(2));
    assert!(!vote(seats, 1).waits_for_its_computer(2));
    let stuck = vote(Motion::Demote { key }, 1);
    assert!(!stuck.waits_for_its_computer(1), "the last validator's");
    assert!(crate::ui::waits(&stuck, 1).is_none());
    let put_off = Vote {
        from: Some(128),
        ..stuck
    };
    let waits = crate::ui::waits(&put_off, 1).unwrap();
    assert_eq!(waits.said(), crate::ui::WAITS_FOR_AN_EPOCH.said());
}

#[test]
fn a_vote_that_is_counted_with_enough_votes_has_passed() {
    let counted = |votes| RoleVote::Counted { votes, needed: 2 }.message();
    assert_eq!(counted(1), "Vote counted, 1 of 2");
    assert_eq!(counted(2), "Vote passed, the change follows by itself");
}
