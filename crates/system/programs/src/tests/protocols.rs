// A program takes a protocol role once its code names a version of it, and a protocol role's versions
// only grow across a change. A program that asks a role by a trait runs beside one that speaks it.

use ::program::crosspond::{SECTION, Spoken, Version};
use ::program::implements::Asks;
use ::program::requires::{self, Stated};

use super::*;
use crate::rules::SCHEDULE;

const ROLE: &str = "crosspond/release";
pub(super) const FIRST: Version = [1; 32];
const SECOND: Version = [2; 32];
const THIRD: Version = [3; 32];

fn speaking(store: &MockHost, blobs: &MockHost, versions: &[Version]) -> BlobId {
    speaking_in(store, blobs, ROLE, versions)
}

pub(super) fn speaking_in(
    store: &MockHost,
    blobs: &MockHost,
    role: &str,
    versions: &[Version],
) -> BlobId {
    let code = module(
        SECTION,
        &abi::encode::<Spoken>(&vec![(role.to_owned(), versions.to_vec())]),
    );
    readable(store, blobs, &code)
}

#[test]
fn a_program_takes_a_protocol_role_only_once_it_implements_the_protocol() {
    let (store, blobs) = founded_with_blobs();
    let silent = readable(&store, &blobs, b"wasm");
    let another = speaking_in(&store, &blobs, "crosspond/messaging", &[FIRST]);
    for code in [silent, another] {
        let refused = schedule(&store, 5, publish("o/release", code, &[ROLE])).unwrap_err();
        assert_eq!(refused.code, code::INVALID_INPUT);
        assert!(
            refused.message.contains("implements none"),
            "{}",
            refused.message
        );
    }
    schedule(&store, 5, publish("o/release", silent, &["release"])).unwrap();
    let implements = speaking(&store, &blobs, &[FIRST]);
    schedule(&store, 6, publish("o/release", implements, &[ROLE])).unwrap();
}

#[test]
fn a_program_seated_before_it_implemented_its_protocol_is_still_updated_but_seats_no_other() {
    let store = MockHost::default();
    let mut seated = genesis(
        vec![entry("o/release", BlobId::Sha256([1; 32]))],
        vec![],
        vec![],
    );
    seated.roles = MockHost::roles_with(ROLE, "o/release");
    crate::rules::init(&store.exec(env(0, Origin::Root)), seated).unwrap();
    let blobs = blobs_role(&store);
    fold_to(&store, 1);
    let silent = readable(&store, &blobs, b"wasm");
    schedule(&store, 5, Change::Set(entry("o/release", silent))).unwrap();
    let another = readable(&store, &blobs, b"another");
    let refused = schedule(&store, 6, publish("o/release-b", another, &[ROLE])).unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT, "{}", refused.message);
    let implements = speaking(&store, &blobs, &[FIRST]);
    schedule(&store, 6, Change::Set(entry("o/release", implements))).unwrap();
}

#[test]
fn a_protocol_roles_versions_only_grow_whichever_program_fills_it() {
    let (store, blobs) = founded_with_blobs();
    let one = speaking(&store, &blobs, &[FIRST]);
    schedule(&store, 5, publish("o/release", one, &[ROLE])).unwrap();
    let grown = speaking(&store, &blobs, &[FIRST, SECOND]);
    schedule(&store, 6, Change::Set(entry("o/release", grown))).unwrap();
    for shrunk in [&[SECOND][..], &[], &[SECOND, FIRST]] {
        let code = speaking(&store, &blobs, shrunk);
        let refused = schedule(&store, 7, Change::Set(entry("o/release", code))).unwrap_err();
        assert_eq!(refused.code, code::INVALID_INPUT, "{}", refused.message);
    }
    let elsewhere = speaking(&store, &blobs, &[THIRD]);
    let moved = schedule(&store, 7, publish("o/release-b", elsewhere, &[ROLE])).unwrap_err();
    assert_eq!(moved.code, code::INVALID_INPUT, "{}", moved.message);
    let longer = speaking(&store, &blobs, &[FIRST, SECOND, THIRD]);
    schedule(&store, 7, Change::Set(entry("o/release", longer))).unwrap();
}

#[test]
fn a_role_is_a_name_or_a_namespaced_name() {
    let (store, blobs) = founded_with_blobs();
    let code = speaking(&store, &blobs, &[FIRST]);
    schedule(&store, 5, publish("o/release", code, &[ROLE])).unwrap();
    assert_eq!(roles(&store, 5).get(ROLE), Some(&"o/release".to_owned()));
    for unnamed in ["crosspond/", "crosspond/a/b", "Crosspond/release"] {
        let refused = schedule(&store, 6, publish("o/other", code, &[unnamed])).unwrap_err();
        assert_eq!(refused.code, code::INVALID_INPUT, "{unnamed}");
    }
}

pub(super) fn asking(
    store: &MockHost,
    blobs: &MockHost,
    role: &str,
    versions: &[Version],
) -> BlobId {
    let stated = Stated {
        asks: vec![Asks {
            of: role.to_owned(),
            versions: versions.to_vec(),
        }],
        ..Stated::default()
    };
    let code = module(requires::SECTION, &requires::write(&stated));
    readable(store, blobs, &code)
}

