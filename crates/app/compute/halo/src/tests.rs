//! The decisions compute's placed code makes apart from the host: a phase's line, a kept run in the
//! chain's words, what becomes of a run a load left, a run's body read as the steps its halo runs,
//! and a run against a fake host once compute ended it.
use std::cell::Cell;
use std::rc::Rc;

use abi::open::Open;
use abi::role::halo::{self, Content, KeptAs, LineUse, Phase, ProcessAsk, RunOutcome};
use compute::workload::{OUTPUT, Workload};
use compute::{Call, Job, Offer, Op, Outcome};
use program::awaiting::{Step, resume, start};
use program::{BlobId, Called, Error, MockHost, code};
use serde_json::json;
use store::{Map, Set};

use crate::ran::{
    Finish, Left, Pickup, STOPS_FOLLOWED, finish, left, line, put_here, stops, stops_followed,
};
use crate::steps::{self, GIT_LINE, LENT, output_at};
use crate::{ComputeHalo, RESTARTED};

mod fetch;
mod placed;
mod reads;
mod sources;
mod times;
mod used;

fn kept_of(kept: halo::KeptFiles, keep: &str) -> compute::KeptFiles {
    let Finish::Keep(kept) = finish(kept, keep, Pickup::Started) else {
        panic!("a run started here is not queued again");
    };
    kept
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
}

#[test]
fn a_line_of_a_run_says_which_one_it_is_by_its_label_or_the_folder_it_keeps_to() {
    let run = |body: serde_json::Value| compute::Run {
        account: 7,
        body: body.to_string().into_bytes(),
        want: compute::Want::default(),
        every: 0,
        keep: "/shared/x/r1".into(),
    };
    let labelled = run(json!({"command": ["true"], "label": "the wasm of shop"}));
    let bare = run(json!({"command": ["true"]}));
    let running = |run| line(&compute::named(4, run), Phase::Running);
    assert_eq!(running(&labelled), "run 4 (the wasm of shop) is running");
    assert_eq!(running(&bare), "run 4 (/shared/x/r1) is running");
}

#[test]
fn a_run_whose_source_never_came_errored_and_one_whose_command_failed_failed() {
    let ended = |outcome, left: &[&str]| {
        let file = |path: &&str| halo::KeptFile {
            path: (*path).into(),
            size: 0,
            chunks: Vec::new(),
            exec: false,
        };
        let kept = halo::KeptFiles {
            outcome,
            exit_code: Some(128),
            line: "exit code 128".into(),
            tail: String::new(),
            files: left.iter().map(file).collect(),
            outputs: Vec::new(),
            unpacked: Vec::new(),
        };
        kept_of(kept, "/shared/x")
    };
    let unfetched = ended(RunOutcome::Failed, &["log", "unfetched/source"]);
    assert_eq!(unfetched.outcome, Outcome::Errored);
    assert!(
        unfetched.line.starts_with("its source did not come"),
        "{}",
        unfetched.line
    );
    let kept: Vec<&str> = (unfetched.files.iter())
        .map(|file| file.path.as_str())
        .collect();
    assert_eq!(kept, ["/shared/x/log"], "the mark is compute's own");

    let failed = ended(RunOutcome::Failed, &["log", "out/a"]);
    assert_eq!(
        (failed.outcome, failed.line.as_str()),
        (Outcome::Failed, "exit code 128")
    );
    let stopped = ended(RunOutcome::Cancelled, &["unfetched/source"]);
    assert_eq!(stopped.outcome, Outcome::Cancelled);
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
    assert_eq!(put_here(&kept), [log, shared, output]);
}

