//! Egress's placed code without a halo: which rows a head or a load hands it, where a request goes
//! and how an event-stream reply splits into its events.
use abi::role::egress::http::{Head, Method};
use abi::role::egress::{Delivery, Request, RequestRow};
use abi::role::halo::Capability;
use abi::role::scheduler::EntryId;

use crate::sent::{end_to_end, event_stream, joined, numbered};
use crate::stream::Splitter;
use crate::{due, grants_cover, left, serve_when_changed};

fn made(id: u64, made: u64) -> RequestRow {
    RequestRow {
        id,
        requester: "harness".into(),
        request: Request::Http {
            service: "node".into(),
            head: Head {
                method: Method::Get,
                target: "/v1/health".into(),
                headers: Vec::new(),
            },
            body: Vec::new(),
        },
        delivery: Delivery::Whole,
        node: vec![7; 32],
        made,
        expiry: EntryId::default(),
    }
}

fn ids(rows: Vec<RequestRow>) -> Vec<u64> {
    rows.into_iter().map(|row| row.id).collect()
}

#[test]
fn a_head_hands_the_rows_made_after_its_since_up_to_its_height_and_a_load_those_before() {
    let rows = || vec![made(1, 3), made(2, 4), made(3, 6), made(4, 7)];
    assert_eq!(ids(due(rows(), 3, 6)), [2, 3]);
    assert_eq!(ids(due(rows(), 6, 6)), Vec::<u64>::new());
    assert_eq!(ids(left(rows(), 4)), [1, 2]);
}

#[test]
fn a_service_target_lands_under_its_base() {
    assert_eq!(
        joined("https://node.example/", "/v1/health"),
        "https://node.example/v1/health"
    );
    assert_eq!(
        joined("https://node.example/api", "/v1/health?x=1"),
        "https://node.example/api/v1/health?x=1"
    );
}

#[test]
fn hop_by_hop_headers_and_those_connection_names_stay_with_the_hop() {
    let headers = vec![
        ("Connection".to_owned(), "keep-alive, x-hop".to_owned()),
        ("x-hop".to_owned(), "1".to_owned()),
        ("transfer-encoding".to_owned(), "chunked".to_owned()),
        (
            "content-type".to_owned(),
            "text/event-stream; charset=utf-8".to_owned(),
        ),
    ];
    let kept = end_to_end(headers);
    assert_eq!(kept.len(), 1);
    assert!(event_stream(&kept[0]));
}

#[test]
fn an_event_stream_splits_at_blank_lines_across_chunks() {
    let mut splitter = Splitter::default();
    assert!(splitter.push(b"event: a\ndata: 1").is_empty());
    assert_eq!(
        splitter.push(b"\n\nevent: b\r\n\r\n:"),
        [b"event: a\ndata: 1\n".to_vec(), b"event: b\r\n".to_vec()]
    );
    assert_eq!(splitter.push(b" keep\n\n\n"), [b": keep\n".to_vec()]);
    assert_eq!(splitter.finish(), Vec::<Vec<u8>>::new());
    let events = numbered(9, 2, vec![b"x".to_vec(), b"y".to_vec()]);
    let seqs: Vec<(u64, u64)> = events.iter().map(|event| (event.id, event.seq)).collect();
    assert_eq!(seqs, [(9, 2), (9, 3)]);
}

fn names(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

#[test]
fn a_placement_serves_an_endpoint_only_when_its_grants_cover_the_needs() {
    let grants = [Capability::Http, Capability::Submit];
    assert!(grants_cover(&[Capability::Http], &grants));
    assert!(grants_cover(&[], &grants));
    assert!(!grants_cover(
        &[Capability::Http, Capability::Secrets],
        &grants
    ));
}

#[test]
fn serve_is_signed_only_when_the_servable_set_differs_from_what_the_key_serves() {
    let served = names(&["a", "b"]);
    assert_eq!(
        serve_when_changed(names(&["b", "a", "a"]), served.clone()),
        None
    );
    assert_eq!(
        serve_when_changed(names(&["b", "c", "a"]), served.clone()),
        Some(names(&["a", "b", "c"]))
    );
    assert_eq!(
        serve_when_changed(names(&["a"]), served),
        Some(names(&["a"]))
    );
    assert_eq!(
        serve_when_changed(names(&["a"]), Vec::new()),
        Some(names(&["a"]))
    );
    assert_eq!(serve_when_changed(Vec::new(), Vec::new()), None);
    assert_eq!(
        serve_when_changed(Vec::new(), names(&["a"])),
        Some(Vec::new())
    );
}
