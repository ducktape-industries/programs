//! This node's Storage and Network, each paged on its own cursor, growth kept to this session's
//! observations, and every member's path and payload, whatever page the table shows.
use super::*;
use node_wire::{storage, traffic};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

fn lane(name: &str, peer: &[u8]) -> traffic::HaloKey {
    traffic::HaloKey {
        lane: name.into(),
        peer: peer.to_vec(),
    }
}

fn received(key: traffic::HaloKey, bytes_received: u64) -> traffic::HaloRow {
    traffic::HaloRow {
        key,
        counts: traffic::HaloCounts {
            bytes_received,
            open_failures: 2,
            ..Default::default()
        },
    }
}

pub(super) fn reached(key: &[u8], signed: u64, paths: Vec<traffic::PeerPath>) -> traffic::Peer {
    traffic::Peer {
        status: PeerStatus {
            key: key.to_vec(),
            signed: Some(signed),
        },
        local: false,
        paths: Some(paths),
    }
}

pub(super) fn traffic_page(ask: traffic::Ask) -> Result<traffic::Page, Error> {
    let (row, next) = match ask.halo_after {
        None => {
            let blocks = lane("blocks", &OTHER);
            (received(blocks.clone(), 2048), Some(blocks))
        }
        Some(_) => (received(lane("files", &OTHER), 1024), None),
    };
    let peers = vec![
        reached(&OTHER, 4100, vec![traffic::PeerPath::Direct]),
        reached(&UNLISTED, 4199, Vec::new()),
    ];
    Ok(traffic::Page {
        node_key: THIS.to_vec(),
        observed_at_ms: 4_200_000,
        node_started_at_ms: 4_000_000,
        node_started_at_height: 4000,
        tip_height: 4200,
        halo: traffic::HaloPage {
            total: traffic::HaloCounts {
                bytes_received: 3072,
                ..Default::default()
            },
            rows: vec![row],
            next,
        },
        peers: traffic::PeerPage {
            total: 2,
            rows: peers,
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

type Key = Vec<u8>;

fn paged(keys: &[Key], after: Option<Key>, limit: u32) -> (Vec<Key>, Option<Key>) {
    let left = keys
        .iter()
        .filter(|key| after.as_ref().is_none_or(|after| *key > after));
    let left: Vec<Key> = left.cloned().collect();
    let rows: Vec<Key> = left.iter().take(limit as usize).cloned().collect();
    let is_cut = limit > 0 && rows.len() < left.len();
    let next = rows.last().filter(|_| is_cut).cloned();
    (rows, next)
}

fn a_page_of_peers_before_the_other_member(ask: traffic::Ask) -> Result<traffic::Page, Error> {
    let before = (1..=crate::traffic::ROWS).map(|index| vec![0, index as u8]);
    let keys: Vec<Key> = before.chain([OTHER.to_vec()]).collect();
    let lanes_after = ask.halo_after.clone().map(|after| after.peer);
    let (lanes, lanes_next) = paged(&keys, lanes_after, ask.halo_limit);
    let (peers, peers_next) = paged(&keys, ask.peer_after.clone(), ask.peer_limit);
    let mut page = traffic_page(ask)?;
    let row = |peer: &Key| received(lane("blocks", peer), 2048);
    page.halo.rows = lanes.iter().map(row).collect();
    page.halo.next = lanes_next.map(|peer| lane("blocks", &peer));
    let peer = |key: &Key| reached(key, 4100, vec![traffic::PeerPath::Direct]);
    page.peers.rows = peers.iter().map(peer).collect();
    page.peers.next = peers_next;
    Ok(page)
}

const GIB: u64 = 1 << 30;

pub(super) fn serve_storage(cx: &TestAppContext, refused_counts: u64, first_read: u64) {
    let reads = Arc::new(AtomicU64::new(first_read));
    let refusals = Arc::new(AtomicU64::new(refused_counts));
    cx.host()
        .handle::<Tells<tells::Storage>>(move |ask: storage::Ask| {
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
            Ok(storage::Page {
                node_key: THIS.to_vec(),
                observed_at_ms: 1_000_000 + read * 60_000,
                tip_height: 4200 + read,
                disk: Some(storage::Disk {
                    total_bytes: 100 * GIB,
                    free_bytes: free,
                    available_bytes: free - 10 * GIB,
                }),
                workspace: match ask.without_workspace.0 {
                    true => vec![],
                    false => vec![storage::WorkspaceEntry {
                        name: "state".into(),
                        allocated_bytes: Some(80 * GIB - free),
                    }],
                },
                blobs: storage::BlobLog::default(),
                namespaces: storage::NamespacePage {
                    total: 7,
                    rows: match counted {
                        true => vec![storage::Namespace {
                            namespace: "ducktape-industries/chat".into(),
                            programs: vec!["ducktape-industries/chat".into()],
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

pub(super) fn opened(refused_counts: u64) -> (TestAppContext, StreamSender<ChainHeads>) {
    opened_over(refused_counts, traffic_page)
}

fn opened_over(
    refused_counts: u64,
    traffic: fn(traffic::Ask) -> Result<traffic::Page, Error>,
) -> (TestAppContext, StreamSender<ChainHeads>) {
    let mut cx = TestAppContext::new();
    node(&mut cx);
    cx.host().handle::<Tells<tells::Traffic>>(traffic);
    serve_storage(&cx, refused_counts, 0);
    let heads = cx.host().stream::<ChainHeads>();
    respond(&mut cx);
    cx.open::<Nodes>();
    cx.run_until_parked();
    (cx, heads)
}

fn counted() -> storage::Ask {
    storage::Ask {
        namespace_limit: crate::storage::ROWS,
        ..storage::Ask::default()
    }
}

fn observed() -> storage::Ask {
    storage::Ask {
        without_workspace: abi::open::Later(true),
        ..storage::Ask::default()
    }
}

fn asked_by_the_table(cx: &TestAppContext) -> Vec<traffic::Ask> {
    let mut asked = cx.host().requests::<Tells<tells::Traffic>>();
    asked.retain(|ask| ask.halo_limit == crate::traffic::ROWS);
    asked
}

fn table(after: Option<traffic::HaloKey>) -> traffic::Ask {
    traffic::Ask {
        halo_after: after,
        halo_limit: crate::traffic::ROWS,
        peer_limit: crate::traffic::ROWS,
        ..traffic::Ask::default()
    }
}

#[test]
fn the_table_is_read_at_open_and_while_its_pane_stands_and_shows_a_path_apart_from_a_vote() {
    let (mut cx, heads) = opened(0);
    assert_eq!(asked_by_the_table(&cx), [table(None)]);
    heads.send(head());
    cx.run_until_parked();
    assert_eq!(asked_by_the_table(&cx).len(), 1, "its pane is not open");
    click(&mut cx, "nodes-row-0");
    assert_eq!(asked_by_the_table(&cx).len(), 2);
    assert_eq!(
        texts_of(&cx, "nodes-traffic-row-0"),
        ["9c1e", "direct", "4,100", "0 B", "3.0 KiB"]
    );
    assert_eq!(
        texts_of(&cx, "nodes-traffic-row-1"),
        ["5f0a", "not connected", "4,199", "0 B", "0 B"]
    );
    click(&mut cx, "nodes-traffic-lanes-tab");
    assert!(shows(&cx, "fetching 0 started, 3 failed"));
    assert!(shows(&cx, "1 5xx"));
    assert!(cx.find("nodes-traffic-services-tab").is_none());
    assert_eq!(texts_of(&cx, "nodes-traffic-row-0")[0], "blocks");
    heads.send(head());
    cx.run_until_parked();
    assert_eq!(asked_by_the_table(&cx).len(), 3);
    click(&mut cx, "nodes-traffic-next");
    let after = Some(lane("blocks", &OTHER));
    assert_eq!(asked_by_the_table(&cx).last(), Some(&table(after)));
    assert_eq!(texts_of(&cx, "nodes-traffic-row-0")[0], "files");
    assert!(
        cx.find("nodes-row-0").is_some(),
        "the members stay beside it"
    );
}

#[test]
fn a_members_payload_is_summed_over_every_page_of_lanes_whichever_the_table_shows() {
    let (mut cx, _) = opened(0);
    click(&mut cx, "nodes-row-1");
    assert_eq!(texts_of(&cx, "nodes-peer-in")[1], "3.0 KiB");
    click(&mut cx, "nodes-row-0");
    click(&mut cx, "nodes-traffic-lanes-tab");
    click(&mut cx, "nodes-traffic-next");
    click(&mut cx, "nodes-row-1");
    assert_eq!(texts_of(&cx, "nodes-peer-in")[1], "3.0 KiB");
}

#[test]
fn a_member_off_the_tables_page_keeps_its_path_and_its_payload() {
    let (mut cx, _) = opened_over(0, a_page_of_peers_before_the_other_member);
    assert!(texts_of(&cx, "nodes-row-1")[2].ends_with("· direct"));
    click(&mut cx, "nodes-row-0");
    assert_eq!(texts_of(&cx, "nodes-traffic-row-0")[0], "0001");
    click(&mut cx, "nodes-row-1");
    assert_eq!(texts_of(&cx, "nodes-peer-path")[1], "direct");
    assert_eq!(texts_of(&cx, "nodes-peer-in")[1], "2.0 KiB");
}

#[test]
fn storage_is_counted_as_its_pane_opens_and_every_head_observes_the_disk_alone() {
    let (mut cx, heads) = opened(0);
    heads.send(head());
    cx.run_until_parked();
    assert_eq!(
        cx.host().requests::<Tells<tells::Storage>>(),
        vec![observed(); 2],
        "the list shows the disk's meter and has the node count nothing"
    );
    assert!(texts_of(&cx, "nodes-row-0").contains(&"81%".to_owned()));
    click(&mut cx, "nodes-row-0");
    assert_eq!(
        cx.host().requests::<Tells<tells::Storage>>().last(),
        Some(&counted())
    );
    assert!(cx.has_text("82.0 GiB of 100.0 GiB"));
    assert!(shows(&cx, "Data folder (allocated): state 62.0 GiB"));
    assert_eq!(
        texts_of(&cx, "nodes-storage-namespace-0"),
        ["chat", "chat", "12", "1.0 KiB"]
    );
    heads.send(head());
    cx.run_until_parked();
    assert_eq!(
        cx.host().requests::<Tells<tells::Storage>>().last(),
        Some(&observed())
    );
    assert!(cx.has_text("+3.0 GiB"), "{:?}", cx.texts());
    assert!(shows(&cx, "Data folder (allocated): state 62.0 GiB"));
    assert!(!shows(&cx, "at that rate"), "{:?}", cx.texts());
    assert!(cx.find("nodes-storage-namespace-0").is_some());
    click(&mut cx, "nodes-storage-next");
    assert_eq!(
        cx.host().requests::<Tells<tells::Storage>>().last(),
        Some(&storage::Ask {
            namespace_after: Some("chat".into()),
            ..counted()
        })
    );
}

#[test]
fn a_failed_count_is_asked_again_at_each_next_head_and_never_in_a_loop() {
    let (mut cx, heads) = opened(2);
    let counts = |cx: &TestAppContext| {
        let asked = cx.host().requests::<Tells<tells::Storage>>();
        asked.iter().filter(|ask| **ask == counted()).count()
    };
    click(&mut cx, "nodes-row-0");
    assert_eq!(counts(&cx), 1);
    assert_says_the_count_was_refused(&cx);
    heads.send(head());
    cx.run_until_parked();
    assert_eq!(counts(&cx), 2);
    assert_says_the_count_was_refused(&cx);
    heads.send(head());
    cx.run_until_parked();
    assert_eq!(counts(&cx), 3);
    assert!(cx.find("nodes-storage-count-refused").is_none());
    assert!(!shows(&cx, "not counted"));
    assert!(cx.find("nodes-storage-namespace-0").is_some());
}

fn assert_says_the_count_was_refused(cx: &TestAppContext) {
    let said = texts_of(cx, "nodes-storage-count-refused").concat();
    assert!(said.to_lowercase().contains("counting stopped"), "{said}");
    assert!(shows(cx, "not counted"));
    assert!(cx.find("nodes-storage-namespaces").is_none());
}

#[test]
fn a_refused_count_is_asked_again_by_a_press() {
    let (mut cx, _) = opened(1);
    click(&mut cx, "nodes-row-0");
    assert_says_the_count_was_refused(&cx);
    click(&mut cx, "nodes-storage-count-retry");
    assert!(cx.find("nodes-storage-count-refused").is_none());
    assert!(cx.find("nodes-storage-namespace-0").is_some());
}

#[test]
fn storage_comes_whole_once_it_is_counted() {
    let (mut cx, _) = opened(0);
    cx.host().never::<Tells<tells::Storage>>();
    click(&mut cx, "nodes-row-0");
    let split = ["nodes-storage-disk", "nodes-storage-blobs"];
    assert!(cx.find("nodes-storage").is_some());
    assert!(split.iter().all(|bar| cx.find(bar).is_none()));
    serve_storage(&cx, 0, 5);
    cx.host().answer_held::<Tells<tells::Storage>>();
    cx.run_until_parked();
    assert!(split.iter().all(|bar| cx.find(bar).is_some()));
}

#[test]
fn counting_state_again_is_seen_to_go_on_and_says_when_it_was_counted() {
    let (mut cx, _) = opened(0);
    click(&mut cx, "nodes-row-0");
    assert!(shows(&cx, "at height 4,201."));
    cx.host().never::<Tells<tells::Storage>>();
    click(&mut cx, "nodes-storage-refresh");
    assert_eq!(
        cx.host().requests::<Tells<tells::Storage>>().last(),
        Some(&counted())
    );
    assert!(cx.interactivity("nodes-storage-refresh").aria.busy);
    serve_storage(&cx, 0, 5);
    cx.host().answer_held::<Tells<tells::Storage>>();
    cx.run_until_parked();
    assert!(!cx.interactivity("nodes-storage-refresh").aria.busy);
    assert!(shows(&cx, "at height 4,205."));
}

#[test]
fn a_table_of_one_page_has_no_turns() {
    let (mut cx, _) = opened(0);
    click(&mut cx, "nodes-row-0");
    assert!(cx.find("nodes-traffic-row-0").is_some());
    assert!(cx.find("nodes-traffic-next").is_none());
    click(&mut cx, "nodes-traffic-lanes-tab");
    assert!(cx.find("nodes-traffic-next").is_some());
}

#[test]
fn a_node_without_traffic_or_storage_shows_them_unreported_not_zero() {
    let (mut cx, _) = ready();
    click(&mut cx, "nodes-row-0");
    assert!(shows(&cx, say!(this_node_does_not_report)));
    assert!(shows(&cx, say!(this_node_does_not_report_its)));
    assert!(!shows(&cx, "0 B"));
}