#[test]
fn a_stop_is_heard_as_its_row_comes_or_stands_and_not_as_it_goes() {
    let key = |id: u64| compute::STOPS.key(&(NODE.to_vec(), id, 9u64));
    let followed = stops_followed("compute", &NODE);
    assert!(key(1).starts_with(&followed.prefixes[0]));
    let changed = |id| halo::Event::Changed {
        id,
        since: 1,
        height: 2,
        writes: vec![(key(4), Some(Vec::new())), (key(5), None)],
    };
    assert_eq!(stops(&changed(followed.id)).unwrap(), Some(vec![(4, 9)]));
    assert_eq!(stops(&changed(halo_queue::FOLLOWED)).unwrap(), None);
    let seeded = halo::Event::Seeded {
        id: followed.id,
        since: 10,
        height: 10,
        entries: vec![(key(4), Vec::new())],
        after: halo::Seeding::Load,
    };
    assert_eq!(stops(&seeded).unwrap(), Some(vec![(4, 9)]));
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

/// Whichever program keeps the repositories here.
const FORGE: &str = "ducktape-industries/forge";
const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";
const BASE: &str = "89abcdef0123456789abcdef0123456789abcdef";

fn offer() -> Offer {
    Offer {
        read: vec!["/usr".into()],
        toolchains: vec![("rust".into(), "/t/rust".into())],
        connect: Some(vec![443]),
    }
}

fn steps_of(run: &Workload, forge: Option<&str>) -> Result<halo::Steps, String> {
    let nothing = halo::Reads::Nothing;
    steps::steps("1-1".into(), run, 7, &offer(), forge, nothing).map(|(steps, _)| steps)
}

fn read(body: serde_json::Value) -> Result<Workload, String> {
    let body = Job::read(body.to_string().as_bytes())?;
    Workload::read(body)
}

#[test]
fn a_body_reads_as_places_a_fetch_per_forge_input_what_was_kept_and_its_command() {
    let chunk = "ab".repeat(32);
    let body = json!({
        "command": ["cargo", "test"],
        "toolchain": "rust",
        "workdir": "core/",
        "env": {"A": "1"},
        "cache": {"line": "core", "writes": false},
        "inputs": [
            {"path": "core", "forge": {"repo": "core", "commit": COMMIT, "depth": 1,
                "target": {"branch": "main", "commit": BASE}}},
            {"path": "./notes/a.md", "chunks": [{"sha256": chunk}]},
        ],
        "keep": {"outputs": "blobs"},
    });
    let run = read(body).unwrap();
    let all = halo::Reads::Everything;
    let (steps, reads) =
        steps::steps("9-1".into(), &run, 7, &offer(), Some(FORGE), all.clone()).unwrap();
    let repositories = halo::Reads::These(vec![FORGE.into()]);
    let own = halo::Reads::Nothing;
    assert_eq!(reads, [repositories, own.clone(), own.clone(), all, own]);
    let lines: Vec<(&str, &str)> = (steps.lines.iter())
        .map(|line| (line.name.as_str(), line.at.as_str()))
        .collect();
    assert_eq!(
        lines,
        [
            ("7 core", "cache"),
            (GIT_LINE, "git"),
            ("fetched sources 7 core", "sources")
        ]
    );
    let places: Vec<&str> = steps
        .places
        .iter()
        .map(|place| place.path.as_str())
        .collect();
    assert_eq!(places, ["work/notes/a.md"]);
    assert!(matches!(steps.places[0].content, Content::Chunks(_)));
    let [fetch, times, sources, main, kept] = &steps.steps[..] else {
        panic!("{:?}", steps.steps);
    };
    let tail = ["work/core", COMMIT, "1", "git/core.git", "main", BASE, ""];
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
    let only_read = |line| LineUse {
        line,
        writes: false,
    };
    let written = LineUse {
        line: 2,
        writes: true,
    };
    for step in [sources, kept] {
        assert_eq!(step.toolchain.as_deref(), Some("rust"));
        assert!(
            step.env.is_empty(),
            "no word of a body reaches a step that writes for others"
        );
        assert_eq!(step.lines, [only_read(0), written]);
    }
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
    for step in [fetch, times, sources, main, kept] {
        assert_eq!(step.lend, [LENT]);
    }
    let keep: Vec<(&str, &KeptAs)> = (steps.keep.iter())
        .map(|keep| (keep.folder.as_str(), &keep.kept))
        .collect();
    let blobs = KeptAs::Blobs {
        kind: OUTPUT.into(),
    };
    assert_eq!(keep, [("out", &blobs), ("unfetched", &KeptAs::Files)]);
    assert_eq!(
        (steps.read, steps.connect),
        (vec!["/usr".to_owned()], Some(vec![443]))
    );
}

#[test]
fn a_run_with_no_cache_writes_its_requesters_own_line_and_one_with_no_forge_input_sees_no_other() {
    let run = read(json!({"command": ["true"]})).unwrap();
    let none = halo::Reads::Nothing;
    let (steps, reads) = steps::steps("1-1".into(), &run, 12, &offer(), Some(FORGE), none).unwrap();
    assert_eq!(reads.len(), steps.steps.len());
    let names: Vec<&str> = steps.lines.iter().map(|line| line.name.as_str()).collect();
    assert_eq!(names, ["12"]);
    let [given, main, kept] = &steps.steps[..] else {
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
    let spaced = input(json!({"repo": "a b", "commit": COMMIT})).unwrap();
    let refused = steps_of(&spaced, Some(FORGE)).unwrap_err();
    assert!(refused.contains("no repository name"), "{refused}");
    let above = input(json!({"repo": "../core", "commit": COMMIT})).unwrap();
    let refused = steps_of(&above, Some(FORGE)).unwrap_err();
    assert!(refused.contains("no repository name"), "{refused}");
    let core = input(json!({"repo": "core", "commit": COMMIT})).unwrap();
    let refused = steps_of(&core, None).unwrap_err();
    assert!(
        refused.contains("no program here keeps repositories"),
        "{refused}"
    );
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
fn everything_a_run_keeps_lands_under_the_folder_its_asker_named() {
    let left = ["log", "out/a", "out/commits", "packs/core/x.pack"];
    let file = |path: &str| halo::KeptFile {
        path: path.into(),
        size: 1,
        chunks: Vec::new(),
        exec: false,
    };
    let kept = halo::KeptFiles {
        outcome: RunOutcome::Passed,
        exit_code: Some(0),
        line: String::new(),
        tail: String::new(),
        files: left.map(file).to_vec(),
        outputs: Vec::new(),
        unpacked: Vec::new(),
    };
    for file in kept_of(kept, "/shared/j/r1/").files {
        assert!(compute::within("/shared/j/r1", &file.path), "{}", file.path);
    }
    assert_eq!(output_at("out/app.tar.gz"), "app.tar.gz");
}

const NODE: [u8; 32] = [3; 32];

const CALLS: Map<u64, (Call, u64)> = Map::new("queue/call/");
const ASSIGNED: Set<(Vec<u8>, u64)> = Set::new("queue/assigned/");

fn call() -> Call {
    let run = compute::Run {
        account: 7,
        body: br#"{"command":["true"]}"#.to_vec(),
        want: compute::Want::default(),
        every: 1_000,
        keep: "/shared/x".into(),
    };
    Call {
        id: 4,
        node: NODE.to_vec(),
        requester: "caller".into(),
        ask: abi::encode(&run),
        delivery: compute::Delivery::Events {
            deliver: Vec::new(),
        },
        assigned: 9,
    }
}

fn stop() -> Vec<u8> {
    compute::STOPS.key(&(NODE.to_vec(), 4u64, 9u64))
}

/// The tag of `StepsThatRead`.
const THAT_READ: u8 = 35;

fn computer() -> halo_role::Computer {
    halo_role::Computer {
        key: NODE.to_vec(),
        owner: Some(7),
        since: 1,
        beside: None,
        runs: None,
        lent: Open::of(&halo_role::Lent {
            share: Open::of(&halo_role::Share::default()),
            most: None,
            anyone: abi::open::Later(false),
        }),
    }
}

struct Node {
    waits: Vec<halo::Waited>,
    ends_at_wait: Option<usize>,
    /// The run is over on chain once so many ops of its landed.
    ends_at_land: Option<usize>,
    refuses: Option<&'static str>,
    held: Rc<Cell<bool>>,
    waited: usize,
    stopped: usize,
    landed: Vec<Op>,
    assigned: Call,
    said: Vec<Op>,
    taken: Vec<BlobId>,
    /// How many ops had landed as it ended its custody.
    landed_as_taken: Option<usize>,
    handed: Option<Call>,
    runs_on: bool,
    disk_free: Option<u64>,
    /// What this halo counts, none for one from before halos counted that.
    in_use: Option<halo::InUse>,
    row: Option<compute::Use>,
    /// What compute answers later of this computer, and the block it is asked at.
    then: Option<compute::ComputerUse>,
    asked_at: Option<u64>,
    /// What compute answers that the run reads, of one that never began here.
    reads: Option<Result<Option<halo::Reads>, Error>>,
    /// Whether this halo holds a step to what it reads.
    knows_reads: bool,
    began: Vec<ProcessAsk>,
}

impl Node {
    fn running(waits: Vec<halo::Waited>) -> Node {
        Node {
            waits,
            ends_at_wait: None,
            ends_at_land: None,
            refuses: None,
            held: Rc::new(Cell::new(true)),
            waited: 0,
            stopped: 0,
            landed: Vec::new(),
            assigned: call(),
            said: Vec::new(),
            taken: Vec::new(),
            landed_as_taken: None,
            handed: None,
            runs_on: false,
            disk_free: None,
            in_use: None,
            row: None,
            then: None,
            asked_at: None,
            reads: None,
            knows_reads: true,
            began: Vec::new(),
        }
    }

    fn waits_for(&self, asked: &Called) -> bool {
        let waited = |ask: ProcessAsk| matches!(ask, ProcessAsk::NextFiles { .. });
        self.runs_on
            && asked.target == halo::PROCESS
            && waited(abi::decode(&asked.payload).unwrap())
    }

    fn processed(&mut self, ask: ProcessAsk) -> Vec<u8> {
        let started = halo::Started {
            id: 1,
            pid: 0,
            log: None,
        };
        match ask {
            ProcessAsk::Held { .. } => abi::encode(&Some(started).filter(|_| self.reads.is_none())),
            begun @ (ProcessAsk::Steps(_) | ProcessAsk::StepsThatRead { .. }) => {
                self.began.push(begun);
                abi::encode(&started)
            }
            ProcessAsk::NextFiles { .. } => {
                self.waited += 1;
                if self.ends_at_wait == Some(self.waited) {
                    self.held.set(false);
                }
                abi::encode(&self.waits.remove(0))
            }
            ProcessAsk::Stop { .. } => {
                self.stopped += 1;
                abi::encode(&None::<halo::Stopped>)
            }
            ProcessAsk::Used => abi::encode(&Open::of(self.in_use.as_ref().unwrap())),
            other => panic!("{other:?}"),
        }
    }

    fn answered(&mut self, call: &Called) -> Result<Vec<u8>, Error> {
        match call.target.as_str() {
            halo::PLACEMENT => Ok(abi::encode(&halo::Placement {
                id: 1,
                node: NODE.to_vec(),
                program: compute::PROGRAM.into(),
                code: BlobId::Sha256([0; 32]),
                grants: Vec::new(),
                folder: None,
                by: 0,
                since: 0,
            })),
            halo::PROCESS => Ok(self.processed(abi::decode(&call.payload).unwrap())),
            halo::HALO_COUNTED => Ok(abi::encode(&Open::of(&halo::HaloCounted {
                disk_free: self.disk_free,
                ..halo::HaloCounted::default()
            }))),
            halo::PROCESS_TAKES => {
                let used = abi::encode(&ProcessAsk::Used)[0];
                let used = self.in_use.iter().map(|_| used);
                let takes: Vec<u8> = used.chain(self.knows_reads.then_some(THAT_READ)).collect();
                Ok(abi::encode(&takes))
            }
            halo::QUERY => {
                let ask: halo::QueryAsk = abi::decode(&call.payload).unwrap();
                assert_eq!(ask.program, MockHost::role(abi::role::HALO));
                Ok(abi::encode(&halo_role::Reply::Computers {
                    computers: self.reads.iter().map(|_| Open::of(&computer())).collect(),
                    next: None,
                }))
            }
            halo::QUERY_AT => {
                let ask: halo::QueryAt = abi::decode(&call.payload).unwrap();
                self.asked_at = Some(ask.height);
                if ask.query == abi::encode(&compute::Query::RunReads { id: 4 }) {
                    let reads = self.reads.clone().unwrap();
                    return reads.map(|reads| abi::encode(&compute::Reply::RunReads(reads)));
                }
                let items = self.then.iter().map(Open::of).collect();
                Ok(abi::encode(&compute::Reply::Uses(compute::PageResponse {
                    height: ask.height,
                    items,
                    next: None,
                })))
            }
            halo::LAND => {
                let (to, op): (String, Vec<u8>) = abi::decode(&call.payload).unwrap();
                assert_eq!(to, compute::PROGRAM);
                self.landed.push(abi::decode(&op).unwrap());
                if self.ends_at_land == Some(self.landed.len()) {
                    self.held.set(false);
                }
                match self.refuses {
                    Some(why) => Err(Error::new(code::INVALID_INPUT, why)),
                    None => Ok(Vec::new()),
                }
            }
            halo::SUBMIT => {
                let (to, op): (String, Vec<u8>) = abi::decode(&call.payload).unwrap();
                if to == compute::PROGRAM {
                    self.said.push(abi::decode(&op).unwrap());
                    if let (Some(why), Some(Op::Requeue { .. })) = (self.refuses, self.said.last())
                    {
                        return Err(Error::new(code::INVALID_INPUT, why));
                    }
                    return Ok(Vec::new());
                }
                let blob::contract::Op::Taken { blobs } = abi::decode(&op).unwrap() else {
                    panic!("a run ends its custody of what it put");
                };
                self.taken.extend(blobs);
                self.landed_as_taken = Some(self.landed.len());
                Ok(Vec::new())
            }
            other => panic!("compute asked {other}"),
        }
    }

    fn adopts(&mut self) -> Result<(), Error> {
        self.hears(&halo::Event::Seeded {
            id: halo_queue::FOLLOWED,
            since: 10,
            height: 11,
            entries: (std::iter::once(4).chain(self.handed.iter().map(|call| call.id)))
                .map(|id: u64| (ASSIGNED.key(&(NODE.to_vec(), id)), Vec::new()))
                .collect(),
            after: halo::Seeding::Load,
        })
    }

    fn is_asked_to_stop(&mut self) -> Result<(), Error> {
        self.held.set(false);
        self.hears(&halo::Event::Changed {
            id: STOPS_FOLLOWED,
            since: 10,
            height: 11,
            writes: vec![(stop(), Some(Vec::new()))],
        })
    }

    fn hears(&mut self, event: &halo::Event) -> Result<(), Error> {
        let host = MockHost::default();
        let held = self.held.clone();
        let assigned = self.assigned.clone();
        let handed = self.handed.clone();
        let used = self.row.clone();
        let rows = Box::new(move |_, asked: &[u8]| {
            let asked: abi::Scan = abi::decode(asked).unwrap();
            let new = handed
                .as_ref()
                .filter(|call| asked.lo == CALLS.key(&call.id));
            let row = match (held.get(), asked.lo) {
                (_, key) if new.is_some() => new.map(|call| halo::Row {
                    key,
                    value: abi::encode(&(call, 1u64)),
                }),
                (true, key) if key == CALLS.key(&4u64) => Some(halo::Row {
                    key,
                    value: abi::encode(&(&assigned, 1u64)),
                }),
                (_, key) if key == compute::USES.key(&NODE.to_vec()) => {
                    used.as_ref().map(|used| halo::Row {
                        key,
                        value: abi::encode(used),
                    })
                }
                (false, key) if key == stop() => Some(halo::Row {
                    key,
                    value: Vec::new(),
                }),
                _ => None,
            };
            let rows = row.into_iter().collect();
            Ok(abi::encode(&halo::Rows { rows, next: None }))
        });
        host.borrow_mut()
            .siblings
            .insert(compute::PROGRAM.into(), rows);
        let env = || {
            let mut env = MockHost::env(compute::PROGRAM);
            env.roles = MockHost::roles_with(forge_trait::NAME, FORGE);
            env
        };
        let mut step = start::<ComputeHalo>(host.exec(env()), &abi::encode(event));
        let mut calls = Vec::new();
        loop {
            let parked = match step {
                Step::Done(done) => return done,
                Step::Parked(parked) => parked,
            };
            calls.extend(host.take_calls());
            let Some(next) = calls.iter().position(|asked| !self.waits_for(asked)) else {
                return Ok(());
            };
            let asked = calls.remove(next);
            let answer = self.answered(&asked);
            step = resume(parked, env(), asked.ticket, answer);
        }
    }
}

fn kept() -> halo::Waited {
    let log = halo::KeptFile {
        path: "log".into(),
        size: 3,
        chunks: vec![BlobId::Sha256([5; 32])],
        exec: false,
    };
    kept_with(vec![log])
}

fn kept_with(files: Vec<halo::KeptFile>) -> halo::Waited {
    halo::Waited::KeptFiles(halo::KeptFiles {
        outcome: RunOutcome::Passed,
        exit_code: Some(0),
        line: "exit code 0".into(),
        tail: String::new(),
        files,
        outputs: Vec::new(),
        unpacked: Vec::new(),
    })
}

fn of_chunks(sizes: impl IntoIterator<Item = usize>) -> Vec<halo::KeptFile> {
    let file = |(n, chunks): (usize, usize)| halo::KeptFile {
        path: format!("out/{n}"),
        size: n as u64,
        chunks: vec![BlobId::Sha256([n as u8; 32]); chunks],
        exec: false,
    };
    sizes.into_iter().enumerate().map(file).collect()
}

/// The sizes of what each op that landed kept, which tell the files of `of_chunks` apart.
fn sent(node: &Node) -> Vec<Vec<u64>> {
    let files = |op: &Op| match op {
        Op::KeptPart {
            id: 4,
            assigned: 9,
            files,
        } => files.iter().map(|file| file.size).collect(),
        Op::KeptFiles { id: 4, kept, .. } => kept.files.iter().map(|file| file.size).collect(),
        other => panic!("{other:?}"),
    };
    node.landed.iter().map(files).collect()
}

#[test]
fn a_run_that_left_many_files_sends_them_in_parts_and_the_last_with_its_end() {
    let mut node = Node::running(vec![kept_with(of_chunks([1; 250]))]);
    node.adopts().unwrap();
    let parts = sent(&node);
    let lengths: Vec<usize> = parts.iter().map(Vec::len).collect();
    assert_eq!(lengths, [100, 100, 50]);
    assert_eq!(parts.concat(), Vec::from_iter(0..250));
    assert!(matches!(node.landed.last(), Some(Op::KeptFiles { .. })));
    assert_eq!(
        node.landed_as_taken,
        Some(3),
        "its blobs are its own till then"
    );
    assert_eq!(node.said, []);

    let mut few = Node::running(vec![kept_with(of_chunks([1; 100]))]);
    few.adopts().unwrap();
    assert!(matches!(&few.landed[..], [Op::KeptFiles { .. }]));
}

#[test]
fn a_file_of_more_chunks_than_a_part_has_room_for_goes_in_a_part_of_its_own() {
    let mut node = Node::running(vec![kept_with(of_chunks([1, 500, 1, 0]))]);
    node.adopts().unwrap();
    assert_eq!(sent(&node), [vec![0], vec![1], vec![2, 3]]);
}

#[test]
fn a_run_cancelled_between_two_parts_sends_no_more_and_its_custody_ends() {
    let mut node = Node::running(vec![kept_with(of_chunks([1; 250]))]);
    node.ends_at_land = Some(1);
    node.adopts().unwrap();
    assert_eq!(node.landed.len(), 1);
    assert_eq!(node.landed_as_taken, Some(1));
    assert_eq!(node.said, []);
}

#[test]
fn a_run_whose_part_compute_refuses_sends_no_more_and_ends_saying_why() {
    let mut node = Node::running(vec![kept_with(of_chunks([1; 250]))]);
    node.refuses = Some("no such run");
    node.adopts().unwrap();
    assert_eq!(node.landed.len(), 1);
    assert!(matches!(
        &node.said[..],
        [Op::Events(_), Op::End { id: 4, .. }]
    ));
    assert_eq!(node.landed_as_taken, Some(1));
}

#[test]
fn a_run_cancelled_while_its_node_waits_on_it_is_stopped_and_says_and_keeps_nothing_after() {
    let mut node = Node::running(vec![
        halo::Waited::Phase(Phase::Running),
        halo::Waited::Phase(Phase::Keeping),
        kept(),
    ]);
    node.ends_at_wait = Some(2);
    node.adopts().unwrap();
    assert_eq!(node.stopped, 1);
    assert_eq!(node.said.len(), 1, "what it said before the end");
    assert_eq!(node.landed.len(), 0);
    assert_eq!(node.taken, [BlobId::Sha256([5; 32])]);
}

#[test]
fn a_run_handed_as_a_load_takes_up_a_running_one_is_answered_without_waiting_for_it() {
    let mut node = Node::running(Vec::new());
    node.runs_on = true;
    node.handed = Some(Call {
        id: 5,
        assigned: 11,
        ..call()
    });
    node.adopts().unwrap();
    let [Op::Events(said), Op::End { id: 5, .. }] = &node.said[..] else {
        panic!("{:?}", node.said);
    };
    let said = String::from_utf8(said[0].data.clone()).unwrap();
    assert!(said.starts_with("event: refused"), "{said}");
}

#[test]
fn a_run_cancelled_while_its_node_was_away_is_stopped_when_the_node_hears_the_row() {
    let mut node = Node::running(vec![halo::Waited::Phase(Phase::Running), kept()]);
    node.is_asked_to_stop().unwrap();
    assert_eq!(node.stopped, 1);
    assert!(node.said.is_empty());
    assert_eq!(node.landed.len(), 1, "it tells compute the run is stopped");
    assert_eq!(node.taken, [BlobId::Sha256([5; 32])]);
}

#[test]
fn a_run_whose_kept_files_compute_refuses_ends_saying_why_and_its_custody_ends() {
    let mut node = Node::running(vec![kept()]);
    node.refuses = Some("files takes no such path");
    node.adopts().unwrap();
    assert_eq!(node.taken, [BlobId::Sha256([5; 32])]);
    let [Op::Events(said), Op::End { id: 4, .. }] = &node.said[..] else {
        panic!("{:?}", node.said);
    };
    let said = String::from_utf8(said[0].data.clone()).unwrap();
    assert!(said.starts_with("event: refused"), "{said}");
    assert!(said.contains("files takes no such path"), "{said}");
}

#[test]
fn a_run_that_is_over_leaves_word_of_the_disk_and_one_its_halo_counts_none_for_leaves_none() {
    let mut node = Node::running(vec![kept()]);
    node.disk_free = Some(9_000);
    node.adopts().unwrap();
    assert_eq!(node.landed.len(), 1);
    assert_eq!(node.said, [Op::DiskFree { free: 9_000 }]);
    let mut full = Node::running(vec![kept()]);
    full.refuses = Some("files takes no such path");
    full.disk_free = Some(0);
    full.adopts().unwrap();
    assert_eq!(full.said.last(), Some(&Op::DiskFree { free: 0 }));
    let mut older = Node::running(vec![kept()]);
    older.adopts().unwrap();
    assert_eq!(older.said, []);
}
