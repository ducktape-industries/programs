// Landed: a fold lists each change it takes in, newest first, and scheduling a change books the fold.
use ::program::{Env, Error, MessageId, MockHost, Origin, Outcome, Program, code};
use store::PageRequest;

use super::{entry, env, fold_to, founded, schedule};
use crate::{Asked, Change, Landed, Op, Programs, Query, Reply};

const APP: &str = "acme/app";

fn landed(store: &MockHost, height: u64) -> Vec<Landed> {
    let asked = Query::Landed {
        page: PageRequest::first(20),
    };
    match Programs::query(&store.query(env(height, Origin::Root)), asked).unwrap() {
        Reply::Landed(page) => page.items,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_fold_lists_each_change_it_takes_in_newest_first() {
    let (store, code) = founded();
    schedule(&store, 10, Change::Set(entry(APP, code))).unwrap();
    schedule(&store, 20, Change::Remove(APP.into())).unwrap();
    fold_to(&store, 9);
    assert!(landed(&store, 9).is_empty());
    let block_20 = Env {
        time: 5_000,
        ..env(20, Origin::Root)
    };
    Programs::execute(&store.exec(block_20), Op::Fold).unwrap();
    let asked = Some(Asked { height: 1, time: 0 });
    let [removed, set] = landed(&store, 20).try_into().unwrap();
    assert_eq!(
        (removed.height, removed.time, removed.program.as_str()),
        (20, 5_000, APP)
    );
    assert_eq!(
        (removed.change, removed.before, removed.by),
        (Change::Remove(APP.into()), Some(code), None)
    );
    assert_eq!((removed.asked, removed.source), (asked, None));
    assert_eq!(
        (set.height, set.change, set.before, set.asked),
        (10, Change::Set(entry(APP, code)), None, asked)
    );
    assert!(set.source.is_some());
}

#[test]
fn scheduling_a_change_books_the_fold_at_its_height() {
    let (store, code) = founded();
    store.take_emissions();
    schedule(&store, 10, Change::Set(entry(APP, code))).unwrap();
    let booked: Vec<_> = store
        .take_emissions()
        .into_iter()
        .map(|message| {
            let op: scheduler_contract::Op = abi::decode(&message.payload).unwrap();
            (message.target, op)
        })
        .collect();
    let fold = scheduler_contract::Op::Schedule {
        height: 10,
        target: crate::PROGRAM.into(),
        payload: abi::encode(&Op::Fold),
    };
    assert_eq!(booked, [(MockHost::role(abi::role::SCHEDULER), fold)]);
}

#[test]
fn a_fold_that_takes_in_a_removal_tells_awaits_what_stopped() {
    let (store, code) = founded();
    schedule(&store, 10, Change::Set(entry(APP, code))).unwrap();
    schedule(&store, 20, Change::Remove(APP.into())).unwrap();
    store.take_emissions();
    fold_to(&store, 19);
    assert!(store.take_emissions().is_empty());
    fold_to(&store, 20);
    let told = store.take_emissions();
    let [message] = told.as_slice() else {
        panic!("a fold told {told:?}");
    };
    let stopped = awaits_contract::Op::Stopped {
        program: APP.into(),
    };
    assert_eq!(message.target, MockHost::role(abi::role::AWAITS));
    assert_eq!(message.payload, abi::encode(&stopped));
    assert!(message.reply);
    let id = MessageId {
        program: crate::PROGRAM.into(),
        seq: 0,
    };
    let refused = Outcome::Rejected(Error::new(code::INVALID_INPUT, "awaits reads no such op"));
    Programs::reply(&store.exec(env(20, Origin::Root)), &id, &refused).unwrap();
}

#[test]
fn a_cancelled_change_is_never_listed() {
    let (store, code) = founded();
    schedule(&store, 10, Change::Set(entry(APP, code))).unwrap();
    let cancel = Op::Cancel {
        height: 10,
        program: APP.into(),
    };
    Programs::execute(&store.exec(super::authority(2)), cancel).unwrap();
    fold_to(&store, 10);
    assert!(landed(&store, 10).is_empty());
}
