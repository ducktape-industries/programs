//! huddle at the subscriptions role: a room its calls are held in announces that who may post there
//! may have changed, and one the room no longer lets post is out of its calls unless asked in;
//! subscribed from the first call in a room to the end of the last, and handed it by the role alone.
use ::program::{Error, MockChain, MockHost, Origin, Program, QueryCtx, code};
use abi::kernel::programs::{Read, Reply as Programs};
use conversations::{ACCESS_KIND, AccessChanged, Address, Resource};
use subscriptions::Subscriptions;

use super::places::{LOBBY, Rooms, SEATED, TEAM, at, join, leave, start_in};
use super::{ADA, BO, CY, DEE};
use crate::{Call, Huddle, Op, PROGRAM, Query, Reply, announced_as};

struct Named;

impl Program for Named {
    const NAME: &'static str = "programs";
    type Op = ();
    type Query = Read;
    type Reply = Programs;

    fn query(_: &QueryCtx, _: Read) -> Result<Programs, Error> {
        Ok(Programs::Renames(Vec::new()))
    }
}

fn chain() -> MockChain {
    SEATED.set(vec![BO, CY, DEE]);
    let roles = MockHost::roles_with(subscriptions_contract::ROLE, subscriptions::PROGRAM);
    let mut chain = MockChain::founded(roles);
    chain.seat::<Named>("programs");
    chain.seat::<Subscriptions>(subscriptions::PROGRAM);
    chain.seat::<::scheduler::Scheduler>(::scheduler::PROGRAM);
    chain.seat::<Rooms>(chat::PROGRAM);
    chain.seat::<Huddle>(PROGRAM);
    chain.register(subscriptions::PROGRAM, 900);
    chain.register(PROGRAM, 902);
    chain.register(conversations::PROGRAM, 903);
    for account in [ADA, BO, CY, DEE] {
        chain.hold(account.to_be_bytes(), account);
    }
    identity_contract::mock::answer_identity(&chain);
    chain
}

fn send(chain: &MockChain, who: u64, op: Op) -> Result<(), Error> {
    let signed = Origin::Signed(who.to_be_bytes().to_vec());
    chain.submit(signed, PROGRAM, &op).map(drop)
}

fn address(channel: &str) -> String {
    let room = Address::of(Resource::new(chat::PROGRAM, chat::ROOM, channel));
    let tail = conversations::link::path(&room, None);
    let tail: Vec<&str> = tail.iter().map(String::as_str).collect();
    ducklink::path(conversations::PROGRAM, &tail).unwrap()
}

fn changed(channel: &str, account: Option<u64>) -> Vec<u8> {
    let resource = Resource::new(chat::PROGRAM, chat::ROOM, channel);
    abi::encode(&AccessChanged { resource, account })
}

fn announce(chain: &MockChain, channel: &str, kind: &str, event: Vec<u8>) {
    let announced = subscriptions_contract::Announced {
        addresses: vec![address(channel)],
        kind: kind.into(),
        by: None,
        text: String::new(),
        settles: false,
        asks: false,
        closed: false,
        related: Vec::new(),
        event,
    };
    let by = Origin::Program(conversations::PROGRAM.into());
    let op = subscriptions_contract::Op::Announce(announced);
    chain.submit(by, subscriptions::PROGRAM, &op).unwrap();
}

fn hears(chain: &MockChain, channel: &str) -> bool {
    let asked = subscriptions_contract::Query::Subscribers {
        address: address(channel),
        page: subscriptions_contract::PageRequest::first(8),
    };
    let subscriptions_contract::Reply::Subscribers(page) =
        chain.query(subscriptions::PROGRAM, &asked).unwrap()
    else {
        panic!("Subscribers answers a page");
    };
    !page.items.is_empty()
}

fn call(chain: &MockChain, id: &str) -> Call {
    let Reply::Call(Some(call)) = chain
        .query(PROGRAM, &Query::Call { id: id.into() })
        .unwrap()
    else {
        panic!("a call answers its call");
    };
    call
}

