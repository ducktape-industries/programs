//! Two who vote at once, and a vote taken back beside the one that passes the motion: the later
//! hears how the motion stands, and nothing passed is opened again.
use ::program::Cause;

use super::*;

fn at(height: u64, voter: u8) -> Env {
    Env {
        height,
        ..env(Origin::Signed(key(voter)))
    }
}

fn answer(store: &MockHost, height: u64, voter: u8, op: Op) -> Voted {
    store
        .attempt(|| Valset::execute(&store.exec(at(height, voter)), op))
        .unwrap();
    abi::decode(&store.take_output()).unwrap()
}

fn passed_at(store: &MockHost, motion: &Motion) -> Option<u64> {
    let motion = motion.clone();
    match ask(store, Query::Decision { motion }) {
        Reply::Decision(decision) => decision.map(|decision| decision.height),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_vote_read_before_others_passed_the_motion_answers_enacted_and_opens_nothing() {
    let cancel = Motion::Role {
        role: abi::role::PROGRAMS.into(),
        op: vec![1],
    };
    for motion in [cancel, Motion::Door { open: true }] {
        let store = found(&[1, 2, 3], 8).unwrap();
        let since = |since| Op::VoteSince {
            motion: motion.clone(),
            since,
        };
        let counted = Voted::Counted {
            votes: 1,
            needed: 3,
        };
        assert_eq!(answer(&store, 10, 1, since(9)), counted, "it opens one too");
        answer(&store, 11, 2, since(10));
        assert_eq!(answer(&store, 12, 3, since(10)), Voted::Enacted);
        assert_eq!(passed_at(&store, &motion), Some(12));
        store.take_emissions();

        assert_eq!(answer(&store, 13, 3, since(11)), Voted::Enacted);
        assert!(store.take_emissions().is_empty(), "sent once");
        assert!(motions(&store, 13).1.is_empty(), "nothing waits again");
        assert_eq!(passed_at(&store, &motion), Some(12));
        assert_eq!(refused(&store, 7, since(11)), code::UNAUTHORIZED);
    }
}

#[test]
fn a_late_vote_hears_the_end_of_the_op_the_motion_sent_as_the_others_do() {
    let store = founded();
    let cancel = Motion::Role {
        role: abi::role::PROGRAMS.into(),
        op: vec![1],
    };
    for (height, voter) in [(10, 1), (11, 2)] {
        answer(&store, height, voter, Op::Vote(cancel.clone()));
    }
    assert_eq!(decision(&store, &cancel), Some(Outcome::Sent));
    store.take_emissions();
    let called = Env {
        cause: Cause::Call { ticket: 7 },
        ..at(12, 1)
    };
    let late = Op::VoteSince {
        motion: cancel,
        since: 10,
    };
    <Valset as Program>::execute(&store.exec(called), late).unwrap();
    let voted: Voted = abi::decode(&store.take_output()).unwrap();
    assert_eq!(voted, Voted::Enacted);
    let [told] = store.take_emissions().try_into().unwrap();
    assert_eq!(told.target, awaits::PROGRAM);
    let told = abi::decode(&told.payload).unwrap();
    assert!(matches!(told, awaits::Op::Later { ticket: 7, .. }));
}

#[test]
fn what_the_op_came_to_later_leaves_the_block_the_motion_passed_in() {
    let store = founded();
    let cancel = Motion::Role {
        role: abi::role::PROGRAMS.into(),
        op: vec![1],
    };
    for (height, voter) in [(10, 1), (11, 2)] {
        answer(&store, height, voter, Op::Vote(cancel.clone()));
    }
    let sent = ::program::MessageId {
        program: crate::PROGRAM.into(),
        seq: 0,
    };
    let refused = ::program::Outcome::Rejected(Error::new(code::NOT_FOUND, "no such change"));
    Valset::reply(&store.exec(at(14, 1)), &sent, &refused).unwrap();
    let became = decision(&store, &cancel);
    assert!(
        matches!(became, Some(Outcome::Refused { .. })),
        "{became:?}"
    );
    assert_eq!(passed_at(&store, &cancel), Some(11));
}

#[test]
fn a_motion_opened_anew_after_it_passed_takes_the_votes_of_who_read_it_then() {
    let store = found(&[1, 2, 3], 8).unwrap();
    let motion = Motion::Role {
        role: abi::role::PROGRAMS.into(),
        op: vec![1],
    };
    for voter in [1, 2, 3] {
        answer(&store, 10, voter, Op::Vote(motion.clone()));
    }
    let counted = |votes| Voted::Counted { votes, needed: 3 };
    let proposed = answer(&store, 20, 1, Op::Vote(motion.clone()));
    assert_eq!(proposed, counted(1));
    let joined = Op::VoteSince { motion, since: 20 };
    assert_eq!(answer(&store, 21, 2, joined), counted(2));
}

#[test]
fn a_vote_from_the_block_the_motion_passed_in_opens_it_anew() {
    let store = founded();
    let cancel = Motion::Role {
        role: abi::role::PROGRAMS.into(),
        op: vec![1],
    };
    let since = |since| Op::VoteSince {
        motion: cancel.clone(),
        since,
    };
    answer(&store, 10, 1, since(9));
    assert_eq!(answer(&store, 11, 2, since(10)), Voted::Enacted);
    let counted = Voted::Counted {
        votes: 1,
        needed: 2,
    };
    assert_eq!(answer(&store, 14, 1, since(11)), counted);
}

#[test]
fn a_vote_taken_back_after_the_motion_passed_is_refused_naming_the_block() {
    let store = founded();
    let motion = Motion::Door { open: true };
    answer(&store, 10, 1, Op::Vote(motion.clone()));
    answer(&store, 11, 2, Op::Vote(motion.clone()));
    let late =
        store.refused(|| Valset::execute(&store.exec(at(12, 1)), Op::Unvote(motion.clone())));
    assert_eq!(late.code, code::WRONG_STATE);
    assert!(late.message.contains("approved at block 11"), "{late:?}");
}

#[test]
fn a_motion_dropped_after_it_passed_before_is_taken_back_twice_as_once() {
    let store = founded();
    let cancel = Motion::Role {
        role: abi::role::PROGRAMS.into(),
        op: vec![1],
    };
    for voter in [1, 2] {
        answer(&store, 10, voter, Op::Vote(cancel.clone()));
    }
    let none_left = Voted::Counted {
        votes: 0,
        needed: 2,
    };
    answer(&store, 30, 1, Op::Vote(cancel.clone()));
    for height in [31, 32] {
        let taken_back = answer(&store, height, 1, Op::Unvote(cancel.clone()));
        assert_eq!(
            taken_back, none_left,
            "it never passed since it was opened anew"
        );
    }
    for voter in [1, 2] {
        answer(&store, 40, voter, Op::Vote(cancel.clone()));
    }
    let late =
        store.refused(|| Valset::execute(&store.exec(at(41, 1)), Op::Unvote(cancel.clone())));
    assert!(late.message.contains("approved at block 40"), "{late:?}");
}
