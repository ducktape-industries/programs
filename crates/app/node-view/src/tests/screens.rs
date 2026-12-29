//! The Nodes screens for the design canvas, light and dark: a network like the design's (five
//! validators, three residents) on a desktop with the network, this node and a peer picked, and on
//! a phone the list and each page.
use super::*;
use abi::open::Open;
use node_wire::tells::{SlowBlock, SlowBlocksAsk, SlowBlocksPage};
use node_wire::{storage, traffic};
use view::testing::{Screen, export_screens};

const HEIGHT: u64 = 4295;
const VALIDATORS: usize = 5;
const MEMBERS: usize = 8;
const GIB: u64 = 1 << 30;

fn key(index: usize) -> Vec<u8> {
    (0..32u32)
        .map(|byte| (byte * 151 + index as u32 * 89 + 36) as u8)
        .collect()
}

fn sheet_status() -> NodeStatus {
    NodeStatus {
        chain_id: "testkit".into(),
        time: 1_790_121_600_000,
        block_time_ms: 1000,
        epoch_length: 64,
        height: HEIGHT,
        tip: [0xb2; 32],
        root: [0x41; 32],
        epoch: 67,
        identity: key(0),
        contract: 1,
    }
}

fn sheet_valset(cx: &TestAppContext) {
    let members = (0..MEMBERS)
        .map(|index| {
            let (port, role) = match index < VALIDATORS {
                true => (44571 + index, valset::Role::Validator),
                false => (44581 + index - VALIDATORS, valset::Role::Resident),
            };
            membership(&key(index), &format!("127.0.0.1:{port}"), role)
        })
        .collect();
    serve_set(cx, (0..VALIDATORS).map(key).collect(), members);
    serve_identity(cx, Vec::new(), Vec::new());
}

const SIGNED: [Option<u64>; VALIDATORS] = [
    Some(HEIGHT),
    Some(HEIGHT - 1),
    Some(HEIGHT - 12),
    Some(HEIGHT - 2),
    Some(3871),
];

fn sheet_network() -> Network {
    Network {
        height: HEIGHT,
        members: (0..MEMBERS)
            .map(|index| PeerStatus {
                key: key(index),
                signed: SIGNED.get(index).copied().flatten(),
            })
            .collect(),
    }
}

fn sheet_facts(page: FactsAsk) -> FactsPage {
    let end = page.before.unwrap_or(HEIGHT + 1);
    let mut time = 1_790_121_000_000;
    let mut blocks: Vec<Facts> = (end.saturating_sub(u64::from(page.limit))..end)
        .map(|height| {
            time += 1000 + (height % 7) * 40 + if height % 23 == 0 { 800 } else { 0 };
            Facts {
                height,
                time,
                id: [height as u8; 32],
                parent: [height.wrapping_sub(1) as u8; 32],
                txs: (2 + height % 9) as u32,
                ..Facts::default()
            }
        })
        .filter(|block| block.height % 31 != 0)
        .collect();
    blocks.reverse();
    FactsPage {
        blocks,
        listed_from: Some(0),
    }
}

fn sheet_slow(ask: SlowBlocksAsk) -> Result<SlowBlocksPage, Error> {
    let last = ask.before.unwrap_or(HEIGHT + 1) - 1;
    let blocks = (ask.since..=last)
        .filter(|height| height % 23 == 0)
        .map(|height| SlowBlock {
            height,
            total_ms: 1400 + height % 5 * 60,
            executing_ms: 600,
            committing_ms: 500,
            verifying_ms: 150,
            ..Default::default()
        })
        .map(|block| Open::of(&block))
        .collect();
    Ok(SlowBlocksPage {
        observed_at_ms: 1_790_121_600_000,
        node_started_at_ms: 1_790_100_000_000,
        node_started_at_height: 4000,
        tip_height: last,
        block_time_ms: 1000,
        oldest_remembered: Some(4100),
        blocks,
        next_before: None,
    })
}

fn sheet_traffic(_: traffic::Ask) -> Result<traffic::Page, Error> {
    let counts = |sent: u64, received: u64| traffic::HaloCounts {
        bytes_sent: sent,
        bytes_received: received,
        streams_opened: 12,
        streams_active: 3,
        ..Default::default()
    };
    let peers: Vec<usize> = (1..MEMBERS).collect();
    Ok(traffic::Page {
        node_key: key(0),
        observed_at_ms: 1_790_121_600_000,
        node_started_at_ms: 1_790_100_000_000,
        node_started_at_height: 4000,
        tip_height: HEIGHT,
        halo: traffic::HaloPage {
            total: counts(150 * GIB, 140 * GIB),
            rows: peers
                .iter()
                .map(|index| traffic::HaloRow {
                    key: traffic::HaloKey {
                        lane: "blocks".into(),
                        peer: key(*index),
                    },
                    counts: counts(*index as u64 * 5 * GIB, *index as u64 * 4 * GIB),
                })
                .collect(),
            next: None,
        },
        peers: traffic::PeerPage {
            total: peers.len() as u64,
            rows: peers
                .iter()
                .map(|index| traffic::Peer {
                    status: PeerStatus {
                        key: key(*index),
                        signed: SIGNED.get(*index).copied().flatten(),
                    },
                    local: false,
                    paths: Some(match index % 3 {
                        0 => vec![traffic::PeerPath::Relayed],
                        _ => vec![traffic::PeerPath::Direct],
                    }),
                })
                .collect(),
            next: None,
        },
        blobs: traffic::BlobTransfers {
            fetching: Default::default(),
            serving: Default::default(),
        },
        http: Default::default(),
        egress: traffic::EgressPage {
            total: Default::default(),
            rows: vec![],
            next: None,
        },
    })
}

