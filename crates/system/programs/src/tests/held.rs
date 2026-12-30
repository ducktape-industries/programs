// What programs holds of the code it names, on lines of its own: a change's while it waits, and
// what a name runs and ran just before.

use ::program::AccountNumber;

use super::*;
use crate::NOTICE;

const CAROL: AccountNumber = 7;

fn holds(store: &MockHost, code: BlobId) -> bool {
    let host = store.borrow();
    host.lines.values().any(|held| *held == code)
}

fn landed(store: &MockHost, height: u64, change: Change) {
    schedule(store, height, change).unwrap();
    fold_to(store, height);
}

fn codes<const N: usize>(store: &MockHost, blobs: &MockHost, named: [&str; N]) -> [BlobId; N] {
    named.map(|body| readable(store, blobs, body.as_bytes()))
}

#[test]
fn a_change_holds_the_code_it_brings_from_the_op_that_schedules_it_until_it_is_taken_back() {
    let (store, blobs) = founded_with_blobs();
    let [program, view] = codes(&store, &blobs, ["program", "view"]);
    schedule(&store, 5, Change::Set(entry("o/new", program))).unwrap();
    let drawn = View {
        name: "o/drawn".into(),
        view,
    };
    schedule(&store, 6, Change::SetView(drawn)).unwrap();
    assert!(holds(&store, program));
    assert!(holds(&store, view));
    for (height, name) in [(5, "o/new"), (6, "o/drawn")] {
        let cancel = Op::Cancel {
            height,
            program: name.into(),
        };
        Programs::execute(&store.exec(authority(1)), cancel).unwrap();
    }
    assert!(!holds(&store, program));
    assert!(!holds(&store, view));
}

#[test]
fn a_name_holds_what_it_runs_and_what_it_ran_just_before_until_it_goes() {
    let (store, blobs) = founded_with_blobs();
    let run = codes(&store, &blobs, ["first", "second", "third"]);
    for (height, code) in (5..).zip(run) {
        landed(&store, height, Change::Set(entry("o/new", code)));
    }
    assert_eq!(run.map(|code| holds(&store, code)), [false, true, true]);

    let back = Change::Set(entry("o/new", run[1]));
    landed(&store, 8, back);
    assert_eq!(run.map(|code| holds(&store, code)), [false, true, true]);

    let renamed = Change::Rename {
        from: "o/new".into(),
        to: "o/newer".into(),
    };
    landed(&store, 9, renamed);
    assert_eq!(run.map(|code| holds(&store, code)), [false, true, false]);

    landed(&store, 10, Change::Remove("o/newer".into()));
    assert_eq!(run.map(|code| holds(&store, code)), [false; 3]);
}

#[test]
fn a_view_is_held_while_it_is_listed() {
    let (store, blobs) = founded_with_blobs();
    let [view] = codes(&store, &blobs, ["view"]);
    let drawn = View {
        name: "o/drawn".into(),
        view,
    };
    landed(&store, 5, Change::SetView(drawn));
    assert!(holds(&store, view));
    landed(&store, 6, Change::RemoveView("o/drawn".into()));
    assert!(!holds(&store, view));
}

#[test]
fn a_vote_that_takes_the_place_of_an_accounts_change_holds_the_code_both_bring() {
    let (store, code) = founded();
    let height = 1 + NOTICE;
    let set = Change::Set(entry("o/new", code));
    let by_carol = Env {
        height: 1,
        ..MockHost::env(crate::PROGRAM)
    }
    .signed([CAROL as u8; 32], Some(CAROL));
    let over = Op::ScheduleOver {
        scheduled: Scheduled {
            height,
            change: set.clone(),
        },
        expected: None,
    };
    Programs::execute(&store.exec(by_carol), over).unwrap();
    schedule(&store, height, set).unwrap();
    assert!(holds(&store, code));
    fold_to(&store, height);
    assert!(holds(&store, code));
}

#[test]
fn an_upgrade_holds_what_a_build_that_held_nothing_left_running_and_waiting() {
    let (store, blobs) = founded_with_blobs();
    let named = codes(&store, &blobs, ["runs", "waits"]);
    let [runs, waits] = named;
    landed(&store, 5, Change::Set(entry("o/new", runs)));
    schedule(&store, 9, Change::Set(entry("o/new", waits))).unwrap();
    store.borrow_mut().lines.clear();
    assert_eq!(named.map(|code| holds(&store, code)), [false, false]);

    super::preparations::seat_validators(&store, &[VALIDATOR]);
    let landing = store.exec(env(5, Origin::Root));
    Programs::upgraded(::program::Upgrade::new(landing, runs)).unwrap();
    assert_eq!(named.map(|code| holds(&store, code)), [true, true]);
    fold_to(&store, 9);
    assert_eq!(named.map(|code| holds(&store, code)), [true, true]);
}
