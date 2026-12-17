//! chat beside conversations on one chain: a room chat opens takes posts in conversations as chat
//! says, a join lands its joined line as the joiner's notice, and a post seats its author.
use ::program::{MockChain, Origin};
use conversations::{Address, Resource};

use super::BO;
use crate::{Op, PostPolicy, Query, Reply};

const KEYS: [(&[u8], u64); 3] = [(b"ada", 1), (b"bo", 2), (b"cy", 3)];

fn signed(key: &[u8]) -> Origin {
    Origin::Signed(key.to_vec())
}

fn chain() -> MockChain {
    let mut chain = MockChain::default();
    identity_contract::mock::answer_identity(&chain);
    chain.seat::<crate::Chat>(crate::PROGRAM);
    chain.seat::<conversations::Conversations>(conversations::PROGRAM);
    chain.seat::<access::Access>("access");
    chain.register("access", 907);
    chain.register(crate::PROGRAM, 906);
    chain.register(conversations::PROGRAM, 905);
    for (key, account) in KEYS {
        chain.hold(key, account);
    }
    chain
        .submit(signed(b"ada"), crate::PROGRAM, &Op::Discuss)
        .unwrap();
    chain
}

fn open(chain: &MockChain, post_policy: PostPolicy) {
    let create = Op::CreateChannel {
        channel_id: "general".into(),
        name: "general".into(),
        post_policy,
    };
    chain
        .submit(signed(b"ada"), crate::PROGRAM, &create)
        .unwrap();
}

fn general() -> Address {
    Address::of(Resource::new(
        crate::PROGRAM,
        crate::discussed::ROOM,
        "general",
    ))
}

fn post(id: &str) -> conversations::Op {
    conversations::Op::PostText {
        at: general(),
        message_id: id.into(),
        text: "hello".into(),
    }
}

fn roots(chain: &MockChain) -> Vec<conversations::MsgRow> {
    let asked = conversations::Query::Roots {
        at: general(),
        viewer: Vec::new(),
        page: crate::PageRequest::every(),
    };
    match chain.query(conversations::PROGRAM, &asked).unwrap() {
        conversations::Reply::Roots(page) => page.items,
        other => panic!("roots answers a page: {other:?}"),
    }
}

#[test]
fn a_members_only_room_takes_posts_from_its_members_alone() {
    let chain = chain();
    open(&chain, PostPolicy::MembersOnly);
    assert!(
        chain
            .submit(signed(b"bo"), conversations::PROGRAM, &post("bo-1"))
            .is_err()
    );
    let seat = Op::SetMembership {
        channel_id: "general".into(),
        principal: BO,
        member: true,
    };
    chain.submit(signed(b"ada"), crate::PROGRAM, &seat).unwrap();
    chain
        .submit(signed(b"bo"), conversations::PROGRAM, &post("bo-2"))
        .unwrap();
    let authors: Vec<_> = roots(&chain).into_iter().map(|row| row.author).collect();
    assert!(authors.contains(&BO));
}

#[test]
fn a_join_lands_its_line_and_a_post_seats_its_author() {
    let chain = chain();
    open(&chain, PostPolicy::Open);
    let join = Op::Join {
        channel_id: "general".into(),
        joined: true,
    };
    chain.submit(signed(b"bo"), crate::PROGRAM, &join).unwrap();
    let line = roots(&chain)
        .into_iter()
        .find(|row| row.author == BO)
        .unwrap();
    assert_eq!(
        crate::joined_by(crate::PROGRAM, &line.message_id, &line.blocks),
        Some(None)
    );
    chain
        .submit(signed(b"cy"), conversations::PROGRAM, &post("cy-1"))
        .unwrap();
    let seated = Query::Seated {
        principal: super::CY,
        channel_ids: vec!["general".into()],
    };
    let reply: Reply = chain.query(crate::PROGRAM, &seated).unwrap();
    assert_eq!(reply, Reply::Seated(vec!["general".into()]));
}
