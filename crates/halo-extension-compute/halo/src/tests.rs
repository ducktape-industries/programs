//! The decisions compute's placed code makes apart from the host: a phase's line, a kept run in the
//! chain's words, a snapshot id read from a run's body and what becomes of a run a load left.
use abi::role::halo::{self, Phase, RunOutcome};
use compute::Outcome;
use program::BlobId;
use serde_json::json;

use crate::RESTARTED;
use crate::inputs::blob_of;
use crate::ran::{Left, alive, asked, kept_of, left, line, put_here, starts};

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
fn a_kept_run_reads_in_the_chains_words_each_file_executable_as_the_run_left_it() {
    let file = |path: &str, exec| halo::KeptFile {
        path: path.into(),
        size: 3,
        chunks: vec![BlobId::Sha256([1; 32])],
        exec,
    };
    let kept = halo::KeptFiles {
        outcome: RunOutcome::Failed,
        exit_code: Some(2),
        line: "exit code 2".into(),
        tail: "last".into(),
        files: vec![
            file("/shared/x/log", false),
            file("/shared/x/out/run.sh", true),
        ],
        outputs: Vec::new(),
        unpacked: Vec::new(),
    };
    let read = kept_of(kept);
    assert_eq!(read.outcome, Outcome::Failed);
    let modes: Vec<(&str, bool)> = (read.files.iter())
        .map(|file| (file.path.as_str(), file.exec))
        .collect();
    assert_eq!(
        modes,
        [("/shared/x/log", false), ("/shared/x/out/run.sh", true)]
    );
    assert_eq!(line(4, Phase::Placing), "run 4 places its inputs");
}

#[test]
fn what_a_node_put_for_a_run_is_every_kept_chunk_and_output_once() {
    let log = BlobId::Sha256([1; 32]);
    let shared = BlobId::Sha256([2; 32]);
    let output = BlobId::Sha256([3; 32]);
    let file = |path: &str, chunks: Vec<BlobId>| halo::KeptFile {
        path: path.into(),
        size: 1,
        chunks,
        exec: false,
    };
    let kept = halo::KeptFiles {
        outcome: RunOutcome::Passed,
        exit_code: Some(0),
        line: "exit code 0".into(),
        tail: String::new(),
        files: vec![
            file("/shared/x/log", vec![log, shared]),
            file("/shared/x/out/a", vec![shared]),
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

#[test]
fn a_run_an_earlier_load_left_is_waited_on_if_held_started_if_it_never_ran_here_else_requeued() {
    let started = halo::Started {
        id: 7,
        pid: 0,
        log: None,
    };
    assert_eq!(left(Ok(Some(started)), true), Left::Held(7));
    assert_eq!(left(Ok(None), false), Left::Unstarted);
    assert_eq!(left(Ok(None), true), Left::Lost(RESTARTED.to_owned()));
}

#[test]
fn an_admitted_call_starts_unless_the_halo_already_holds_its_run() {
    let started = halo::Started {
        id: 7,
        pid: 0,
        log: None,
    };
    assert!(!starts(&Ok(Some(started))));
    assert!(starts(&Ok(None)));
}
