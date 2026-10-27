//! The Network and Storage sections: read only while open, follow heads, page on their own
//! cursors, keep growth to this session's observations and leave the members in place.
use super::*;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use view::methods::{ChainStorage, ChainTraffic, storage, traffic};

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

fn shows(cx: &TestAppContext, text: &str) -> bool {
    cx.texts().iter().any(|shown| shown.contains(text))
}

#[test]
fn network_reads_traffic_only_while_open_and_shows_connection_apart_from_signed_height() {
    let (mut cx, heads) = ready();
    cx.host().handle::<ChainTraffic>(traffic_page);
    heads.send(head());
    cx.run_until_parked();
    assert!(cx.host().requests::<ChainTraffic>().is_empty());
    cx.simulate_click("nodes-section-network");
    cx.run_until_parked();
    assert_eq!(
        cx.host().requests::<ChainTraffic>(),
        vec![traffic::Ask {
            halo_limit: crate::traffic::ROWS,
            peer_limit: crate::traffic::ROWS,
            egress_limit: crate::traffic::ROWS,
            ..traffic::Ask::default()
        }]
    );
    assert!(shows(&cx, "connected direct · signed 4,100"));
    assert!(shows(&cx, "not connected · signed 4,199"));
    assert!(shows(&cx, "blocks · "));
    assert!(shows(&cx, "2 failures"));
    assert!(shows(&cx, "3 failed"));
    assert!(shows(&cx, "1 5xx"));
    assert!(cx.find("nodes-row-0").is_some());
    heads.send(head());
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<ChainTraffic>().len(), 2);
    cx.simulate_click("nodes-traffic-lanes-next");
    cx.run_until_parked();
    let asked = cx.host().requests::<ChainTraffic>();
    assert_eq!(asked.last().unwrap().halo_after, Some(lane()));
    assert_eq!(asked.last().unwrap().peer_after, None);
    cx.simulate_click("nodes-section-health");
    heads.send(head());
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<ChainTraffic>().len(), asked.len());
}

#[test]
fn storage_counts_state_on_open_observes_physical_figures_at_heads_and_forecasts_from_them() {
    let (mut cx, heads) = ready();
    serve_storage(&cx, 0);
    cx.simulate_click("nodes-section-storage");
    cx.run_until_parked();
    let counted = storage::StorageAsk {
        namespace_after: None,
        namespace_limit: crate::storage::ROWS,
    };
    assert_eq!(cx.host().requests::<ChainStorage>(), vec![counted.clone()]);
    assert!(shows(&cx, "Growth needs a second observation"));
    assert!(shows(&cx, "chat (chat) · 12 keys · 1.0 KiB"));
    assert!(shows(&cx, "100.0 GiB total · 80.0 GiB used"));
    heads.send(head());
    cx.run_until_parked();
    assert_eq!(
        cx.host().requests::<ChainStorage>().last(),
        Some(&storage::StorageAsk::default())
    );
    assert!(shows(&cx, "filesystem used +1.0 GiB"));
    assert!(shows(&cx, "the available space lasts about 9 minutes"));
    assert!(shows(&cx, "chat (chat) · 12 keys"));
    cx.simulate_click("nodes-storage-next");
    cx.run_until_parked();
    assert_eq!(
        cx.host().requests::<ChainStorage>().last(),
        Some(&storage::StorageAsk {
            namespace_after: Some("chat".into()),
            namespace_limit: crate::storage::ROWS,
        })
    );
    assert!(cx.find("nodes-row-0").is_some());
}

#[test]
fn a_failed_count_is_asked_again_at_each_next_head_and_never_in_a_loop() {
    let (mut cx, heads) = ready();
    serve_storage(&cx, 2);
    cx.simulate_click("nodes-section-storage");
    cx.run_until_parked();
    let counted = storage::StorageAsk {
        namespace_after: None,
        namespace_limit: crate::storage::ROWS,
    };
    assert_eq!(cx.host().requests::<ChainStorage>(), vec![counted.clone()]);
    heads.send(head());
    cx.run_until_parked();
    assert_eq!(
        cx.host().requests::<ChainStorage>(),
        vec![counted.clone(); 2]
    );
    assert!(!shows(&cx, "chat (chat) · 12 keys"));
    heads.send(head());
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<ChainStorage>(), vec![counted; 3]);
    assert!(shows(&cx, "chat (chat) · 12 keys"));
}

#[test]
fn a_node_without_traffic_or_storage_shows_them_unreported_not_zero() {
    let (mut cx, _) = ready();
    cx.host()
        .refuse::<ChainTraffic>(methods::refusal::UNKNOWN_REQUEST, "unknown");
    cx.host()
        .refuse::<ChainStorage>(methods::refusal::UNKNOWN_REQUEST, "unknown");
    cx.simulate_click("nodes-section-network");
    cx.run_until_parked();
    assert!(shows(&cx, crate::words::NO_TRAFFIC));
    cx.simulate_click("nodes-section-storage");
    cx.run_until_parked();
    assert!(shows(&cx, crate::words::NO_STORAGE));
    assert!(!shows(&cx, "0 B"));
}

#[test]
fn the_phone_opens_the_same_sections_above_its_members() {
    let (mut cx, _) = ready();
    serve_storage(&cx, 0);
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    cx.simulate_click("nodes-section-storage");
    cx.run_until_parked();
    assert!(cx.find("nodes-storage-disk").is_some());
    assert!(shows(&cx, "chat (chat) · 12 keys"));
    cx.simulate_click("nodes-section-health");
    cx.run_until_parked();
    assert!(cx.find("nodes-health").is_some());
}
