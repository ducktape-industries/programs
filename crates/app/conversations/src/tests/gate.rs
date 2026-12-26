//! Conversations on a `MockChain` beside the access program and the rooms program: a message is
//! its author's to edit, the resource's program deletes any message in it, and a list the author
//! sets in the access program lets others edit it.
use ::program::{MockChain, Origin, Ownership, Party, code};
use identity_contract::mock::Profiles as _;

use super::rooms::{ROOMS, open_on};
use super::{at, key, open, room};
use crate::{Op, Posting, Principal, message_key};

const ADA: &[u8] = b"ada-key";
const BO: &[u8] = b"bo-key";
const CY: &[u8] = b"cy-key";
const LINK: &str = "https://example.com/post";

fn chain() -> MockChain {
    let mut chain = MockChain::default();
    identity_contract::mock::answer_identity(&chain);
    chain.seat::<crate::Conversations>(crate::PROGRAM);
    chain.seat::<access::Access>("access");
    chain.register(crate::PROGRAM, 900);
    chain.register("access", 901);
    super::rooms::seat(&mut chain);
    for (key, number) in [(ADA, 1), (BO, 2), (CY, 3)] {
        chain.hold(key.to_vec(), number);
    }
    open_on(
        &chain,
        "general",
        open(Posting::Anyone),
        Principal::Account(1),
    );
    chain
}

fn signed(key: &[u8]) -> Origin {
    Origin::Signed(key.to_vec())
}

fn run(chain: &MockChain, origin: Origin, op: &Op) -> Result<(), String> {
    chain
        .submit(origin, crate::PROGRAM, op)
        .map(drop)
        .map_err(|refusal| refusal.code)
}

fn post(chain: &MockChain, key: &[u8], id: &str, text: &str) {
    let op = Op::Post {
        at: at("general", None),
        message_id: id.into(),
        blocks: crate::parse_message(text),
        in_timeline: false,
    };
    run(chain, signed(key), &op).unwrap();
}

fn edit(seq: u64) -> Op {
    Op::Edit {
        resource: room("general"),
        seq,
        blocks: crate::parse_message("changed"),
        base_rev: None,
    }
}

fn delete(seq: u64) -> Op {
    Op::Delete {
        resource: room("general"),
        seq,
    }
}

fn show(seq: u64) -> Op {
    let page = crate::WebPage {
        title: "A post".into(),
        description: None,
        picture: None,
    };
    Op::ShowWebPage {
        resource: room("general"),
        seq,
        address: LINK.into(),
        page: Some(page.into()),
    }
}

fn list(chain: &MockChain, key: &[u8], at: String, list: Ownership) -> Result<(), String> {
    let set = access::Op::Set {
        program: crate::PROGRAM.into(),
        key: at,
        list: Some(list),
    };
    chain
        .submit(signed(key), "access", &set)
        .map(drop)
        .map_err(|refusal| refusal.code)
}

#[test]
fn a_linked_page_is_shown_by_the_messages_author_and_whom_the_author_lets_edit_it() {
    let chain = chain();
    post(&chain, BO, "m1", LINK);
    let unauthorized = Err(code::UNAUTHORIZED.to_owned());
    assert_eq!(run(&chain, signed(CY), &show(1)), unauthorized);
    run(&chain, signed(BO), &show(1)).unwrap();
    let general = message_key(&key("general"), 1);
    let listed = Ownership::Listed(vec![Party::Account(3)]);
    list(&chain, BO, general, listed).unwrap();
    run(&chain, signed(CY), &show(1)).unwrap();
}

#[test]
fn a_message_is_its_authors_and_the_resources_program_deletes_it() {
    let chain = chain();
    post(&chain, BO, "m1", "hello");
    post(&chain, BO, "m2", "hello");
    let unauthorized = Err(code::UNAUTHORIZED.to_owned());
    assert_eq!(run(&chain, signed(CY), &edit(1)), unauthorized);
    assert_eq!(run(&chain, signed(CY), &delete(1)), unauthorized);
    assert_eq!(
        run(&chain, Origin::Program(ROOMS.into()), &edit(1)),
        unauthorized,
        "the resource's program edits no one's words"
    );
    run(&chain, signed(BO), &edit(1)).unwrap();
    run(&chain, Origin::Program(ROOMS.into()), &delete(1)).unwrap();
    list(
        &chain,
        BO,
        message_key(&key("general"), 2),
        Ownership::Listed(vec![Party::Account(3)]),
    )
    .unwrap();
    run(&chain, signed(CY), &edit(2)).unwrap();
}

#[test]
fn whoever_operates_the_network_deletes_any_message_and_edits_none() {
    let chain = chain();
    post(&chain, BO, "m1", "hello");
    chain.operate(3);
    let unauthorized = Err(code::UNAUTHORIZED.to_owned());
    assert_eq!(run(&chain, signed(CY), &edit(1)), unauthorized);
    run(&chain, signed(CY), &delete(1)).unwrap();
}

#[test]
fn a_resource_its_program_does_not_name_takes_no_post() {
    let chain = chain();
    let op = Op::Post {
        at: at("nowhere", None),
        message_id: "m1".into(),
        blocks: crate::parse_message("hello"),
        in_timeline: false,
    };
    assert_eq!(
        run(&chain, signed(BO), &op),
        Err(code::NOT_FOUND.to_owned())
    );
}

#[test]
fn ownership_knows_a_message_by_the_key_it_always_had() {
    assert_eq!(crate::owned_key("m1"), b"message-id/m1\0\0");
}
