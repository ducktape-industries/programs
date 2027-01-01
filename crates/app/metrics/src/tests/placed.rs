//! metrics' own code on the network's computers, beside the metrics that judges what it tells: on one that
//! keeps the chain, on a halo that is a member alone, on one that only works for the network, and on a laptop.
use abi::open::Open;
use abi::role::halo::http::Response;
use abi::role::halo::{
    Event, HALO_COUNTED, HEALTH_COUNTED, HaloCounted, PLACEMENT, PlacedRuns, QUERY, QueryAsk, Row,
    Rows, SUBMIT,
};
use serde_json::json;

use super::*;
use ::program::{Called, Sibling};

fn rows_of(metrics: MockHost) -> Sibling {
    Box::new(move |_, request| {
        let scan: abi::Scan = abi::decode(request).map_err(::program::kernel::error_from)?;
        let held = metrics.borrow();
        let admitted = held.state.iter().filter(|(key, _)| scan.admits(key));
        let rows = admitted.map(|(key, value)| Row {
            key: key.clone(),
            value: value.clone(),
        });
        let rows = rows.collect();
        Ok(abi::encode(&Rows { rows, next: None }))
    })
}

fn health(node: Option<&[u8]>, orders: u64) -> Vec<u8> {
    let mut health = json!({
        "build": { "started_ms": START, "started_at": 1 },
        "applied": { "counted": { "runs": [{
            "program": SHOP, "name": "place_order", "call": "op", "runs": orders,
            "own_us": 5, "state_us": 0, "blobs_us": 0, "loading_us": 0, "parking_us": 0,
            "spread": [[80, orders]],
        }] } },
        "queries": [{ "program": SHOP, "queries": orders, "ran_out": 0, "us": 5 }],
    });
    if let Some(node) = node {
        health["node"] = abi::hex(node).into();
    }
    health.to_string().into_bytes()
}

impl World {
    fn answers(&self, halo: &[u8], node: Option<&[u8]>, orders: u64, call: &Called) -> Vec<u8> {
        match call.target.as_str() {
            PLACEMENT => abi::encode(&slot_of(PROGRAM.to_owned(), halo, 1)),
            QUERY => {
                let QueryAsk { program, query } = abi::decode(&call.payload).unwrap();
                let chain = self.chain.borrow();
                chain.query_bytes(&program, &query).unwrap()
            }
            HEALTH_COUNTED => abi::encode(&Response {
                status: 200,
                headers: Vec::new(),
                body: health(node, orders),
            }),
            HALO_COUNTED => abi::encode(&Open::from(HaloCounted {
                runs: vec![PlacedRuns {
                    program: SHOP.to_owned(),
                    ended: orders,
                    refused: 0,
                }],
                disk_free: Some(70),
                began_ms: START,
                ..HaloCounted::default()
            })),
            SUBMIT => {
                let (program, op): (String, Vec<u8>) = abi::decode(&call.payload).unwrap();
                let op: Op = abi::decode(&op).unwrap();
                assert_eq!(program, PROGRAM);
                self.submit(halo, &op).unwrap()
            }
            other => panic!("metrics calls {other} on a computer"),
        }
    }

    fn runs_on(&self, halo: &[u8], node: Option<&[u8]>, orders: u64) -> Vec<String> {
        let computer = MockHost::placed();
        let metrics = self.chain.borrow().host(PROGRAM).clone();
        let rows = rows_of(metrics);
        computer
            .borrow_mut()
            .siblings
            .insert(PROGRAM.to_owned(), rows);
        let round = Event::Changed {
            id: crate::halo::ROUNDS,
            since: 1,
            height: 2,
            writes: Vec::new(),
        };
        let (ran, calls) = computer.run_placed_as_time_goes::<MetricsHalo>(&round, |call, env| {
            env.time = self.now();
            Ok(self.answers(halo, node, orders, call))
        });
        ran.unwrap();
        calls.into_iter().map(|call| call.target).collect()
    }
}

#[test]
fn a_computer_tells_by_its_member_key_and_a_halo_alone_of_no_nodes_own() {
    let world = network();
    for orders in [1_000, 1_010] {
        world.rounds(1);
        world.runs_on(HERE, Some(NODE_HERE), orders);
        world.runs_on(ALONE, Some(NODE_HERE), orders);
    }
    let of_the_shop = |counted: Counted| world.newest(counted.name());
    let placing = part_of(SHOP, "place_order");
    assert_eq!(of_the_shop(Counted::Ops), [(placing.clone(), Some(10))]);
    let slowest = world.newest(&at_percentile(Counted::OpTime.name(), 95));
    assert_eq!(slowest, [(placing, Some(1_024))]);
    let once = all(&[(SHOP, Some(10))]);
    assert_eq!(of_the_shop(Counted::Queries), once);
    let on_both = all(&[(SHOP, Some(20))]);
    assert_eq!(of_the_shop(Counted::PlacedRuns), on_both);
    let both = [ALONE, NODE_HERE].map(|key| (abi::hex(key), Some(70)));
    assert_eq!(world.newest(Counted::DiskFree.name()), both);
}

#[test]
fn what_a_node_counted_of_itself_is_told_by_no_other_computer_and_what_all_count_by_any() {
    let answered = |node: Option<&[u8]>, there: Option<&[u8]>| {
        let world = network();
        for orders in [1_000, 1_010] {
            world.rounds(1);
            world.runs_on(HERE, node, orders);
            world.runs_on(THERE, there, orders);
        }
        let placing = part_of(SHOP, "place_order");
        assert_eq!(world.newest(Counted::Ops.name()), [(placing, Some(10))]);
        let queries = world.newest(Counted::Queries.name());
        let asks = world.newest(Counted::OpenAsks.name());
        (queries, asks)
    };
    let once = all(&[(SHOP, Some(10))]);
    let there = vec![(abi::hex(NODE_THERE), Some(0))];
    let of_the_other = answered(Some(NODE_THERE), Some(NODE_THERE));
    assert_eq!(of_the_other, (once, there));
    let older = answered(None, None);
    assert_eq!(older, (Vec::new(), Vec::new()));
}

#[test]
fn a_laptop_reads_nothing_and_tells_nothing() {
    let world = network();
    let called = world.runs_on(LAPTOP, Some(NODE_HERE), 1_000);
    assert_eq!(called, [PLACEMENT, QUERY, QUERY, QUERY]);
}

#[test]
fn a_computer_the_network_sends_its_work_tells_what_it_did_and_is_missed_once_it_goes() {
    let world = world();
    world.defines(waiting(true));
    for orders in [1_000, 1_010] {
        world.rounds(1);
        world.runs_on(HERE, Some(NODE_HERE), orders);
        world.runs_on(LENT, Some(NODE_HERE), orders);
    }
    let both = [LENT, NODE_HERE].map(|key| (abi::hex(key), Some(70)));
    assert_eq!(world.newest(Counted::DiskFree.name()), both);
    let on_both = all(&[(SHOP, Some(20))]);
    assert_eq!(world.newest(Counted::PlacedRuns.name()), on_both);
    for orders in [1_020, 1_030] {
        world.rounds(1);
        world.runs_on(HERE, Some(NODE_HERE), orders);
    }
    let silent = |key: &[u8]| {
        let all = world.newest(crate::SILENT);
        let of_it = all.into_iter().find(|(thing, _)| *thing == abi::hex(key));
        of_it.and_then(|(_, silent)| silent).unwrap()
    };
    assert!(silent(LENT) > silent(NODE_HERE));
}