#[test]
fn one_the_room_let_go_is_out_of_its_calls_and_one_asked_in_stays() {
    let chain = chain();
    send(&chain, ADA, start_in("c1", &at(TEAM, None))).unwrap();
    send(&chain, ADA, start_in("c2", &at(TEAM, Some(7)))).unwrap();
    for account in [BO, CY] {
        send(&chain, account, join("c1")).unwrap();
        send(&chain, account, join("c2")).unwrap();
    }
    let invite = Op::Invite {
        call: "c1".into(),
        accounts: vec![DEE],
    };
    send(&chain, ADA, invite).unwrap();
    send(&chain, DEE, join("c1")).unwrap();
    SEATED.set(vec![CY]);
    announce(&chain, TEAM, ACCESS_KIND, changed(TEAM, Some(BO)));
    assert_eq!(call(&chain, "c1").joined, [ADA, CY, DEE]);
    assert_eq!(call(&chain, "c2").joined, [ADA, CY]);
    for id in ["c1", "c2"] {
        let refused = send(&chain, BO, join(id)).unwrap_err();
        assert_eq!(refused.code, code::UNAUTHORIZED);
    }
    announce(&chain, TEAM, ACCESS_KIND, changed(TEAM, None));
    let joined = call(&chain, "c1").joined;
    assert_eq!(joined, [ADA, CY, DEE], "a person asked DEE in");
}

#[test]
fn a_room_that_lets_a_caller_go_ends_the_call_they_were_alone_in() {
    let chain = chain();
    send(&chain, BO, start_in("c1", &at(TEAM, None))).unwrap();
    SEATED.set(vec![]);
    announce(&chain, LOBBY, ACCESS_KIND, changed(LOBBY, None));
    announce(&chain, TEAM, conversations::POSTED_KIND, Vec::new());
    assert_eq!(call(&chain, "c1").joined, [BO], "neither lets them go");
    announce(&chain, TEAM, ACCESS_KIND, changed(TEAM, None));
    assert!(call(&chain, "c1").ended.is_some());
}

#[test]
fn huddle_hears_a_room_from_its_first_call_to_the_end_of_its_last() {
    let chain = chain();
    assert!(!hears(&chain, TEAM));
    send(&chain, BO, start_in("c1", &at(TEAM, None))).unwrap();
    send(&chain, BO, start_in("c2", &at(TEAM, Some(7)))).unwrap();
    assert!(hears(&chain, TEAM));
    assert!(!hears(&chain, LOBBY));
    send(&chain, BO, leave("c1")).unwrap();
    assert!(hears(&chain, TEAM), "a thread's call is held there yet");
    send(&chain, BO, leave("c2")).unwrap();
    assert!(!hears(&chain, TEAM));
}

#[test]
fn the_subscriptions_role_alone_hands_huddle_an_activity() {
    let chain = chain();
    send(&chain, BO, start_in("c1", &at(TEAM, None))).unwrap();
    SEATED.set(vec![]);
    let heard = Op::Announced(subscriptions_contract::Announcement {
        n: 1,
        addresses: vec![address(TEAM)],
        kind: ACCESS_KIND.into(),
        by: None,
        height: 1,
        text: String::new(),
        settles: false,
        asks: false,
        closed: false,
        related: Vec::new(),
        event: changed(TEAM, None),
    });
    assert_eq!(abi::encode(&heard)[..1], announced_as());
    let conversations = Origin::Program(conversations::PROGRAM.into());
    let stranger = Origin::Signed(CY.to_be_bytes().to_vec());
    for by in [conversations, stranger] {
        let refused = chain.submit(by, PROGRAM, &heard).unwrap_err();
        assert_eq!(refused.code, code::UNAUTHORIZED);
    }
    assert_eq!(call(&chain, "c1").joined, [BO]);
}
