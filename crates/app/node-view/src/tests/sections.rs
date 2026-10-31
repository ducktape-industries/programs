//! This node's Storage and Network: read as the view opens and at every head, paged on their own
//! cursors, growth kept to this session's observations, and the paths shown on the members' rows.
use super::*;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use view::methods::{storage, traffic};

fn lane() -> traffic::HaloKey {
    traffic::HaloKey {
        lane: "blocks".into(),
        peer: OTHER.to_vec(),
    }
}

fn traffic_page(ask: traffic::Ask) -> Result<traffic::Page, Error> {
    Ok(traffic::Page {
        node_key: THIS.to_vec(),
        observed_at_ms: 4_200_000,
        node_started_at_ms: 4_000_000,
        node_started_at_height: 4000,
        tip_height: 4200,
        halo: traffic::HaloPage {
            total: traffic::HaloCounts {
                bytes_received: 2048,
                ..Default::default()
            },
            rows: vec![traffic::HaloRow {
                key: lane(),
                counts: traffic::HaloCounts {
                    bytes_received: 2048,
                    open_failures: 2,
                    ..Default::default()
                },
            }],
            next: ask.halo_after.is_none().then(lane),
        },
        peers: traffic::PeerPage {
            total: 2,
            rows: vec![
                traffic::PeerObservation {
                    status: Peer {
                        key: OTHER.to_vec(),
                        signed: Some(4100),
                    },
                    local: false,
                    paths: Some(vec![traffic::PeerPath::Direct]),
                },
                traffic::PeerObservation {
                    status: Peer {
                        key: UNLISTED.to_vec(),
                        signed: Some(4199),
                    },
                    local: false,
                    paths: Some(vec![]),
                },
            ],
            next: None,
        },
        blobs: traffic::BlobTransfers {
            fetching: traffic::TransferCounts {
                failed: 3,
                ..Default::default()
            },
            serving: Default::default(),
        },
        http: traffic::HttpCounts {
            requests: 9,
            server_errors: 1,
            ..Default::default()
        },
        egress: traffic::EgressPage {
            total: Default::default(),
            rows: vec![],
            next: None,
        },
    })
}

const GIB: u64 = 1 << 30;

fn serve_storage(cx: &TestAppContext, refused_counts: u64) {
    let reads = Arc::new(AtomicU64::new(0));
    let refusals = Arc::new(AtomicU64::new(refused_counts));
    cx.host()
        .handle::<ChainStorage>(move |ask: storage::StorageAsk| {
            let counted = ask.namespace_limit > 0;
            let refused = counted
                && refusals
                    .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |left| {
                        left.checked_sub(1)
                    })
                    .is_ok();
            if refused {
                return Err(Error::new("unavailable", "counting stopped"));
            }
            let read = reads.fetch_add(1, Ordering::SeqCst);
            let free = 20 * GIB - read * GIB;
            Ok(storage::StoragePage {
                node_key: THIS.to_vec(),
                observed_at_ms: 1_000_000 + read * 60_000,
                tip_height: 4200 + read,
                disk: Some(storage::Disk {
                    total_bytes: 100 * GIB,
                    free_bytes: free,
                    available_bytes: free - 10 * GIB,
                }),
                workspace: vec![storage::WorkspaceEntry {
                    name: "state".into(),
                    allocated_bytes: Some(80 * GIB - free),
                }],
                blobs: storage::BlobLog::default(),
                namespaces: storage::NamespacePage {
                    total: 7,
                    rows: match counted {
                        true => vec![storage::Namespace {
                            namespace: "chat".into(),
                            programs: vec!["chat".into()],
                            keys: 12,
                            key_bytes: 100,
                            value_bytes: 924,
                        }],
                        false => vec![],
                    },
                    next: counted.then(|| "chat".into()),
                },
            })
        });
}

fn opened(refused_counts: u64) -> (TestAppContext, StreamSender<ChainHeads>) {
    let mut cx = TestAppContext::new();
    node(&mut cx);
    cx.host().handle::<ChainTraffic>(traffic_page);
    serve_storage(&cx, refused_counts);
    let heads = cx.host().stream::<ChainHeads>();
    respond(&mut cx);
    cx.open::<Nodes>();
    cx.run_until_parked();
    (cx, heads)
}

fn counted() -> storage::StorageAsk {
    storage::StorageAsk {
        namespace_after: None,
        namespace_limit: crate::storage::ROWS,
    }
}

