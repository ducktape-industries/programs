//! Custom emoji: anyone adds a name once, only its adder removes it, a name is spelled from
//! a-z, 0-9, _ and -, and chat holds each picture while its emoji stands.
use ::program::{BlobId, HashKind, MockChain, MockHost, Origin, code};

use crate::{Emoji, Op, PageRequest, Principal, Query, Reply};

const ADA: &[u8] = b"ada-key";
const BO: &[u8] = b"bo-key";

fn chain() -> MockChain {
    let mut chain = MockChain::default();
    chain.seat::<crate::Chat>(crate::PROGRAM);
    chain.seat::<access::Access>("access");
    chain.seat::<ownership::Ownership>(ownership::PROGRAM);
    chain.register(crate::PROGRAM, 900);
    for (key, number) in [(ADA, 1), (BO, 2)] {
        chain.hold(key.to_vec(), number);
    }
    chain
}

fn picture(chain: &MockChain, bytes: &[u8]) -> BlobId {
    chain
        .host(crate::PROGRAM)
        .exec(MockHost::env("upload"))
        .blob_put(HashKind::Sha256, "emoji", bytes)
        .unwrap()
}

fn run(chain: &MockChain, key: &[u8], op: Op) -> Result<(), String> {
    chain
        .submit(Origin::Signed(key.to_vec()), crate::PROGRAM, &op)
        .map(drop)
        .map_err(|refusal| refusal.code)
}

fn add(name: &str, image: BlobId) -> Op {
    Op::AddEmoji {
        name: name.into(),
        image,
    }
}

fn remove(name: &str) -> Op {
    Op::RemoveEmoji { name: name.into() }
}

fn emojis(chain: &MockChain) -> Vec<Emoji> {
    let page = PageRequest {
        after: None,
        limit: None,
    };
    let query = Query::Emojis { page };
    let Reply::Emojis(page) = chain.query(crate::PROGRAM, &query).unwrap() else {
        panic!("Emojis answers emojis");
    };
    page.items
}

#[test]
fn anyone_adds_a_name_once_and_only_its_adder_removes_it() {
    let chain = chain();
    let party = picture(&chain, b"party");
    assert_eq!(run(&chain, ADA, add("partyduck", party)), Ok(()));
    assert_eq!(
        run(&chain, BO, add("partyduck", party)),
        Err(code::ALREADY_EXISTS.to_string())
    );
    assert_eq!(
        run(&chain, BO, remove("partyduck")),
        Err(code::UNAUTHORIZED.to_string())
    );
    let listed = emojis(&chain);
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].name, "partyduck");
    assert_eq!(listed[0].image, party);
    assert_eq!(listed[0].added_by, Principal::Account(1));
    assert_eq!(run(&chain, ADA, remove("partyduck")), Ok(()));
    assert!(emojis(&chain).is_empty());
    assert_eq!(
        run(&chain, BO, remove("partyduck")),
        Err(code::NOT_FOUND.to_string())
    );
}

#[test]
fn a_removed_name_is_free_for_anyone_to_add_again() {
    let chain = chain();
    let party = picture(&chain, b"party");
    run(&chain, ADA, add("partyduck", party)).unwrap();
    run(&chain, ADA, remove("partyduck")).unwrap();
    assert_eq!(run(&chain, BO, add("partyduck", party)), Ok(()));
    assert_eq!(
        run(&chain, ADA, remove("partyduck")),
        Err(code::UNAUTHORIZED.to_string())
    );
    assert_eq!(run(&chain, BO, remove("partyduck")), Ok(()));
}

#[test]
fn a_name_is_lowercase_letters_digits_underscore_and_dash() {
    let chain = chain();
    let party = picture(&chain, b"party");
    for name in ["", "Party", "party duck", ":party:", "pärty", "a/b"] {
        assert_eq!(
            run(&chain, ADA, add(name, party)),
            Err(code::INVALID_INPUT.to_string()),
            "{name:?}"
        );
    }
    assert_eq!(run(&chain, ADA, add("party_duck-2", party)), Ok(()));
}

#[test]
fn chat_holds_the_picture_while_its_emoji_stands() {
    let chain = chain();
    let nowhere = BlobId::Sha256([9; 32]);
    assert_eq!(
        run(&chain, ADA, add("nowhere", nowhere)),
        Err(code::NOT_FOUND.to_string())
    );
    let party = picture(&chain, b"party");
    run(&chain, ADA, add("partyduck", party)).unwrap();
    run(&chain, ADA, add("partyduck2", party)).unwrap();
    let host = chain.host(crate::PROGRAM);
    host.exec(MockHost::env("upload")).blob_release(party);
    assert!(host.borrow().blobs.contains_key(&party));
    run(&chain, ADA, remove("partyduck")).unwrap();
    assert!(
        host.borrow().blobs.contains_key(&party),
        "partyduck2 holds it"
    );
    run(&chain, ADA, remove("partyduck2")).unwrap();
    assert!(!host.borrow().blobs.contains_key(&party));
}
