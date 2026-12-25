// A program takes a protocol role once its code names a version of it, and a role's versions only
// grow across a change.

use ::program::crosspond::{SECTION, Spoken, Version};

use super::*;

const ROLE: &str = "crosspond/release";
const FIRST: Version = [1; 32];
const SECOND: Version = [2; 32];
const THIRD: Version = [3; 32];

fn speaking(store: &MockHost, blobs: &MockHost, versions: &[Version]) -> BlobId {
    speaking_in(store, blobs, ROLE, versions)
}

fn speaking_in(store: &MockHost, blobs: &MockHost, role: &str, versions: &[Version]) -> BlobId {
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
fn the_versions_a_program_declares_in_any_role_only_grow() {
    const PLAIN: &str = "later";
    let (store, blobs) = founded_with_blobs();
    let two = speaking_in(&store, &blobs, PLAIN, &[FIRST, SECOND]);
    schedule(&store, 5, publish("o/later", two, &[PLAIN])).unwrap();
    let one = speaking_in(&store, &blobs, PLAIN, &[FIRST]);
    let silent = readable(&store, &blobs, b"wasm");
    for shrunk in [one, silent] {
        let refused = schedule(&store, 6, Change::Set(entry("o/later", shrunk))).unwrap_err();
        assert_eq!(refused.code, code::INVALID_INPUT, "{}", refused.message);
    }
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
