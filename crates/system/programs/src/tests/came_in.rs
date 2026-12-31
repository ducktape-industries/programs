// The block that takes in new code of this program: the code before asked the kernel for it, by its own
// rules, so the new one knows of its own change alone that it landed there. What else may have is asked for
// again: what it left out would go back to its older code, and what it took for landed might never come.

use ::program::{BlobId, MockHost, Origin, Program as _};
use abi::version::Version;

use super::landed::{all_landed, landed, next_landing, runs, tell, unlanded, waiting, wanted};
use super::one_a_block::{DUE, FILLER, NEW, OLD, asks, coming, speaks};
use super::preparations::{sign_at, signers};
use super::protocols::{BELLS, FIRST, asking, speaking_in};
use super::since::upgrading;
use super::{VALIDATOR, View, entry, env, founded_with_blobs, publish, readable, schedule};
use crate::rules::SCHEDULE;
use crate::turns::say;
use crate::{Change, PROGRAM, Programs};

fn comes_in(
    store: &MockHost,
    blobs: &MockHost,
    height: u64,
    from: impl Fn(&MockHost, &MockHost) -> BlobId,
) {
    let ctx = store.exec(env(height, Origin::Root));
    let from = from(store, blobs);
    Programs::upgraded(::program::Upgrade::new(ctx, from)).unwrap();
}

// A network on which this program's own change is due at 10 with one of nobody's and one that comes after it,
// while its new code asks a role by a trait that nobody there speaks.
fn brought_in_beside_two(
    from: impl Fn(&MockHost, &MockHost) -> BlobId,
) -> (MockHost, BlobId, BlobId) {
    let (store, blobs) = founded_with_blobs();
    upgrading(&store, abi::version::Version::AsOne as u64);
    let silent = readable(&store, &blobs, b"wasm");
    schedule(&store, 9, publish("o/bells", silent, &[BELLS])).unwrap();
    tell(&store, 9, all_landed());
    let ctx = store.exec(env(9, Origin::Root));
    let this = asking(&store, &blobs, BELLS, &[FIRST]);
    let brings_this = Change::Set(entry(PROGRAM, this));
    SCHEDULE.put(&ctx, &(10, PROGRAM.into()), &brings_this);
    for (name, after) in [("a/beside", vec![]), ("o/after", vec![PROGRAM.into()])] {
        schedule(&store, 10, Change::Set(entry(name, silent))).unwrap();
        say(&ctx, &(10, name.into()), after).unwrap();
    }
    comes_in(&store, &blobs, 10, from);
    (store, this, silent)
}

fn one_a_block(store: &MockHost, blobs: &MockHost) -> BlobId {
    readable(store, blobs, &::program::interface_code::<Programs>())
}

fn all_at_once(store: &MockHost, blobs: &MockHost) -> BlobId {
    readable(store, blobs, b"wasm")
}

fn unreadable(_: &MockHost, _: &MockHost) -> BlobId {
    BlobId::Sha256([9; 32])
}

const ALL_THREE: [&str; 3] = [PROGRAM, "a/beside", "o/after"];

#[test]
fn the_change_that_brought_this_code_has_landed_whatever_the_rules_of_this_code_say_of_it() {
    let (store, this, silent) = brought_in_beside_two(one_a_block);
    tell(&store, 10, all_landed());
    let run = |height| ALL_THREE.map(|id| runs(&store, height, id));
    assert_eq!(
        run(10),
        [Some(this), None, None],
        "the kernel took in that one"
    );
    for height in [11, 12] {
        assert_eq!(next_landing(&store, height), Some(height));
        tell(&store, height, all_landed());
    }
    assert_eq!(run(12), [Some(this), Some(silent), Some(silent)]);
    assert!(unlanded(&store, 12).is_empty());
    assert_eq!(next_landing(&store, 13), None);
}

#[test]
fn what_an_older_code_had_land_in_one_block_with_this_one_goes_back_to_no_code_before() {
    for from in [all_at_once, unreadable] {
        let (store, this, silent) = brought_in_beside_two(from);
        tell(&store, 10, all_landed());
        let run = |height| ALL_THREE.map(|id| runs(&store, height, id));
        assert_eq!(run(10), [Some(this), None, None]);
        assert_eq!(next_landing(&store, 11), Some(11));
        assert_eq!(wanted(&store, 11, "a/beside"), Some(silent));
        tell(&store, 11, all_landed());
        assert_eq!(run(11), [Some(this), Some(silent), Some(silent)]);
        assert!(unlanded(&store, 11).is_empty());
    }
}

#[test]
fn a_word_of_the_block_that_brought_this_code_which_was_not_heard_is_made_up_for_by_the_next() {
    let run = |store: &MockHost| ALL_THREE.map(|id| runs(store, 11, id));
    let (store, this, _) = brought_in_beside_two(one_a_block);
    assert_eq!(next_landing(&store, 11), Some(11));
    tell(&store, 11, all_landed());
    assert_eq!(run(&store), [Some(this), None, None]);
    let (store, this, silent) = brought_in_beside_two(all_at_once);
    tell(&store, 11, all_landed());
    assert_eq!(run(&store), [Some(this), None, None]);
    assert_eq!(wanted(&store, 12, "a/beside"), Some(silent));
}

