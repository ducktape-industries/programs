//! What harness waits for is named by what sent it, so it can be let go by that name.
use ::program::MockHost;
use ::program::implements::Called;
use abi::role::halo::http;
use pending_trait::Delivery;

use crate::let_go::{OWN, Waiter, named};
use crate::state::Requested;

#[test]
fn a_request_a_tool_makes_of_the_outside_is_named_by_its_call() {
    let requested = Requested {
        service: "pods".into(),
        head: http::Head {
            method: http::Method::Get,
            target: "/v1/pods".into(),
            headers: Vec::new(),
        },
        body: Vec::new(),
    };
    let host = MockHost::default();
    let ctx = host.query(MockHost::env(crate::PROGRAM));
    let egress = MockHost::role(abi::role::EGRESS);
    let asked = egress_trait::Op::Request(requested.clone().delivered(Delivery::Whole));
    let payload = Called::sealed(egress_trait::NAME, &asked);
    let waiter = Waiter::call(7, "toolu_01", OWN);
    let sent = named(&ctx, &egress, &payload, &waiter).unwrap();
    let sent = sent.expect("it is answered whole").bytes();
    let name = waiter.name();
    assert_eq!(
        Called::opened::<egress_trait::Op, _>(&sent),
        Some(egress_trait::Op::Request(
            requested.delivered(Delivery::Named { name })
        ))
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
