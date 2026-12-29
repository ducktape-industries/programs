// A block lands one new code, with what takes its turn with it: the others that came due with it land
// in the blocks after, whichever of them the kernel has wait. None lands before what it stands on.

use ::program::{BlobId, MockHost, Origin};

use super::landed::{
    all_landed, founded_told, landed, next_landing, tell, to_come, unlanded, waiting, wanted,
};
use super::protocols::{BELLS, asking, speaking_in};
use super::since::upgrading;
use super::{View, entry, env, founded_with_blobs, publish, readable, schedule};
use crate::Change;
use crate::rules::SCHEDULE;

const DUE: u64 = 10;
const IDS: [&str; 3] = ["acme/a", "acme/b", "acme/c"];

fn come_due_together() -> (MockHost, BlobId) {
    let (store, code) = founded_told();
    for id in IDS {
        schedule(&store, DUE, Change::Set(entry(id, code))).unwrap();
    }
    (store, code)
}

fn asked_for(store: &MockHost, height: u64) -> [bool; 3] {
    IDS.map(|id| wanted(store, height, id).is_some())
}

#[test]
fn codes_that_come_due_together_land_a_block_each() {
    let (store, _) = come_due_together();
    let asked = [
        [true, false, false],
        [true, true, false],
        [true, true, true],
    ];
    for (height, asked) in (DUE..).zip(asked) {
        assert_eq!(next_landing(&store, height), Some(height));
        assert_eq!(asked_for(&store, height), asked);
        tell(&store, height, all_landed());
        assert_eq!(landed(&store, height).len() as u64, height - DUE + 1);
    }
    assert_eq!(next_landing(&store, DUE + 3), None);
    assert!(to_come(&store, DUE + 2).is_empty() && unlanded(&store, DUE + 2).is_empty());
}

#[test]
fn a_code_the_kernel_has_wait_holds_up_none_of_the_others() {
    let (store, _) = come_due_together();
    tell(&store, DUE, waiting(IDS[0]));
    assert_eq!(next_landing(&store, DUE + 1), Some(DUE + 1));
    assert_eq!(asked_for(&store, DUE + 1), [true, true, false]);
    tell(&store, DUE + 1, waiting(IDS[0]));
    assert_eq!(asked_for(&store, DUE + 2), [true; 3]);
    tell(&store, DUE + 2, waiting(IDS[0]));
    assert_eq!(landed(&store, DUE + 2).len(), 2);
    assert_eq!(
        next_landing(&store, DUE + 3),
        None,
        "nothing new to ask for"
    );
    assert_eq!(to_come(&store, DUE + 2), [(DUE, IDS[0].to_owned())]);
    tell(&store, DUE + 9, all_landed());
    assert_eq!(landed(&store, DUE + 9).len(), 3);
}

#[test]
fn what_brings_no_code_lands_with_the_last_that_does() {
    let (store, code) = come_due_together();
    let drawn = View {
        name: "acme/a-screen".into(),
        view: code,
    };
    schedule(&store, DUE, Change::SetView(drawn)).unwrap();
    for (height, all) in (DUE..).zip([1, 2, 4]) {
        tell(&store, height, all_landed());
        assert_eq!(landed(&store, height).len(), all);
    }
}

const OLD: [u8; 32] = [1; 32];
const NEW: [u8; 32] = [2; 32];
const FILLER: &str = "acme/bells";
const ASKERS: [&str; 2] = ["acme/asker", "acme/later"];

/// A program that is to speak a trait, and two that are to ask it by that.
fn askers_come_due_with_what_they_ask() -> MockHost {
    let (store, blobs) = founded_with_blobs();
    upgrading(&store, abi::version::Version::Told as u64);
    let speaks = |versions: &[[u8; 32]]| {
        let code = speaking_in(&store, &blobs, BELLS, versions);
        publish(FILLER, code, &[BELLS])
    };
    schedule(&store, 5, speaks(&[OLD])).unwrap();
    tell(&store, 5, all_landed());
    schedule(&store, DUE, speaks(&[OLD, NEW])).unwrap();
    let asks = asking(&store, &blobs, BELLS, &[NEW]);
    for asker in ASKERS {
        schedule(&store, DUE, Change::Set(entry(asker, asks))).unwrap();
    }
    store
}

fn offered(store: &MockHost, height: u64) -> Vec<&'static str> {
    let offered = |asker: &&str| wanted(store, height, asker).is_some();
    ASKERS.into_iter().filter(offered).collect()
}

#[test]
fn a_code_that_asks_by_a_trait_comes_after_the_one_that_first_speaks_it() {
    let store = askers_come_due_with_what_they_ask();
    let before = wanted(&store, DUE - 1, FILLER);
    assert_ne!(wanted(&store, DUE, FILLER), before, "it comes first");
    for (height, asks) in (DUE..).zip([&ASKERS[..0], &ASKERS[..1], &ASKERS[..]]) {
        assert_eq!(offered(&store, height), asks);
        tell(&store, height, all_landed());
        assert_eq!(landed(&store, height).len(), 2 + asks.len());
    }
    assert!(to_come(&store, DUE + 2).is_empty() && unlanded(&store, DUE + 2).is_empty());
}

#[test]
fn what_lacks_a_code_the_kernel_has_wait_comes_behind_it() {
    let store = askers_come_due_with_what_they_ask();
    for (height, next) in [(DUE, Some(DUE + 1)), (DUE + 1, None)] {
        assert!(offered(&store, height).is_empty());
        tell(&store, height, waiting(FILLER));
        assert_eq!(next_landing(&store, height + 1), next);
    }
    let signed = DUE + 7;
    tell(&store, signed, all_landed());
    for (height, asks) in (signed + 1..).zip([&ASKERS[..1], &ASKERS[..]]) {
        assert_eq!(next_landing(&store, height), Some(height));
        assert_eq!(offered(&store, height), asks);
        tell(&store, height, all_landed());
        assert_eq!(landed(&store, height).len(), 2 + asks.len());
    }
}

/// Neither may be scheduled alone, so only a build from before that was judged let the two wait.
#[test]
fn codes_that_stand_only_together_land_together_once_no_other_is_left() {
    let (store, blobs) = founded_with_blobs();
    upgrading(&store, abi::version::Version::Told as u64);
    let both = |version: [u8; 32]| {
        let speaks = speaking_in(&store, &blobs, BELLS, &[version]);
        let asks = asking(&store, &blobs, BELLS, &[version]);
        [
            publish(FILLER, speaks, &[BELLS]),
            Change::Set(entry(ASKERS[0], asks)),
        ]
    };
    for change in both(OLD) {
        schedule(&store, 5, change).unwrap();
    }
    tell(&store, 5, all_landed());
    tell(&store, 6, all_landed());
    let alone = readable(&store, &blobs, b"wasm");
    schedule(&store, DUE, Change::Set(entry("acme/z", alone))).unwrap();
    let ctx = store.exec(env(7, Origin::Root));
    for change in both(NEW) {
        SCHEDULE.put(&ctx, &(DUE, change.program().to_owned()), &change);
    }
    tell(&store, DUE, all_landed());
    assert_eq!(landed(&store, DUE).len(), 3);
    assert!(
        wanted(&store, DUE, "acme/z").is_some(),
        "the one that stands"
    );
    assert_eq!(next_landing(&store, DUE + 1), Some(DUE + 1));
    tell(&store, DUE + 1, all_landed());
    assert_eq!(landed(&store, DUE + 1).len(), 5);
    assert!(to_come(&store, DUE + 1).is_empty() && unlanded(&store, DUE + 1).is_empty());
}