#[test]
fn what_stands_only_together_with_this_one_is_asked_for_again() {
    let network = founded_with_blobs();
    let (store, blobs) = &network;
    let both = |version| {
        vec![
            speaks(&network, BELLS, version),
            asks(&network, PROGRAM, BELLS, version),
        ]
    };
    let mut changes = both(NEW);
    let new = [0, 1].map(|one: usize| changes[one].code());
    let alone = readable(store, blobs, b"wasm");
    changes.push(Change::Set(entry("acme/a", alone)));
    coming(&network, both(OLD), changes, Version::AsOne);
    comes_in(store, blobs, DUE, one_a_block);
    tell(store, DUE, all_landed());
    let run = |height, id| runs(store, height, id);
    assert_eq!(run(DUE, PROGRAM), new[1]);
    assert_eq!(run(DUE, "acme/a"), None);
    assert_eq!(next_landing(store, DUE + 1), Some(DUE + 1));
    assert_eq!(wanted(store, DUE + 1, FILLER), new[0]);
    tell(store, DUE + 1, all_landed());
    assert_eq!(run(DUE + 1, FILLER), new[0]);
    assert_eq!(run(DUE + 1, "acme/a"), Some(alone));
}

#[test]
fn what_the_code_before_never_asked_for_waits_on_with_its_signatures() {
    let (store, blobs) = founded_with_blobs();
    upgrading(&store, Version::AsOne as u64);
    let silent = readable(&store, &blobs, b"wasm");
    schedule(&store, 9, publish("o/bells", silent, &[BELLS])).unwrap();
    tell(&store, 9, all_landed());
    let this = asking(&store, &blobs, BELLS, &[FIRST]);
    let speaks = speaking_in(&store, &blobs, BELLS, &[FIRST]);
    let ctx = store.exec(env(9, Origin::Root));
    let brings_this = Change::Set(entry(PROGRAM, this));
    SCHEDULE.put(&ctx, &(10, PROGRAM.into()), &brings_this);
    schedule(&store, 10, publish("o/bells", speaks, &[BELLS])).unwrap();
    sign_at(&store, 9, VALIDATOR, speaks).unwrap();
    comes_in(&store, &blobs, 10, one_a_block);
    tell(&store, 10, all_landed());
    let bells = |height| runs(&store, height, "o/bells");
    assert_eq!(
        [runs(&store, 10, PROGRAM), bells(10)],
        [Some(this), Some(silent)]
    );
    assert_eq!(signers(&store, &[speaks]), [Some(vec![VALIDATOR])]);
    assert_eq!(wanted(&store, 11, "o/bells"), Some(speaks));
    tell(&store, 11, waiting("o/bells"));
    assert_eq!(bells(11), Some(silent));
    tell(&store, 12, all_landed());
    assert_eq!(bells(12), Some(speaks));
}

#[test]
fn the_one_whose_turn_was_new_is_asked_for_again_where_this_one_had_waited() {
    let network = founded_with_blobs();
    let (store, blobs) = &network;
    let code = readable(store, blobs, b"wasm");
    let changes = [PROGRAM, "x/beside", "a/after"].map(|id| Change::Set(entry(id, code)));
    coming(&network, Vec::new(), changes.into(), Version::AsOne);
    let ctx = store.exec(env(DUE - 1, Origin::Root));
    say(&ctx, &(DUE, "a/after".into()), vec![PROGRAM.into()]).unwrap();
    tell(store, DUE, waiting(PROGRAM));
    assert_ne!(runs(store, DUE, PROGRAM), Some(code));
    comes_in(store, blobs, DUE + 1, one_a_block);
    tell(store, DUE + 1, all_landed());
    let run = [PROGRAM, "x/beside", "a/after"].map(|id| runs(store, DUE + 1, id));
    assert_eq!(run, [Some(code), None, None]);
    assert_eq!(wanted(store, DUE + 2, "x/beside"), Some(code));
}

#[test]
fn what_brings_no_code_is_asked_for_again_where_this_one_was_the_last_code() {
    let network = founded_with_blobs();
    let (store, blobs) = &network;
    let code = readable(store, blobs, b"wasm");
    let screen = View {
        name: "acme/a-screen".into(),
        view: code,
    };
    let changes = vec![Change::Set(entry(PROGRAM, code)), Change::SetView(screen)];
    coming(&network, Vec::new(), changes, Version::AsOne);
    comes_in(store, blobs, DUE, one_a_block);
    tell(store, DUE, all_landed());
    assert_eq!(landed(store, DUE).len(), 1);
    assert_eq!(next_landing(store, DUE + 1), Some(DUE + 1));
    tell(store, DUE + 1, all_landed());
    assert_eq!(landed(store, DUE + 1).len(), 2);
    assert_eq!(next_landing(store, DUE + 2), None);
}