pub(super) const BELLS: &str = "bells";

#[test]
fn a_program_asks_a_role_by_a_trait_once_the_program_that_fills_it_implements_it() {
    let (store, blobs) = founded_with_blobs();
    let silent = readable(&store, &blobs, b"wasm");
    schedule(&store, 5, publish("o/bells", silent, &[BELLS])).unwrap();
    let asks = asking(&store, &blobs, BELLS, &[FIRST]);
    let refused = schedule(&store, 6, publish("o/task", asks, &[])).unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT);
    assert!(
        refused.message.contains("o/bells implements it first"),
        "{}",
        refused.message
    );
    let implements = speaking_in(&store, &blobs, BELLS, &[FIRST]);
    schedule(&store, 6, Change::Set(entry("o/bells", implements))).unwrap();
    schedule(&store, 7, publish("o/task", asks, &[])).unwrap();
}

#[test]
fn an_asker_built_with_a_later_version_is_taken_where_an_earlier_one_is_spoken() {
    let (store, blobs) = founded_with_blobs();
    let first = speaking_in(&store, &blobs, BELLS, &[FIRST]);
    schedule(&store, 5, publish("o/bells", first, &[BELLS])).unwrap();
    let later = asking(&store, &blobs, BELLS, &[FIRST, SECOND]);
    schedule(&store, 6, publish("o/task", later, &[])).unwrap();
    let unlike = asking(&store, &blobs, BELLS, &[THIRD]);
    let refused = schedule(&store, 7, publish("o/other", unlike, &[])).unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT, "{}", refused.message);
}

#[test]
fn an_empty_role_refuses_no_asker_and_is_then_filled_only_by_a_program_they_can_ask() {
    let (store, blobs) = founded_with_blobs();
    let asks = asking(&store, &blobs, BELLS, &[FIRST]);
    schedule(&store, 5, publish("o/task", asks, &[])).unwrap();
    let silent = readable(&store, &blobs, b"wasm");
    let refused = schedule(&store, 6, publish("o/bells", silent, &[BELLS])).unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT, "{}", refused.message);
    let implements = speaking_in(&store, &blobs, BELLS, &[FIRST]);
    schedule(&store, 6, publish("o/bells", implements, &[BELLS])).unwrap();
}

#[test]
fn a_program_goes_back_to_code_without_a_trait_only_while_nobody_asks_it_by_that() {
    let (store, blobs) = founded_with_blobs();
    let silent = readable(&store, &blobs, b"wasm");
    let implements = speaking_in(&store, &blobs, BELLS, &[FIRST]);
    schedule(&store, 5, publish("o/bells", implements, &[BELLS])).unwrap();
    schedule(&store, 6, Change::Set(entry("o/bells", silent))).unwrap();
    schedule(&store, 7, Change::Set(entry("o/bells", implements))).unwrap();
    let asks = asking(&store, &blobs, BELLS, &[FIRST]);
    schedule(&store, 8, publish("o/task", asks, &[])).unwrap();
    let refused = schedule(&store, 9, Change::Set(entry("o/bells", silent))).unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT);
    assert!(
        refused.message.contains("o/task asks bells by a trait"),
        "{}",
        refused.message
    );
    let another = schedule(&store, 9, publish("o/chimes", silent, &[BELLS])).unwrap_err();
    assert_eq!(another.code, code::INVALID_INPUT, "{}", another.message);
    schedule(&store, 9, Change::Set(entry("o/task", silent))).unwrap();
    schedule(&store, 10, Change::Set(entry("o/bells", silent))).unwrap();
}

#[test]
fn what_an_older_build_let_wait_is_judged_by_the_rules_of_the_one_that_comes() {
    let (store, blobs) = founded_with_blobs();
    let silent = readable(&store, &blobs, b"wasm");
    schedule(&store, 5, publish("o/bells", silent, &[BELLS])).unwrap();
    fold_to(&store, 5);
    schedule(&store, 9, publish("o/plain", silent, &[])).unwrap();
    let asks = asking(&store, &blobs, BELLS, &[FIRST]);
    let ctx = store.exec(env(6, Origin::Root));
    for (height, name) in [(6, "o/due"), (9, "o/task")] {
        SCHEDULE.put(&ctx, &(height, name.into()), &publish(name, asks, &[]));
    }
    super::preparations::seat_validators(&store, &[VALIDATOR]);
    Programs::upgraded(::program::Upgrade::new(ctx, silent)).unwrap();

    let ended = super::landed::unlanded(&store, 6);
    let [ended] = &ended[..] else {
        panic!("{ended:?}")
    };
    assert_eq!((ended.height, ended.program.as_str()), (9, "o/task"));
    let why = format!("{:?}", ended.why);
    assert!(why.contains("o/bells implements it first"), "{why}");
    let ctx = store.query(env(6, Origin::Root));
    let waits = SCHEDULE.all(&ctx).unwrap().into_iter();
    let waits: Vec<_> = waits.map(|(key, _)| key).collect();
    let kept = [(6, "o/due".to_owned()), (9, "o/plain".to_owned())];
    assert_eq!(waits, kept, "one of this block is the kernel's to land");
}
