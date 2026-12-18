//! What huddle reports to the notifications role as a ring is asked and declined, read from what
//! it emits to the program seated there.
use ::program::{Env, Error, MockHost, Program};
use notifications_contract::{Actor, Reason, Report, Strength};

use crate::told::{ASK, RING};
use crate::{Huddle, Op, PROGRAM, Query, Reply};

const SEAT: &str = "notices";

fn holds_nothing(_: Env, _: &[u8]) -> Result<Vec<u8>, Error> {
    Ok(abi::encode(&notifications_contract::Reply::Relations(None)))
}

fn host() -> MockHost {
    let host = MockHost::default();
    let answers = Box::new(holds_nothing);
    host.borrow_mut().siblings.insert(SEAT.into(), answers);
    host
}

fn send(host: &MockHost, who: u64, op: Op) {
    let env = Env {
        roles: MockHost::roles_with(notifications_contract::ROLE, SEAT),
        ..MockHost::env(PROGRAM)
    };
    let signed = env.signed(who.to_be_bytes(), Some(who));
    Huddle::execute(&host.exec(signed), op).unwrap();
}

fn reported(host: &MockHost) -> Vec<Report> {
    host.take_emissions()
        .into_iter()
        .filter(|message| message.target == SEAT)
        .map(|message| match abi::decode(&message.payload) {
            Ok(notifications_contract::Op::Report(report)) => report,
            other => panic!("{other:?}"),
        })
        .collect()
}

#[test]
fn a_ring_is_reported_to_the_one_rung_and_withdrawn_as_they_decline() {
    let host = host();
    let start = Op::Start {
        call: "call-1".into(),
        invited: vec![2],
    };
    send(&host, 1, start);
    let rung = reported(&host);
    assert_eq!(rung.len(), 1);
    assert_eq!(rung[0].object.kind, ASK);
    assert_eq!(rung[0].object.id, "call-1/2");
    assert_eq!(rung[0].actor, Actor::Account(1));
    let told: Vec<_> = (rung[0].relations.iter())
        .map(|noted| (noted.recipient, noted.reason.clone(), noted.strength))
        .collect();
    let ring = Reason::Defined(RING.into());
    assert_eq!(told, [(2, ring, Some(Strength::Ring))]);

    let decline = Op::Decline {
        call: "call-1".into(),
    };
    send(&host, 2, decline);
    let withdrawn = reported(&host);
    assert_eq!(withdrawn.len(), 1);
    assert_eq!(withdrawn[0].object, rung[0].object);
    assert!(withdrawn[0].relations.is_empty());
}

#[test]
fn a_network_that_seats_no_program_at_the_role_is_told_nothing() {
    let host = MockHost::default();
    let start = Op::Start {
        call: "call-1".into(),
        invited: vec![2],
    };
    let signed = MockHost::env(PROGRAM).signed(1u64.to_be_bytes(), Some(1));
    Huddle::execute(&host.exec(signed), start).unwrap();
    let told = host.take_emissions();
    assert!(told.iter().all(|message| message.target != SEAT));
}

fn named(host: &MockHost, id: &str) -> Option<conversations::Label> {
    let asked = Query::Label {
        kind: ASK.into(),
        id: id.into(),
    };
    match Huddle::query(&host.query(MockHost::env(PROGRAM)), asked).unwrap() {
        Reply::Label(named) => named,
        other => panic!("{other:?}"),
    }
}

#[test]
fn an_ask_is_named_for_conversations_while_it_stands() {
    let host = host();
    let start = Op::Start {
        call: "call-1".into(),
        invited: vec![2],
    };
    send(&host, 1, start);
    let ring = named(&host, "call-1/2").expect("a ring that stands is named");
    assert_eq!(ring.title, "Huddle with 2 people");
    assert_eq!(ring.path, ["call", "call-1"]);
    let decline = Op::Decline {
        call: "call-1".into(),
    };
    send(&host, 2, decline);
    assert_eq!(named(&host, "call-1/2"), None);
    assert_eq!(named(&host, "call-1/x"), None);
}

#[test]
fn discuss_registers_the_name_hook_with_conversations() {
    let host = host();
    send(&host, 1, Op::Discuss);
    let mut sent = host.take_emissions().into_iter();
    let registered = sent.find(|message| message.target == conversations::PROGRAM);
    let message = registered.expect("Discuss registers with conversations");
    let Ok(conversations::Op::Register { hooks }) = abi::decode(&message.payload) else {
        panic!("Discuss sends Register");
    };
    assert!(hooks.label.is_some());
}
