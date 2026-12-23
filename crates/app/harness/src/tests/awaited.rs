//! Which writes harness waits for the whole answer of, each said again under the name harness
//! withdraws it by: a rank ask is one whether the agent names rank by its old id or its new one.

use egress_contract as egress;
use programs_contract::renames::Renames;

use crate::let_go::{Holder, OWN, Waiter, named};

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
    let renamed = Renames::of(old, rank::PROGRAM);
    for target in [old, rank::PROGRAM] {
        let (holder, payload) = named(&renamed, None, target, &asking(), name()).expect(target);
        assert_eq!(holder, Holder::Rank);
        let sent = abi::decode::<rank::Op>(&payload).unwrap();
        assert!(matches!(sent, rank::Op::Find { name: Some(said), .. } if said == name()));
    }
    let unrenamed = Renames::default();
    assert!(named(&unrenamed, None, rank::PROGRAM, &asking(), name()).is_some());
    assert!(named(&unrenamed, None, old, &asking(), name()).is_none());
    let expiring = abi::encode(&rank::Op::Expire { id: 1 });
    assert!(named(&renamed, None, rank::PROGRAM, &expiring, name()).is_none());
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
    let unrenamed = Renames::default();
    let bound = egress::PROGRAM.to_owned();
    let whole = fetching(egress::Delivery::Whole);
    let sent = named(&unrenamed, Some(&bound), &bound, &whole, name()).unwrap();
    let by_its_call = fetching(egress::Delivery::Named { name: name() });
    assert_eq!(sent, (Holder::Egress, by_its_call));
    let deliver = vec![1];
    let streamed = fetching(egress::Delivery::Events { deliver });
    assert!(named(&unrenamed, Some(&bound), &bound, &streamed, name()).is_none());
    assert!(
        named(&unrenamed, None, &bound, &whole, name()).is_none(),
        "egress fills no role"
    );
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
