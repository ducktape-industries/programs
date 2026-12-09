//! The decisions compute's placed code makes apart from the host: a phase's line, a kept run in the
//! chain's words and a snapshot id read from a run's body.
use abi::role::halo::{self, Phase, RunOutcome};
use compute::Outcome;
use program::BlobId;
use serde_json::json;

use crate::inputs::blob_of;
use crate::ran::{alive, asked, kept_of, line, put_here};

#[test]
fn a_run_goes_as_the_confined_ask_until_its_owner_names_folders_it_writes() {
    let confined = halo::Confined {
        name: "7-1".into(),
        requester: 21,
        workload: b"{}".to_vec(),
        read: vec!["/usr".into()],
        toolchains: Vec::new(),
        connect: Some(vec![443]),
        packs: compute::PACKS.into(),
    };
    let alone = asked(confined.clone(), Vec::new());
    assert_eq!(alone, halo::ProcessAsk::Confined(confined.clone()));
    let write = vec!["/private/var/folders/ab/cdef/T".to_owned()];
    let writing = asked(confined.clone(), write.clone());
    let expected = halo::ConfinedWriting { confined, write };
    assert_eq!(writing, halo::ProcessAsk::ConfinedWriting(expected));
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
fn what_a_node_put_for_a_run_is_every_kept_chunk_and_output_once() {
    let log = BlobId::Sha256([1; 32]);
    let shared = BlobId::Sha256([2; 32]);
    let output = BlobId::Sha256([3; 32]);
    let chunks = |path: &str, chunks: Vec<BlobId>| halo::Chunks {
        path: path.into(),
        size: 1,
        chunks,
    };
    let kept = halo::Kept {
        outcome: RunOutcome::Passed,
        exit_code: Some(0),
        line: "exit code 0".into(),
        tail: String::new(),
        changes: vec![
            chunks("/shared/x/log", vec![log, shared]),
            chunks("/shared/x/out/a", vec![shared]),
        ],
        outputs: vec![halo::Output {
            path: "app.tar.gz".into(),
            blob: output,
            size: 1,
        }],
        unpacked: Vec::new(),
    };
    assert_eq!(put_here(&kept_of(kept)), [log, shared, output]);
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
