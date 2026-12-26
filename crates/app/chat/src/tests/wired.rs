//! chat beside conversations on one chain: a room chat opens takes posts in conversations as chat
//! says, a join lands its joined line as the joiner's notice, a post seats its author, and a
//! sealed room stays its members'.
use std::rc::Rc;

use ::program::{AccountNumber, Book, Error, IdentityAnswers, MockChain, Origin, ProgramId, code};
use conversations::{Address, Resource};
use mls_groups::testing::{Handset, Shared};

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
    chain.seat::<scheduler::Scheduler>(scheduler::PROGRAM);
    chain.seat::<access::Access>("access");
    chain.register("access", 907);
    chain.register(crate::PROGRAM, 906);
    chain.register(conversations::PROGRAM, 905);
    for (key, account) in KEYS {
        chain.hold(key, account);
    }
    chain.init(crate::PROGRAM, &()).unwrap();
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

#[test]
fn a_member_seated_again_in_the_block_that_unseated_them_is_seated() {
    let chain = chain();
    open(&chain, PostPolicy::Open);
    for member in [true, false, true] {
        let seat = Op::SetMembership {
            channel_id: "general".into(),
            principal: BO,
            member,
        };
        chain.submit(signed(b"ada"), crate::PROGRAM, &seat).unwrap();
    }
    let seated = Query::Seated {
        principal: BO,
        channel_ids: vec!["general".into()],
    };
    let reply: Reply = chain.query(crate::PROGRAM, &seated).unwrap();
    assert_eq!(reply, Reply::Seated(vec!["general".into()]));
    let lines = roots(&chain).into_iter().filter(|row| row.author == BO);
    assert_eq!(lines.count(), 1);
}

struct WithDevices {
    registry: Shared,
    accounts: Rc<dyn IdentityAnswers>,
}

impl IdentityAnswers for WithDevices {
    fn answer(
        &self,
        book: &Book,
        crosspond: Option<&ProgramId>,
        request: &[u8],
    ) -> Result<Vec<u8>, Error> {
        match mls_groups::testing::identity_answer(&self.registry.borrow(), request) {
            Some(answer) => Ok(answer),
            None => self.accounts.answer(book, crosspond, request),
        }
    }
}

fn sealed(chain: &MockChain) -> Handset {
    let registry = Shared::default();
    chain.answer_identity_with(Rc::new(WithDevices {
        registry: registry.clone(),
        accounts: chain.identity_answers().unwrap(),
    }));
    let group_id = |room: &str| crate::group_id(b"net", room);
    let mut ada = mls_groups::testing::handset(
        &registry,
        crate::PROGRAM,
        b"net",
        group_id,
        1,
        b"ada".to_vec(),
    );
    let seal = conversations::Op::SealGroup {
        resource: general().resource,
    };
    chain
        .submit(signed(b"ada"), conversations::PROGRAM, &seal)
        .unwrap();
    ada.found("general");
    ada
}

fn posting(chain: &MockChain, post_policy: PostPolicy) -> Result<(), String> {
    let set = Op::SetPostPolicy {
        channel_id: "general".into(),
        post_policy,
    };
    let sent = chain.submit(signed(b"ada"), crate::PROGRAM, &set);
    sent.map(drop).map_err(|refusal| refusal.code)
}

fn archived(chain: &MockChain, archived: bool) {
    let set = Op::SetChannelArchived {
        channel_id: "general".into(),
        archived,
    };
    chain.submit(signed(b"ada"), crate::PROGRAM, &set).unwrap();
}

fn members_only(chain: &MockChain) -> bool {
    let asked = Query::Channel {
        channel_id: "general".into(),
    };
    match chain.query(crate::PROGRAM, &asked).unwrap() {
        Reply::Channel(Some(info)) => info.channel.members_only(),
        other => panic!("general is a room: {other:?}"),
    }
}

#[test]
fn a_sealed_room_stays_members_only_archived_or_not_and_goes_on_taking_posts() {
    let chain = chain();
    open(&chain, PostPolicy::MembersOnly);
    posting(&chain, PostPolicy::Open).unwrap();
    posting(&chain, PostPolicy::MembersOnly).unwrap();
    let mut ada = sealed(&chain);

    let refused = Err(code::WRONG_STATE.to_owned());
    assert_eq!(posting(&chain, PostPolicy::Open), refused);
    assert!(members_only(&chain));
    archived(&chain, true);
    assert_eq!(posting(&chain, PostPolicy::Open), refused);
    assert!(members_only(&chain));
    archived(&chain, false);

    let post = conversations::Op::PostMls {
        at: general(),
        message_id: "sealed".into(),
        message: ada.say("among us"),
        in_timeline: false,
    };
    chain
        .submit(signed(b"ada"), conversations::PROGRAM, &post)
        .unwrap();
    let said = roots(&chain).into_iter();
    assert!(said.map(|row| row.message_id).any(|id| id == "sealed"));
}

fn follow(chain: &MockChain, key: &[u8], account: AccountNumber, following: bool) {
    let follow = conversations::Op::Follow {
        resource: general().resource,
        account,
        following,
    };
    chain
        .submit(signed(key), conversations::PROGRAM, &follow)
        .unwrap();
}

fn follows(chain: &MockChain, account: AccountNumber) -> bool {
    let asked = conversations::Query::Followed {
        resource: general().resource,
        account,
        roots: Vec::new(),
    };
    match chain.query(conversations::PROGRAM, &asked).unwrap() {
        conversations::Reply::Followed(followed) => followed.room.is_some(),
        other => panic!("followed answers where an account is: {other:?}"),
    }
}

#[test]
fn a_room_going_members_only_has_conversations_follow_each_seat_in_it() {
    let chain = chain();
    open(&chain, PostPolicy::Open);
    let join = Op::Join {
        channel_id: "general".into(),
        joined: true,
    };
    chain.submit(signed(b"bo"), crate::PROGRAM, &join).unwrap();
    follow(&chain, b"bo", 2, false);
    assert!(!follows(&chain, 2), "anyone stops following an open room");
    posting(&chain, PostPolicy::MembersOnly).unwrap();
    assert!(follows(&chain, 2));
}
