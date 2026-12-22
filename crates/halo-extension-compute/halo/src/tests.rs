//! The decisions compute's placed code makes apart from the host: a phase's line, a kept run in the
//! chain's words, a snapshot id read from a run's body, what becomes of a run a load left, and a
//! run's body read as the steps its halo runs.
use abi::role::halo::{self, Content, KeptAs, LineUse, Phase, RunOutcome};
use compute::{Offer, Outcome};
use program::BlobId;
use serde_json::json;

use crate::RESTARTED;
use crate::inputs::blob_of;
use crate::ran::{Left, cancelled, kept_of, left, line, put_here, stopping_followed};
use crate::steps::{self, GIT_LINE, LENT, OUTPUT, Workload, kept_at, output_at};

mod sources;
mod times;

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
        files: vec![file("log", false), file("out/run.sh", true)],
        outputs: Vec::new(),
        unpacked: Vec::new(),
    };
    let read = kept_of(kept, "/shared/x");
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
        files: vec![file("log", vec![log, shared]), file("out/a", vec![shared])],
        outputs: vec![halo::Output {
            path: "app.tar.gz".into(),
            blob: output,
            size: 1,
        }],
        unpacked: Vec::new(),
    };
    assert_eq!(put_here(&kept_of(kept, "/shared/x")), [log, shared, output]);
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
fn a_cancel_is_heard_as_its_row_comes_and_not_as_it_goes() {
    let key = |id: u64| compute::STOPPING.key(&id);
    let followed = stopping_followed("compute");
    assert!(key(1).starts_with(&followed.prefixes[0]));
    let changed = halo::Event::Changed {
        id: followed.id,
        since: 1,
        height: 2,
        writes: vec![(key(4), Some(Vec::new())), (key(5), None)],
    };
    assert_eq!(cancelled(&changed).unwrap(), Some(vec![4]));
    let assigned = halo::Event::Changed {
        id: halo_queue::FOLLOWED,
        since: 1,
        height: 2,
        writes: Vec::new(),
    };
    assert_eq!(cancelled(&assigned).unwrap(), None);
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

const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";
const BASE: &str = "89abcdef0123456789abcdef0123456789abcdef";

fn offer() -> Offer {
    Offer {
        read: vec!["/usr".into()],
        toolchains: vec![("rust".into(), "/t/rust".into())],
        connect: Some(vec![443]),
    }
}

fn read(body: serde_json::Value) -> Result<Workload, String> {
    Workload::read(&body)
}

#[test]
fn a_body_reads_as_places_a_fetch_per_forge_input_what_was_kept_its_command_and_a_pack_step() {
    let chunk = "ab".repeat(32);
    let body = json!({
        "command": ["cargo", "test"],
        "toolchain": "rust",
        "workdir": "core/",
        "env": {"A": "1"},
        "cache": {"line": "core", "writes": false},
        "inputs": [
            {"path": "core", "forge": {"repo": "core", "commit": COMMIT, "depth": 1,
                "target": {"branch": "main", "commit": BASE}, "pack": [{"sha256": chunk}]}},
            {"path": "./notes/a.md", "chunks": [{"sha256": chunk}]},
        ],
        "keep": {"outputs": "blobs"},
    });
    let run = read(body).unwrap();
    let steps = steps::steps("9-1".into(), &run, 7, &offer()).unwrap();
    let lines: Vec<(&str, &str)> = (steps.lines.iter())
        .map(|line| (line.name.as_str(), line.at.as_str()))
        .collect();
    assert_eq!(
        lines,
        [
            ("7 core", "cache"),
            (GIT_LINE, "git"),
            ("sources 7 core", "sources")
        ]
    );
    let places: Vec<&str> = steps
        .places
        .iter()
        .map(|place| place.path.as_str())
        .collect();
    assert_eq!(places, ["handed/0.pack", "work/notes/a.md"]);
    assert!(matches!(steps.places[1].content, Content::Chunks(_)));
    let [fetch, times, sources, main, pack] = &steps.steps[..] else {
        panic!("{:?}", steps.steps);
    };
    let tail = [
        "work/core",
        COMMIT,
        "1",
        "git/core.git",
        "handed/0.pack",
        "main",
        BASE,
        "",
    ];
    assert_eq!(&fetch.argv[..2], ["sh", "-c"]);
    assert_eq!(&fetch.argv[4..], tail);
    let link = "duck://${DUCKTAPE_NETWORK}/@ducktape-industries/forge/core";
    assert_eq!(fetch.env, [("FORGE_URL".to_owned(), link.to_owned())]);
    assert!(fetch.argv[2].contains("url=$FORGE_URL"));
    assert_eq!(
        fetch.lines,
        [LineUse {
            line: 1,
            writes: true
        }]
    );
    assert_eq!(times.argv[4..], ["work/core"]);
    assert_eq!(times.lines, main.lines);
    assert_eq!(sources.toolchain.as_deref(), Some("rust"));
    assert_eq!(sources.env, [("A".to_owned(), "1".to_owned())]);
    let only_read = |line| LineUse {
        line,
        writes: false,
    };
    assert_eq!(sources.lines, [only_read(0), only_read(2)]);
    assert_eq!(main.argv, ["cargo", "test"]);
    assert_eq!(main.workdir.as_deref(), Some("work/core"));
    assert_eq!(main.toolchain.as_deref(), Some("rust"));
    assert_eq!(
        main.lines,
        [only_read(0)],
        "a command sees its build line alone"
    );
    let env: Vec<(&str, &str)> = (main.env.iter())
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect();
    let set = [
        ("A", "1"),
        ("OUT", "${TREE}/out"),
        ("WORK", "${TREE}/work"),
        ("CACHE", "${TREE}/cache"),
    ];
    assert_eq!(env, set);
    assert!(
        pack.lines.is_empty(),
        "no step but a fetch sees the git line"
    );
    for step in [fetch, times, sources, main, pack] {
        assert_eq!(step.lend, [LENT]);
    }
    let keep: Vec<(&str, &KeptAs)> = (steps.keep.iter())
        .map(|keep| (keep.folder.as_str(), &keep.kept))
        .collect();
    let blobs = KeptAs::Blobs {
        kind: OUTPUT.into(),
    };
    assert_eq!(keep, [("out", &blobs), ("packs", &KeptAs::Files)]);
    assert_eq!(
        (steps.read, steps.connect),
        (vec!["/usr".to_owned()], Some(vec![443]))
    );
}

#[test]
fn a_run_with_no_cache_writes_its_requesters_own_line_and_one_with_no_forge_input_sees_no_other() {
    let run = read(json!({"command": ["true"]})).unwrap();
    let steps = steps::steps("1-1".into(), &run, 12, &offer()).unwrap();
    let names: Vec<&str> = steps.lines.iter().map(|line| line.name.as_str()).collect();
    assert_eq!(names, ["12"]);
    let [given, main, kept, _pack] = &steps.steps[..] else {
        panic!("{:?}", steps.steps);
    };
    for step in [given, main, kept] {
        let build = LineUse {
            line: 0,
            writes: true,
        };
        assert_eq!(step.lines, [build]);
    }
    assert_eq!(main.workdir.as_deref(), Some("work"));
    assert!(steps.places.is_empty());
}

#[test]
fn an_input_in_or_above_another_is_refused_so_none_lands_in_a_repositorys_git_folder() {
    let chunk = "ab".repeat(32);
    let forge = json!({"path": "app", "forge": {"repo": "app", "commit": COMMIT}});
    let config = json!({"path": "app/.git/config", "chunks": [{"sha256": chunk}]});
    let refused = read(json!({"command": ["true"], "inputs": [forge, config]})).unwrap_err();
    assert!(refused.contains("overlap"), "{refused}");
    let twice = json!({"path": "./a", "blob": {"sha256": chunk}});
    let again = json!({"path": "a/", "blob": {"sha256": chunk}});
    assert!(read(json!({"command": ["true"], "inputs": [twice, again]})).is_err());
    let up = json!({"path": "../x", "blob": {"sha256": chunk}});
    let refused = read(json!({"command": ["true"], "inputs": [up]})).unwrap_err();
    assert!(refused.contains("outside"), "{refused}");
}

#[test]
fn no_text_of_a_body_reaches_git_as_an_option() {
    let input = |forge: serde_json::Value| {
        read(json!({"command": ["true"], "inputs": [{"path": "x", "forge": forge}]}))
    };
    assert!(input(json!({"repo": "core", "commit": "0123"})).is_err());
    assert!(input(json!({"repo": "core", "commit": COMMIT.to_uppercase()})).is_err());
    assert!(input(json!({"repo": "a b", "commit": COMMIT})).is_err());
    assert!(input(json!({"repo": "core", "commit": COMMIT, "depth": 0})).is_err());
    let branch = |name: &str| json!({"repo": "core", "commit": COMMIT, "target": {"branch": name, "commit": BASE}});
    assert!(input(branch("-x")).is_err());
    assert!(input(branch("a..b")).is_err());
    assert!(input(branch("main")).is_ok());
    assert!(read(json!({"command": []})).is_err());
    assert!(read(json!({"command": ["true"], "env": {"A=B": "1"}})).is_err());
}

#[test]
fn keep_outputs_reads_as_files_or_blobs_of_a_kind() {
    let kept = |keep: serde_json::Value| read(json!({"command": ["true"], "keep": keep}));
    assert_eq!(kept(json!(null)).unwrap().outputs, KeptAs::Files);
    let program = KeptAs::Blobs {
        kind: "program".into(),
    };
    assert_eq!(kept(json!({"kind": "program"})).unwrap().outputs, program);
    assert!(kept(json!({"outputs": "files", "kind": "program"})).is_err());
    assert!(kept(json!({"outputs": "zip"})).is_err());
}

#[test]
fn a_steps_runs_kept_paths_land_under_its_keep_and_its_packs_where_compute_keeps_packs() {
    assert_eq!(kept_at("/shared/j/r1/", "log", true), "/shared/j/r1/log");
    assert_eq!(
        kept_at("/shared/j/r1", "out/a/b", true),
        "/shared/j/r1/out/a/b"
    );
    let pack = format!("packs/core/{COMMIT}.pack");
    assert_eq!(
        kept_at("/shared/j/r1", &pack, true),
        format!("{}/core/{COMMIT}.pack", compute::PACKS)
    );
    assert_eq!(
        kept_at("/shared/j/r1", "packs/core/x.pack", true),
        "/shared/j/r1/packs/core/x.pack"
    );
    assert_eq!(output_at("out/app.tar.gz"), "app.tar.gz");
}

fn kept_run(outcome: RunOutcome, paths: &[&str]) -> halo::KeptFiles {
    let file = |path: &&str| halo::KeptFile {
        path: (*path).into(),
        size: 1,
        chunks: Vec::new(),
        exec: false,
    };
    halo::KeptFiles {
        outcome,
        exit_code: None,
        line: String::new(),
        tail: String::new(),
        files: paths.iter().map(file).collect(),
        outputs: Vec::new(),
        unpacked: Vec::new(),
    }
}

#[test]
fn only_a_passed_run_whose_pack_step_ran_last_writes_where_compute_keeps_packs() {
    let pack = format!("packs/core/{COMMIT}.pack");
    let kept = |outcome| {
        let read = kept_of(kept_run(outcome, &["out/a", pack.as_str()]), "/shared/k");
        read.files
            .into_iter()
            .map(|file| file.path)
            .collect::<Vec<_>>()
    };
    let shared = format!("{}/core/{COMMIT}.pack", compute::PACKS);
    assert_eq!(
        kept(RunOutcome::Passed),
        ["/shared/k/out/a".to_owned(), shared]
    );
    let own = format!("/shared/k/{pack}");
    for outcome in [
        RunOutcome::Failed,
        RunOutcome::Errored,
        RunOutcome::Cancelled,
    ] {
        assert_eq!(kept(outcome), ["/shared/k/out/a".to_owned(), own.clone()]);
    }
    let script = steps::steps(
        "1-1".into(),
        &read(json!({"command": ["true"]})).unwrap(),
        1,
        &offer(),
    )
    .unwrap();
    let packing = &script.steps.last().unwrap().argv[2];
    assert!(
        packing.starts_with("rm -rf packs && mkdir packs\n"),
        "the pack step keeps nothing the command left in packs: {packing}"
    );
}