#[test]
fn traffic_is_read_at_open_and_each_head_and_shows_connection_apart_from_signed_height() {
    let (mut cx, heads) = opened(0);
    assert_eq!(
        cx.host().requests::<ChainTraffic>(),
        vec![traffic::Ask {
            halo_limit: crate::traffic::ROWS,
            peer_limit: crate::traffic::ROWS,
            egress_limit: crate::traffic::ROWS,
            ..traffic::Ask::default()
        }]
    );
    assert!(texts_of(&cx, "nodes-row-1")[2].ends_with("· direct"));
    click(&mut cx, "nodes-row-0");
    assert_eq!(
        texts_of(&cx, "nodes-traffic-row-0"),
        ["9c1e", "direct", "4,100", "—", "—"]
    );
    assert_eq!(
        texts_of(&cx, "nodes-traffic-row-1"),
        ["5f0a", "not connected", "4,199", "—", "—"]
    );
    click(&mut cx, "nodes-traffic-services-tab");
    assert!(shows(&cx, "fetching 0 started, 3 failed"));
    assert!(shows(&cx, "1 5xx"));
    click(&mut cx, "nodes-traffic-lanes-tab");
    assert_eq!(texts_of(&cx, "nodes-traffic-row-0")[0], "blocks");
    heads.send(head());
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<ChainTraffic>().len(), 2);
    click(&mut cx, "nodes-traffic-next");
    let asked = cx.host().requests::<ChainTraffic>();
    assert_eq!(asked.last().unwrap().halo_after, Some(lane()));
    assert_eq!(asked.last().unwrap().peer_after, None);
    assert!(
        cx.find("nodes-row-0").is_some(),
        "the members stay beside it"
    );
}

#[test]
fn a_peer_reads_its_payload_once_every_lane_is_read() {
    let (mut cx, _) = opened(0);
    click(&mut cx, "nodes-row-1");
    assert_eq!(
        texts_of(&cx, "nodes-peer-in")[1],
        "—",
        "a lane page is still unread"
    );
    click(&mut cx, "nodes-row-0");
    click(&mut cx, "nodes-traffic-lanes-tab");
    click(&mut cx, "nodes-traffic-next");
    click(&mut cx, "nodes-row-1");
    assert_eq!(
        texts_of(&cx, "nodes-peer-in")[1],
        "—",
        "the second page alone is not every lane"
    );
}

#[test]
fn storage_counts_state_on_open_observes_physical_figures_at_heads_and_forecasts_from_them() {
    let (mut cx, heads) = opened(0);
    assert_eq!(cx.host().requests::<ChainStorage>(), vec![counted()]);
    assert!(texts_of(&cx, "nodes-row-0").contains(&"80%".to_owned()));
    click(&mut cx, "nodes-row-0");
    assert!(cx.has_text("80.0 GiB of 100.0 GiB"));
    assert!(shows(&cx, "Needs a second observation"));
    assert_eq!(
        texts_of(&cx, "nodes-storage-namespace-0"),
        ["chat", "chat", "12", "1.0 KiB"]
    );
    heads.send(head());
    cx.run_until_parked();
    assert_eq!(
        cx.host().requests::<ChainStorage>().last(),
        Some(&storage::StorageAsk::default())
    );
    assert!(cx.has_text("+60.0 GiB / h"), "{:?}", cx.texts());
    assert!(shows(&cx, "full in 9 minutes at that rate"));
    assert!(cx.find("nodes-storage-namespace-0").is_some());
    click(&mut cx, "nodes-storage-next");
    assert_eq!(
        cx.host().requests::<ChainStorage>().last(),
        Some(&storage::StorageAsk {
            namespace_after: Some("chat".into()),
            namespace_limit: crate::storage::ROWS,
        })
    );
}

#[test]
fn a_failed_count_is_asked_again_at_each_next_head_and_never_in_a_loop() {
    let (mut cx, heads) = opened(2);
    assert_eq!(cx.host().requests::<ChainStorage>(), vec![counted()]);
    heads.send(head());
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<ChainStorage>(), vec![counted(); 2]);
    click(&mut cx, "nodes-row-0");
    assert!(cx.find("nodes-storage-namespace-0").is_none());
    heads.send(head());
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<ChainStorage>(), vec![counted(); 3]);
    assert!(cx.find("nodes-storage-namespace-0").is_some());
}

#[test]
fn a_node_without_traffic_or_storage_shows_them_unreported_not_zero() {
    let (mut cx, _) = ready();
    click(&mut cx, "nodes-row-0");
    assert!(shows(&cx, crate::words::NO_TRAFFIC));
    assert!(shows(&cx, crate::words::NO_STORAGE));
    assert!(!shows(&cx, "0 B"));
}
