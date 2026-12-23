// A protocol role's versions, as its program's code names them, only grow across a change.

use ::program::crosspond::{SECTION, Spoken, Version};

use super::*;

const ROLE: &str = "crosspond/release";
const FIRST: Version = [1; 32];
const SECOND: Version = [2; 32];
const THIRD: Version = [3; 32];

fn speaking(store: &MockHost, blobs: &MockHost, versions: &[Version]) -> BlobId {
    let code = module(
        SECTION,
        &abi::encode::<Spoken>(&vec![(ROLE.to_owned(), versions.to_vec())]),
    );
    readable(store, blobs, &code)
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
    let (store, code) = founded();
    schedule(&store, 5, publish("o/release", code, &[ROLE])).unwrap();
    assert_eq!(roles(&store, 5).get(ROLE), Some(&"o/release".to_owned()));
    for unnamed in ["crosspond/", "crosspond/a/b", "Crosspond/release"] {
        let refused = schedule(&store, 6, publish("o/other", code, &[unnamed])).unwrap_err();
        assert_eq!(refused.code, code::INVALID_INPUT, "{unnamed}");
    }
}
