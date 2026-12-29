// Changes that need each other's new code, which no order can put one behind the other: named to the
// kernel as one set, whatever block each waits for, and ended together.
use std::collections::BTreeMap;

use ::program::{BlobId, MockHost, Origin, Program};
use abi::kernel::programs::{Ask, Read, Reply as Told};
use abi::version::Version;

use super::landed::{
    APP, EYES, FIRST_EYES, READER, Round, all_landed, kernel_reads, landed, needs, next_landing,
    no, runs, tell, to_come, unlanded, wanted,
};
use super::since::upgrading;
use super::{authority, cancel, entry, env, founded, publish, schedule};
use crate::{Change, Op, Programs, Query, Reply, Scheduled, Step, Why};

const ALONE: &str = "acme/alone";

fn founded_as_one() -> (MockHost, BlobId) {
    let (store, code) = founded();
    upgrading(&store, Version::AsOne as u64);
    (store, code)
}

fn names(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

fn set_at(store: &MockHost, now: u64, height: u64, change: Change, after: &[&str]) {
    let set = Op::ScheduleAfter {
        expected: runs(store, now, change.program()),
        scheduled: Scheduled { height, change },
        after: names(after),
    };
    Programs::execute(&store.exec(authority(now)), set).unwrap();
}

fn set(store: &MockHost, height: u64, name: &str, code: BlobId, after: &[&str]) {
    set_at(store, 1, height, Change::Set(entry(name, code)), after);
}

fn together(store: &MockHost, now: u64, blocks: u64, steps: &[(&str, BlobId, &[&str])]) {
    let changes = steps.iter().map(|(name, code, after)| Step {
        change: Change::Set(entry(name, *code)),
        expected: runs(store, now, name),
        after: names(after),
    });
    let op = Op::ScheduleTogether {
        blocks,
        changes: changes.collect(),
    };
    Programs::execute(&store.exec(authority(now)), op).unwrap();
}

fn as_one(store: &MockHost, height: u64) -> Vec<Vec<String>> {
    match kernel_reads(store, height, Read::AsOne(height)) {
        Told::AsOne(sets) => sets,
        other => panic!("{other:?}"),
    }
}

fn says_they_land_as_one(store: &MockHost) -> bool {
    let ctx = store.query(env(10, Origin::Root));
    let reply = Programs::query(&ctx, Query::LandAsOne).unwrap();
    match reply {
        Reply::LandAsOne(as_one) => as_one,
        other => panic!("{other:?}"),
    }
}

fn why(store: &MockHost, height: u64) -> BTreeMap<String, Why> {
    let ended = unlanded(store, height).into_iter();
    ended.map(|row| (row.program, row.why)).collect()
}

fn needed(name: &str) -> Why {
    let why = format!("it needs the change of {name}, which did not land");
    Why::Refused(::program::kernel::refusal_from(::program::wrong_state(why)))
}

#[test]
fn only_those_that_need_each_other_are_one_set() {
    let (store, code) = founded_as_one();
    set(&store, 10, APP, code, &[READER]);
    set(&store, 10, READER, code, &[APP]);
    set(&store, 10, ALONE, code, &[]);
    set(&store, 10, "acme/later", code, &[APP]);
    assert_eq!(wanted(&store, 10, ALONE), Some(code));
    assert!(as_one(&store, 10).is_empty(), "a block of its own");
    tell(&store, 10, all_landed());
    assert_eq!(as_one(&store, 11), [names(&[APP, READER])]);
    assert_eq!(wanted(&store, 11, "acme/later"), None);
    tell(&store, 11, all_landed());
    assert_eq!(landed(&store, 11).len(), 3);
    assert!(as_one(&store, 12).is_empty());
    assert_eq!(wanted(&store, 12, "acme/later"), Some(code));
}

#[test]
fn a_set_is_named_only_where_the_kernel_lands_one() {
    let (store, code) = founded();
    upgrading(&store, Version::Told as u64);
    set(&store, 10, APP, code, &[READER]);
    set(&store, 10, READER, code, &[APP]);
    assert!(as_one(&store, 10).is_empty());
    assert_eq!(wanted(&store, 10, APP), Some(code));
    assert_eq!(wanted(&store, 10, READER), Some(code));
    assert!(!says_they_land_as_one(&store));
    assert!(says_they_land_as_one(&founded_as_one().0));
}

#[test]
fn of_block_0_the_answer_is_none_whatever_waits() {
    let store = MockHost::default();
    let read = abi::kernel::Read::Programs(Read::AsOne(0));
    let nothing_to_ask = store.query(env(10, Origin::Root));
    let told = Programs::kernel_read(&nothing_to_ask, read).unwrap();
    assert_eq!(told, abi::encode(&Told::AsOne(Vec::new())));
}

#[test]
fn a_set_lands_at_the_last_of_its_heights_and_each_keeps_its_own() {
    for late in [20, 9] {
        let (store, code) = founded_as_one();
        schedule(&store, late, Change::Set(entry(READER, code))).unwrap();
        together(
            &store,
            2,
            8,
            &[(APP, code, &[READER]), (READER, code, &[APP])],
        );
        assert_eq!(needs(&store, 2).len(), 2, "said of the one that waited too");
        for height in [5, 9, 10]
            .into_iter()
            .filter(|height| *height < late.max(10))
        {
            assert_eq!(wanted(&store, height, APP), None, "{late} {height}");
            assert_eq!(wanted(&store, height, READER), None, "{late} {height}");
            tell(&store, height, all_landed());
        }
        let lands = late.max(10);
        assert_eq!(next_landing(&store, lands), Some(lands));
        assert_eq!(as_one(&store, lands), [names(&[APP, READER])]);
        tell(&store, lands, all_landed());
        let mut heights: Vec<_> = landed(&store, lands)
            .into_iter()
            .map(|landed| (landed.program, landed.height))
            .collect();
        heights.sort();
        assert_eq!(
            heights,
            [(APP.to_owned(), 10), (READER.to_owned(), late)],
            "whoever scheduled one knows it by its own height"
        );
    }
}

#[test]
fn what_needs_a_change_of_a_later_height_waits_for_it() {
    let (store, code) = founded_as_one();
    schedule(&store, 20, Change::Set(entry("boot", code))).unwrap();
    set_at(&store, 2, 10, Change::Set(entry(APP, code)), &["boot"]);
    assert_eq!(wanted(&store, 10, APP), None);
    tell(&store, 10, all_landed());
    assert_eq!(wanted(&store, 20, APP), None);
    assert!(as_one(&store, 20).is_empty());
    tell(&store, 20, all_landed());
    assert_eq!(next_landing(&store, 21), Some(21));
    assert_eq!(wanted(&store, 21, APP), Some(code));
}

#[test]
fn a_later_change_of_a_program_whose_new_code_came_holds_nobody() {
    let (store, blobs) = super::founded_with_blobs();
    upgrading(&store, Version::AsOne as u64);
    let [first, second] = [b"first", b"other"].map(|body| super::readable(&store, &blobs, body));
    schedule(&store, 10, Change::Set(entry("boot", first))).unwrap();
    set(&store, 10, APP, first, &["boot"]);
    let later = Change::Set(entry("boot", second));
    let over = Op::ScheduleAfter {
        scheduled: Scheduled {
            height: 50,
            change: later,
        },
        expected: Some(first),
        after: names(&[APP]),
    };
    Programs::execute(&store.exec(authority(3)), over).unwrap();
    tell(&store, 10, all_landed());
    assert_eq!(needs(&store, 10)[0], (APP.to_owned(), Vec::new()), "met");
    assert_eq!(next_landing(&store, 11), Some(11));
    assert_eq!(wanted(&store, 11, APP), Some(first));
    assert!(as_one(&store, 50).is_empty());
}

#[test]
fn what_was_said_last_of_a_change_that_waits_stands() {
    let (store, code) = founded_as_one();
    schedule(&store, 10, Change::Set(entry("boot", code))).unwrap();
    set(&store, 10, APP, code, &["boot"]);
    set(&store, 10, APP, code, &[]);
    assert_eq!(needs(&store, 2), [(APP.to_owned(), Vec::new())]);
}

#[test]
fn a_need_and_the_turn_of_a_role_that_cross_are_one_turn() {
    let (store, blobs) = super::founded_with_blobs();
    upgrading(&store, Version::AsOne as u64);
    let [old, new] = [b"first", b"other"].map(|body| super::readable(&store, &blobs, body));
    schedule(&store, 9, publish(FIRST_EYES, old, &[EYES])).unwrap();
    tell(&store, 9, all_landed());
    let takes = publish(APP, new, &[EYES]);
    set_at(&store, 10, 14, takes, &[]);
    let gives = Change::Set(entry(FIRST_EYES, new));
    set_at(&store, 10, 12, gives, &[APP]);
    tell(&store, 12, all_landed());
    assert_eq!(runs(&store, 12, FIRST_EYES), Some(old));
    assert_eq!(wanted(&store, 14, FIRST_EYES), Some(new));
    assert_eq!(wanted(&store, 14, APP), Some(new));
    tell(&store, 14, all_landed());
    assert!(to_come(&store, 14).is_empty() && unlanded(&store, 14).is_empty());
}

#[test]
fn a_set_the_kernel_refused_ends_whole_each_with_its_reason() {
    let (store, code) = founded_as_one();
    set(&store, 10, APP, code, &[READER]);
    set(&store, 10, READER, code, &[APP]);
    let with = no("it changes as one with acme/app, which was refused: its data does not move");
    let told = Ask::Landed {
        refused: vec![
            (APP.to_owned(), no("its data does not move")),
            (READER.to_owned(), with.clone()),
        ],
        roles: Vec::new(),
        waits: Vec::new(),
    };
    tell(&store, 10, told);
    let ended = [
        (APP.to_owned(), Why::Refused(no("its data does not move"))),
        (READER.to_owned(), Why::Refused(with)),
    ];
    assert_eq!(why(&store, 10), ended.into());
    assert!(to_come(&store, 10).is_empty() && landed(&store, 10).is_empty());
}

#[test]
fn a_set_ends_with_the_one_that_is_taken_back() {
    let (store, code) = founded_as_one();
    set(&store, 10, APP, code, &[READER]);
    set(&store, 20, READER, code, &[APP]);
    tell(&store, 10, all_landed());
    super::fold_to(&store, 12);
    cancel(&store, 20, READER).unwrap();
    super::fold_to(&store, 13);
    assert_eq!(next_landing(&store, 14), Some(14), "it is told at once");
    assert_eq!(wanted(&store, 14, APP), None);
    tell(&store, 14, all_landed());
    assert_eq!(why(&store, 14)[APP], needed(READER));
    assert!(to_come(&store, 14).is_empty() && landed(&store, 14).is_empty());
}

#[test]
fn a_set_waits_whole_while_the_kernel_has_one_of_it_wait() {
    let (store, code) = founded_as_one();
    set(&store, 10, APP, code, &[READER]);
    set(&store, 10, READER, code, &[APP]);
    let told = Ask::Landed {
        refused: Vec::new(),
        roles: Vec::new(),
        waits: names(&[APP, READER]),
    };
    tell(&store, 10, told);
    assert_eq!(as_one(&store, 11), [names(&[APP, READER])]);
    tell(&store, 11, all_landed());
    assert_eq!(landed(&store, 11).len(), 2);
}

#[test]
fn what_code_requires_makes_no_set_by_itself_and_closes_one_that_was_said() {
    for said in [false, true] {
        let round = Round::by(Version::AsOne);
        let [forge, runner] = ["acme/forge", "acme/runner"];
        let forge_code = round.code(forge, (&[runner], &[]));
        let runner_code = round.code(runner, (&[forge], &[]));
        match said {
            true => set(&round.store, 10, forge, forge_code, &[runner]),
            false => schedule(&round.store, 10, Change::Set(entry(forge, forge_code))).unwrap(),
        }
        schedule(&round.store, 10, Change::Set(entry(runner, runner_code))).unwrap();
        assert_eq!(wanted(&round.store, 10, forge), Some(forge_code));
        assert_eq!(wanted(&round.store, 10, runner), Some(runner_code));
        let sets = said.then(|| names(&[forge, runner]));
        assert_eq!(as_one(&round.store, 10), Vec::from_iter(sets));
    }
}

#[test]
fn the_one_that_takes_on_a_role_goes_first_where_the_kernel_lands_no_two_as_one() {
    for (version, first) in [(Version::Told, true), (Version::AsOne, false)] {
        let (store, code) = founded();
        upgrading(&store, version as u64);
        set_at(&store, 1, 10, publish(APP, code, &[EYES]), &[READER]);
        set(&store, 10, READER, code, &[APP]);
        assert_eq!(wanted(&store, 10, APP), Some(code));
        let beside = wanted(&store, 10, READER);
        assert_eq!(beside, (!first).then_some(code), "{version:?}");
        let sets = match first {
            true => Vec::new(),
            false => vec![names(&[APP, READER])],
        };
        assert_eq!(as_one(&store, 10), sets);
        tell(&store, 10, all_landed());
        tell(&store, 11, all_landed());
        assert_eq!(landed(&store, 11).len(), 2);
    }
}
