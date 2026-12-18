// A protocol role's versions, as its program's code names them, only grow across a change.

use ::program::HashKind;
use ::program::crosspond::{SECTION, Spoken, Version};
use ::program::section::{CUSTOM, MODULE};

use super::*;

const ROLE: &str = "crosspond/release";
const FIRST: Version = [1; 32];
const SECOND: Version = [2; 32];
const THIRD: Version = [3; 32];

fn leb(mut n: usize) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        let byte = (n & 0x7f) as u8;
        n >>= 7;
        if n == 0 {
            out.push(byte);
            return out;
        }
        out.push(byte | 0x80);
    }
}

fn module(spoken: &Spoken) -> Vec<u8> {
    let payload = abi::encode(spoken);
    let mut body = leb(SECTION.len());
    body.extend(SECTION.as_bytes());
    body.extend(payload);
    let mut out = MODULE.to_vec();
    out.extend([1, 1, 0]);
    out.push(CUSTOM);
    out.extend(leb(body.len()));
    out.extend(body);
    out
}

fn speaking(store: &MockHost, blobs: &MockHost, versions: &[Version]) -> BlobId {
    let code = module(&vec![(ROLE.to_owned(), versions.to_vec())]);
    let id = held(blobs, CODE_KIND, &code);
    let ctx = store.exec(env(1, Origin::Root));
    let kept = ctx.blob_put(HashKind::Sha256, CODE_KIND, code).unwrap();
    assert_eq!(kept, id);
    id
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
