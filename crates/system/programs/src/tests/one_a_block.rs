// A block lands one new code, with what takes its turn with it: the others that came due with it land
// in the blocks after, whichever of them the kernel has wait. None lands before what it stands on.

use ::program::crosspond::{SECTION, Spoken};
use ::program::implements::Asks;
use ::program::requires::{self, Stated};
use ::program::section::MODULE;
use ::program::{BlobId, MockHost, Program as _};

use super::landed::{
    all_landed, founded_told, landed, next_landing, runs, tell, to_come, unlanded, waiting, wanted,
};
use super::protocols::{BELLS, asking, speaking_in};
use super::since::upgrading;
use super::{View, authority, entry, founded_with_blobs, module, publish, readable, schedule};
use crate::{Change, Op, Programs, Step};

pub(super) const DUE: u64 = 10;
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
fn what_comes_behind_another_still_waits_before_the_kernel_tells() {
    let (store, _) = come_due_together();
    let standing = |height| {
        let run = IDS.map(|id| runs(&store, height, id).is_some());
        (run, to_come(&store, height).len())
    };
    let first_alone = ([true, false, false], 2);
    assert_eq!(standing(DUE), first_alone, "its turn, and no other's");
    tell(&store, DUE, all_landed());
    assert_eq!(standing(DUE), first_alone);
    assert_eq!(standing(DUE + 1), first_alone);
    tell(&store, DUE + 1, all_landed());
    assert_eq!(standing(DUE + 1), ([true, true, false], 1));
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

pub(super) const OLD: [u8; 32] = [1; 32];
pub(super) const NEW: [u8; 32] = [2; 32];
pub(super) const FILLER: &str = "acme/bells";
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

const CHIMES: &str = "chimes";
const CHIMES_FILLER: &str = "acme/chimes";

pub(super) fn speaks(
    (store, blobs): &(MockHost, MockHost),
    role: &str,
    version: [u8; 32],
) -> Change {
    let code = speaking_in(store, blobs, role, &[version]);
    publish(&format!("acme/{role}"), code, &[role])
}

pub(super) fn asks(
    (store, blobs): &(MockHost, MockHost),
    name: &str,
    role: &str,
    version: [u8; 32],
) -> Change {
    Change::Set(entry(name, asking(store, blobs, role, &[version])))
}

pub(super) fn coming(
    (store, _): &(MockHost, MockHost),
    running: Vec<Change>,
    changes: Vec<Change>,
    version: abi::version::Version,
) {
    upgrading(store, version as u64);
    for change in running {
        schedule(store, 5, change).unwrap();
    }
    tell(store, 5, all_landed());
    let now = 7;
    let changes = changes.into_iter().map(|change| Step {
        expected: runs(store, now, change.program()),
        change,
        after: Vec::new(),
    });
    let set = Op::ScheduleTogether {
        blocks: DUE - now,
        changes: changes.collect(),
    };
    Programs::execute(&store.exec(authority(now)), set).unwrap();
    let left_out: Vec<String> = abi::decode(&store.borrow().output).unwrap();
    assert_eq!(left_out, Vec::<String>::new());
}

#[test]
fn a_prepared_asker_is_not_due_while_the_new_speaker_it_needs_is_unsigned() {
    let network = founded_with_blobs();
    let (store, _) = &network;
    let asker = ASKERS[0];
    let pair = |version| {
        vec![
            speaks(&network, BELLS, version),
            asks(&network, asker, BELLS, version),
        ]
    };
    let next = pair(NEW);
    let speaker = next[0].code().unwrap();
    let caller = next[1].code().unwrap();
    coming(&network, pair(OLD), next, abi::version::Version::AsOne);
    super::preparations::sign_at(store, 9, super::VALIDATOR, caller).unwrap();
    tell(store, DUE, waiting(FILLER));
    assert_eq!(next_landing(store, DUE + 1), None);
    super::preparations::sign_at(store, DUE + 1, super::VALIDATOR, speaker).unwrap();
    assert_eq!(next_landing(store, DUE + 2), Some(DUE + 2));
    tell(store, DUE + 2, all_landed());
    assert_eq!(runs(store, DUE + 2, asker), Some(caller));
    assert_eq!(runs(store, DUE + 2, FILLER), Some(speaker));
    assert_eq!(next_landing(store, DUE + 3), None);
}

fn left_after_each_block(
    network: &(MockHost, MockHost),
    running: Vec<Change>,
    changes: Vec<Change>,
) -> Vec<Vec<String>> {
    coming(network, running, changes, abi::version::Version::Told);
    let (store, _) = network;
    let mut left = Vec::new();
    let mut height = DUE;
    while next_landing(store, height) == Some(height) {
        tell(store, height, all_landed());
        let still = to_come(store, height).into_iter();
        left.push(still.map(|(_, name)| name).collect());
        height += 1;
    }
    assert!(unlanded(store, height).is_empty());
    left
}

#[test]
fn codes_that_stand_only_together_land_together_and_what_asks_one_of_them_behind_them() {
    let network = founded_with_blobs();
    let [asker, later] = ASKERS;
    let running = vec![
        speaks(&network, BELLS, OLD),
        asks(&network, asker, BELLS, OLD),
    ];
    let alone = readable(&network.0, &network.1, b"wasm");
    let changes = vec![
        asks(&network, later, BELLS, NEW),
        asks(&network, asker, BELLS, NEW),
        speaks(&network, BELLS, NEW),
        Change::Set(entry("acme/z", alone)),
    ];
    let left = left_after_each_block(&network, running, changes);
    assert_eq!(left, [vec![asker, FILLER, later], vec![later], vec![]]);
}

#[test]
fn two_pairs_that_have_nothing_to_do_with_each_other_land_a_block_each() {
    let network = founded_with_blobs();
    let listener = "acme/listener";
    let both = |version| {
        vec![
            speaks(&network, BELLS, version),
            asks(&network, ASKERS[0], BELLS, version),
            speaks(&network, CHIMES, version),
            asks(&network, listener, CHIMES, version),
        ]
    };
    let left = left_after_each_block(&network, both(OLD), both(NEW));
    assert_eq!(left, [vec![CHIMES_FILLER, listener], vec![]]);
}

#[test]
fn what_rests_on_a_pair_through_another_lands_behind_that_one_whatever_its_name() {
    let network = founded_with_blobs();
    let (store, blobs) = &network;
    let first_by_name = "acme/a-caller";
    let between = {
        let spoken: Spoken = vec![(CHIMES.to_owned(), vec![NEW])];
        let asks = vec![Asks {
            of: BELLS.to_owned(),
            versions: vec![NEW],
        }];
        let stated = requires::write(&Stated {
            asks,
            ..Stated::default()
        });
        let mut code = module(SECTION, &abi::encode(&spoken));
        code.extend_from_slice(&module(requires::SECTION, &stated)[MODULE.len()..]);
        publish(CHIMES_FILLER, readable(store, blobs, &code), &[CHIMES])
    };
    let running = vec![
        speaks(&network, BELLS, OLD),
        asks(&network, ASKERS[0], BELLS, OLD),
        speaks(&network, CHIMES, OLD),
    ];
    let changes = vec![
        asks(&network, first_by_name, CHIMES, NEW),
        asks(&network, ASKERS[0], BELLS, NEW),
        speaks(&network, BELLS, NEW),
        between,
    ];
    let left = left_after_each_block(&network, running, changes);
    let behind = [
        vec![first_by_name, CHIMES_FILLER],
        vec![first_by_name],
        vec![],
    ];
    assert_eq!(left, behind);
}
