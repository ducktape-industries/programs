//! Which writes harness waits for the whole answer of, each said again under the name harness
//! withdraws it by: a rank ask is one whether the agent names rank by its old id or its new one.

use ::program::MockHost;
use egress_contract as egress;

use crate::let_go::{Holder, OWN, Waiter, asked, named};

fn asking() -> Vec<u8> {
    let ask = rank::Search {
        question: "which job touched halo".into(),
        limit: 5,
        ranker: None,
        items: Vec::new(),
    };
    abi::encode(&rank::Op::Find {
        ask: ask.into(),
        name: None,
        wait: None,
    })
}

fn name() -> Vec<u8> {
    Waiter::call(7, "toolu_01", OWN).name()
}

#[test]
fn a_rank_ask_is_awaited_by_either_name_rank_has_had() {
    let old = "rank";
    let asks = |host: &MockHost, target: &str| {
        let ctx = host.query(MockHost::env(crate::PROGRAM));
        asked(&ctx, target).unwrap()
    };
    let renamed = MockHost::default();
    renamed.renamed(old, rank::PROGRAM);
    for target in [old, rank::PROGRAM] {
        assert_eq!(asks(&renamed, target), Some(Holder::Rank), "{target}");
    }
    let unrenamed = MockHost::default();
    assert_eq!(asks(&unrenamed, rank::PROGRAM), Some(Holder::Rank));
    assert_eq!(asks(&unrenamed, old), None);
    let payload = named(Holder::Rank, &asking(), name()).unwrap();
    let sent = abi::decode::<rank::Op>(&payload).unwrap();
    assert!(matches!(sent, rank::Op::Find { name: Some(said), .. } if said == name()));
    let expiring = abi::encode(&rank::Op::Expire { id: 1 });
    assert!(named(Holder::Rank, &expiring, name()).is_none());
}

fn fetching(delivery: egress::Delivery) -> Vec<u8> {
    let head = egress::http::Head {
        method: egress::http::Method::Get,
        target: "/v1/pods".into(),
        headers: Vec::new(),
    };
    let request = egress::Request::Http {
        service: "pods".into(),
        head,
        body: Vec::new(),
    };
    abi::encode(&egress::Op::Request {
        request,
        delivery,
        wait: None,
    })
}

#[test]
fn an_egress_request_answered_whole_is_named_by_its_call_and_a_streamed_one_keeps_its_own() {
    let whole = fetching(egress::Delivery::Whole);
    let by_its_call = fetching(egress::Delivery::Named { name: name() });
    assert_eq!(named(Holder::Egress, &whole, name()), Some(by_its_call));
    let deliver = vec![1];
    let streamed = fetching(egress::Delivery::Events { deliver });
    assert!(named(Holder::Egress, &streamed, name()).is_none());
    let host = MockHost::default();
    let bound = MockHost::env(crate::PROGRAM);
    let filled = bound.roles.get(abi::role::EGRESS).unwrap().clone();
    assert_eq!(
        asked(&host.query(bound), &filled).unwrap(),
        Some(Holder::Egress)
    );
    let unbound = ::program::Env {
        roles: abi::Roles::from_iter([(
            abi::role::PROGRAMS.to_owned(),
            MockHost::role(abi::role::PROGRAMS),
        )]),
        ..MockHost::env(crate::PROGRAM)
    };
    assert_eq!(asked(&host.query(unbound), &filled).unwrap(), None);
}

#[test]
fn a_call_a_command_under_it_and_a_booked_run_are_named_apart() {
    let names = [
        Waiter::call(7, "toolu_01", OWN).name(),
        Waiter::call(7, "toolu_01", OWN + 1).name(),
        Waiter::call(8, "toolu_01", OWN).name(),
        Waiter::Run { entry: 7 }.name(),
    ];
    let apart: std::collections::BTreeSet<_> = names.iter().collect();
    assert_eq!(apart.len(), names.len());
}
