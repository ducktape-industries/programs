// Two change one name at the same moment, in both orders: the very same act done twice is done
// once, and the second of two different ones is refused naming who made the first.

use ::program::Cause;

use super::*;

const LIVE: BlobId = BlobId::Sha256([1; 32]);
const OTHER: BlobId = BlobId::Sha256([3; 32]);

fn over_live(height: u64, code: BlobId) -> Op {
    Op::ScheduleOver {
        scheduled: Scheduled {
            height,
            change: set("chat", code),
        },
        expected: Some(LIVE),
    }
}

fn as_sent(store: &MockHost, env: Env, op: Op) -> Result<(), Error> {
    store.attempt(|| Programs::execute(&store.exec(env), op))
}

fn held_by_both(store: &MockHost) {
    let both = Holder::Accounts(vec![CAROL, DAN]);
    run(store, vote(), own("chat", both)).unwrap();
}

#[test]
fn the_same_change_scheduled_twice_waits_once() {
    let (store, code) = seated();
    held_by_both(&store);
    as_sent(&store, by(CAROL), over_live(EARLIEST + 1, code)).unwrap();
    let stands = [(EARLIEST + 1, "chat".to_owned(), Some(CAROL))];
    let in_blocks = Op::ScheduleOverIn {
        blocks: NOTICE,
        change: set("chat", code),
        expected: Some(LIVE),
    };
    let again = [EARLIEST, EARLIEST + 1, EARLIEST + 2].map(|height| over_live(height, code));
    for op in again.into_iter().chain([in_blocks]) {
        as_sent(&store, by(DAN), op).unwrap();
        assert_eq!(waiting(&store), stands);
    }
    let stranger = as_sent(&store, by(EVE), over_live(EARLIEST, code)).unwrap_err();
    assert_eq!(stranger.code, code::UNAUTHORIZED);
}

fn ends_asked_for(store: &MockHost) -> Vec<(u64, Vec<u8>)> {
    let sent = store.take_emissions().into_iter();
    let told = sent.filter(|message| message.target == MockHost::role(abi::role::AWAITS));
    let read = told.map(|message| abi::decode::<awaits_contract::Op>(&message.payload).unwrap());
    let later = read.filter_map(|op| match op {
        awaits_contract::Op::Later { ticket, work, .. } => Some((ticket, work)),
        _ => None,
    });
    later.collect()
}

#[test]
fn whoever_schedules_what_waits_already_hears_the_same_end() {
    let (store, code) = seated();
    held_by_both(&store);
    let called = |account, ticket| Env {
        cause: Cause::Call { ticket },
        ..by(account)
    };
    let work = abi::encode(&(EARLIEST, "chat".to_owned()));
    as_sent(&store, called(CAROL, 7), over_live(EARLIEST, code)).unwrap();
    assert_eq!(ends_asked_for(&store), [(7, work.clone())]);
    as_sent(&store, called(DAN, 8), over_live(EARLIEST + 1, code)).unwrap();
    assert_eq!(ends_asked_for(&store), [(8, work)]);
}

#[test]
fn a_change_that_keeps_the_code_and_is_scheduled_twice_waits_once() {
    let (store, code) = seated();
    held_by_both(&store);
    as_sent(&store, by(CAROL), over_live(EARLIEST, code)).unwrap();
    let with_params = |params, height| Op::ScheduleOver {
        scheduled: Scheduled {
            height,
            change: set_with("chat", code, params),
        },
        expected: Some(code),
    };
    as_sent(&store, by(CAROL), with_params(1, EARLIEST + 1)).unwrap();
    let stands = [EARLIEST, EARLIEST + 1].map(|at| (at, "chat".to_owned(), Some(CAROL)));
    for height in [EARLIEST + 1, EARLIEST + 2] {
        as_sent(&store, by(DAN), with_params(1, height)).unwrap();
        assert_eq!(waiting(&store), stands, "sent again for {height}");
    }
    as_sent(&store, by(DAN), with_params(2, EARLIEST + 2)).unwrap();
    assert_eq!(waiting(&store).len(), 3, "other params are another change");
}

#[test]
fn a_change_over_a_base_that_moved_names_who_moved_it() {
    let (store, code) = seated();
    held_by_both(&store);
    as_sent(&store, by(CAROL), over_live(EARLIEST, code)).unwrap();
    let refused = as_sent(&store, by(DAN), over_live(EARLIEST, OTHER)).unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE);
    let who = format!(
        "account {CAROL} scheduled a change to it at block {}, for block {EARLIEST}",
        TIP + 1
    );
    assert!(refused.message.contains(&who), "{}", refused.message);
    assert_eq!(
        waiting(&store),
        [(EARLIEST, "chat".to_owned(), Some(CAROL))]
    );
}

#[test]
fn a_program_that_waits_to_be_told_is_refused_a_change_it_does_not_hold() {
    let (store, code) = seated();
    as_sent(&store, vote(), over_live(EARLIEST, code)).unwrap();
    #[allow(deprecated)]
    let told = Op::ScheduleTold {
        blocks: NOTICE,
        change: set("chat", code),
        expected: Some(LIVE),
        told: b"ended:".to_vec(),
    };
    let refused = as_sent(&store, vote(), told).unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE);
}

#[test]
fn a_change_cancelled_twice_is_cancelled_once() {
    let (store, code) = seated();
    held_by_both(&store);
    as_sent(&store, by(CAROL), over_live(EARLIEST, code)).unwrap();
    for holder in [CAROL, DAN, CAROL] {
        as_sent(&store, by(holder), cancel_at(EARLIEST, "chat")).unwrap();
        assert!(waiting(&store).is_empty());
    }
    let mistyped = as_sent(&store, by(CAROL), cancel_at(EARLIEST + 5, "chat")).unwrap_err();
    assert_eq!(mistyped.code, code::NOT_FOUND);
}

#[test]
fn cancelling_what_landed_says_so() {
    let (store, code) = seated();
    as_sent(&store, by(CAROL), over_live(EARLIEST, code)).unwrap();
    fold_to(&store, EARLIEST);
    fold_to(&store, EARLIEST + 1);
    let later = Env {
        height: EARLIEST + 1,
        ..by(CAROL)
    };
    let late = as_sent(&store, later, cancel_at(EARLIEST, "chat")).unwrap_err();
    assert_eq!(late.code, code::WRONG_STATE);
    assert!(late.message.contains("landed"), "{}", late.message);
}

#[test]
fn a_name_handed_over_while_its_holder_schedules_keeps_what_was_scheduled() {
    let (store, code) = seated();
    as_sent(&store, by(CAROL), over_live(EARLIEST, code)).unwrap();
    run(&store, by(CAROL), own("chat", Holder::Account(DAN))).unwrap();
    let stands = [(EARLIEST, "chat".to_owned(), Some(CAROL))];
    assert_eq!(waiting(&store), stands);
    let late = refused(&store, by(CAROL), at(EARLIEST + 1, set("chat", code)));
    assert_eq!(late, code::UNAUTHORIZED);
    assert_eq!(waiting(&store), stands);
}

#[test]
fn a_name_handed_over_twice_is_handed_once() {
    let (store, _) = seated();
    for _ in 0..2 {
        run(&store, by(CAROL), own("chat", Holder::Account(DAN))).unwrap();
        assert_eq!(owner(&store, "chat"), Some(Holder::Account(DAN)));
    }
    let elsewhere = refused(&store, by(CAROL), own("chat", Holder::Account(EVE)));
    assert_eq!(elsewhere, code::UNAUTHORIZED);
}