pub(super) fn sheet_storage(ask: storage::Ask) -> Result<storage::Page, Error> {
    let counted = ask.namespace_limit > 0;
    let namespace = |name: &str, keys: u64, bytes: u64| storage::Namespace {
        namespace: name.into(),
        programs: vec![name.into()],
        keys,
        key_bytes: bytes / 10,
        value_bytes: bytes - bytes / 10,
    };
    Ok(storage::Page {
        node_key: key(0),
        observed_at_ms: 1_790_121_600_000,
        tip_height: HEIGHT,
        disk: Some(storage::Disk {
            total_bytes: 1800 * GIB,
            free_bytes: 1388 * GIB,
            available_bytes: 1300 * GIB,
        }),
        workspace: vec![storage::WorkspaceEntry {
            name: "state".into(),
            allocated_bytes: Some(324 * GIB),
        }],
        blobs: storage::BlobLog {
            segments: 400,
            segment_bytes: 100 * GIB,
            live_bytes: 96 * GIB,
            dead_bytes: 3 * GIB,
            records: 2_100_000,
            framed_files: 12,
            framed_bytes: GIB,
        },
        namespaces: storage::NamespacePage {
            total: 3,
            rows: match counted {
                true => vec![
                    namespace("chat", 812_400, 3 * GIB),
                    namespace("files", 604_118, 2 * GIB),
                    namespace("forge", 201_330, GIB),
                ],
                false => vec![],
            },
            next: None,
        },
    })
}

fn sheet(touch: bool) -> TestAppContext {
    let mut cx = TestAppContext::new();
    let _heads = cx.host().stream::<ChainHeads>();
    cx.host().handle::<ChainStatus>(|()| Ok(sheet_status()));
    cx.host().handle::<ChainFacts>(|page| Ok(sheet_facts(page)));
    cx.host().handle::<Tells<tells::SlowBlocks>>(sheet_slow);
    cx.host().handle::<Tells<tells::Traffic>>(sheet_traffic);
    cx.host().handle::<Tells<tells::Storage>>(sheet_storage);
    cx.host()
        .handle::<Tells<tells::Network>>(|()| Ok(sheet_network()));
    sheet_valset(&cx);
    no_computers(&cx);
    no_storages(&cx);
    cx.open::<Nodes>();
    cx.simulate_touch(touch);
    cx.run_until_parked();
    cx
}

fn pressed(mut cx: TestAppContext, id: &str) -> TestAppContext {
    click(&mut cx, id);
    cx
}

fn laid(mut cx: TestAppContext, width: f32) -> TestAppContext {
    for chart in ["interval", "count", "throughput", "processing"] {
        let sensor = format!("history-{chart}-sensor");
        if cx.find(&sensor).is_some() {
            cx.simulate_bounds(&sensor, (0., 0.), (width, 118.));
        }
    }
    cx.run_until_parked();
    cx
}

fn open(state: &str) -> TestAppContext {
    match state {
        "network" => laid(sheet(false), 339.),
        "this-node" => pressed(sheet(false), "nodes-row-0"),
        "peer" => pressed(sheet(false), "nodes-row-2"),
        "phone-list" => sheet(true),
        "phone-network" => laid(pressed(sheet(true), "nodes-network"), 281.),
        "phone-this-node" => pressed(sheet(true), "nodes-row-0"),
        "phone-peer" => pressed(sheet(true), "nodes-row-2"),
        "loading" => {
            let mut cx = TestAppContext::new();
            cx.host().never::<ChainStatus>();
            cx.host().never::<Tells<tells::Network>>();
            cx.host().never::<Tells<tells::Traffic>>();
            cx.host().never::<Tells<tells::Storage>>();
            cx.host().never::<Query<Valset>>();
            cx.host().never::<Query<halo_contract::Contract>>();
            cx.host().never::<Query<blobs_contract::Contract>>();
            cx.open::<Nodes>();
            cx.run_until_parked();
            cx
        }
        other => panic!("no screen {other}"),
    }
}

const fn screen(name: &'static str, state: &'static str, touch: bool, height: u32) -> Screen {
    let width = if touch { 390 } else { 1280 };
    Screen {
        name,
        state,
        width,
        height,
        touch,
    }
}

const SCREENS: [Screen; 8] = [
    screen("desktop-network", "network", false, 1250),
    screen("desktop-this-node", "this-node", false, 1000),
    screen("desktop-peer", "peer", false, 800),
    screen("desktop-loading", "loading", false, 800),
    screen("phone-list", "phone-list", true, 1000),
    screen("phone-network", "phone-network", true, 1900),
    screen("phone-this-node", "phone-this-node", true, 1500),
    screen("phone-peer", "phone-peer", true, 844),
];

#[test]
fn export_node_screens() {
    export_screens(
        "NODE_SCREEN_EXPORT",
        "node-screens",
        &SCREENS,
        open,
        |frame| serde_json::to_vec(frame).unwrap(),
    );
}

#[test]
fn every_screen_opens() {
    for screen in SCREENS {
        let cx = open(screen.state);
        assert!(cx.find("nodes").is_some(), "{}", screen.name);
    }
}
