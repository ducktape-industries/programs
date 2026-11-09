//! The decisions compute's placed code makes apart from the host: which claimed runs a head starts,
//! which a load cuts, the room an offer has, a phase's line, a kept run in the chain's words and a
//! snapshot id read from a run's body.
use abi::role::halo::{self, Phase, RunOutcome};
use compute::{Delivery, Offer, Outcome, Row};
use program::BlobId;
use serde_json::json;

use crate::inputs::blob_of;
use crate::ran::{alive, kept_of, line};
use crate::{due, left, room};

fn assigned(id: u64, assigned: u64) -> Row {
    Row {
        id,
        requester: "harness".into(),
        ask: Vec::new(),
        node: vec![7; 32],
        delivery: Delivery::Events { deliver: vec![1] },
        assigned,
        expiry: Default::default(),
    }
}

fn ids(rows: Vec<Row>) -> Vec<u64> {
    rows.into_iter().map(|row| row.id).collect()
}

#[test]
fn a_head_starts_the_runs_claimed_since_the_last_and_a_load_cuts_the_ones_before_it() {
    let rows = || vec![assigned(1, 3), assigned(2, 5), assigned(3, 6)];
    assert_eq!(ids(due(rows(), 3, 5)), [2]);
    assert_eq!(ids(due(rows(), 5, 6)), [3]);
    assert_eq!(ids(left(rows(), 5)), [1, 2]);
}

#[test]
fn an_offer_has_room_for_its_capacity_less_the_runs_it_holds() {
    let offer = Offer {
        labels: Vec::new(),
        reserved: false,
        capacity: 2,
        read: Vec::new(),
        toolchains: Vec::new(),
        connect: None,
        cache_bound: None,
    };
    assert_eq!(room(&offer, 0), 2);
    assert_eq!(room(&offer, 2), 0);
    assert_eq!(room(&offer, 3), 0);
}

#[test]
fn a_kept_run_reads_in_the_chains_words() {
    let kept = halo::Kept {
        outcome: RunOutcome::Failed,
        exit_code: Some(2),
        line: "exit code 2".into(),
        tail: "last".into(),
        changes: vec![halo::Chunks {
            path: "/shared/x/log".into(),
            size: 3,
            chunks: vec![BlobId::Sha256([1; 32])],
        }],
        outputs: Vec::new(),
        unpacked: Vec::new(),
    };
    let read = kept_of(kept);
    assert_eq!(read.outcome, Outcome::Failed);
    assert_eq!(read.changes[0].path, "/shared/x/log");
    assert_eq!(line(4, Phase::Placing), "run 4 places its inputs");
}

#[test]
fn a_snapshot_id_reads_as_hex_or_as_its_variant() {
    let hex = "ab".repeat(32);
    assert_eq!(blob_of(&json!(hex)).unwrap(), BlobId::Sha256([0xab; 32]));
    assert_eq!(
        blob_of(&json!({ "sha256": hex })).unwrap(),
        BlobId::Sha256([0xab; 32])
    );
    assert!(blob_of(&json!("ab")).is_err());
    assert!(blob_of(&json!({ "md5": hex })).is_err());
}

#[test]
fn a_beat_carries_the_logs_size_and_last_line_once_the_host_read_them() {
    let logged = halo::Waited::Logged {
        bytes: 12,
        line: "Compiling x".into(),
    };
    let said = alive(3, logged);
    assert_eq!(said["log"]["bytes"], 12);
    assert_eq!(said["log"]["line"], "Compiling x");
    assert!(alive(3, halo::Waited::Beat)["log"].is_null());
}
