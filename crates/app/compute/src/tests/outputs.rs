//! The blobs runs put, beside files: held under the folder each run kept to, and let go of once a
//! run ends after that folder, or one above it, was removed.
use super::*;

const BUILDS: &str = "/shared/builds";

pub(super) fn with_files() -> World {
    let mut world = world();
    world.chain.seat::<files::Files>(files::PROGRAM);
    registered(&world.chain, PROGRAM);
    offered(&world.chain, OWNER_KEY, NODE, Some(offer(&[], false))).unwrap();
    world
}

fn code(chain: &MockChain, body: &str) -> BlobId {
    chain.put_blob("program", body.as_bytes().to_vec()).unwrap()
}

fn built(world: &World, id: u64, keep: &str, outputs: &[(&str, BlobId)]) {
    let World { chain, agent } = world;
    let op = Op::Run {
        body: br#"{"command":["true"]}"#.to_vec(),
        want: Want { labels: Vec::new() },
        every: 20_000,
        keep: keep.into(),
        deliver: heard_tag(),
        wait: None,
        unclaimed: None,
    };
    ask(chain, *agent, op);
    assert_eq!(handed(chain, id), Some(NODE));
    chain.at(id + 1, 0);
    let log = b"built".to_vec();
    let kept = KeptFiles {
        outcome: Outcome::Passed,
        exit_code: Some(0),
        line: "exit code 0".into(),
        tail: "built".into(),
        files: vec![KeptFile {
            path: format!("{keep}/log"),
            size: log.len() as u64,
            chunks: vec![chain.put_blob(files::CHUNK, log).unwrap()],
            exec: false,
        }],
        outputs: outputs.iter().map(output).collect(),
    };
    let sent = Op::KeptFiles {
        id,
        events: 0,
        kept,
    };
    from_the_node(chain, &sent).unwrap();
    assert!(state(chain, id).is_none(), "run {id} ended");
}

fn output((path, blob): &(&str, BlobId)) -> Output {
    Output {
        path: (*path).into(),
        blob: *blob,
        size: 4,
    }
}

pub(super) fn head(chain: &MockChain) -> Option<BlobId> {
    match chain.query(files::PROGRAM, &files::Query::Head).unwrap() {
        files::Reply::Head(head) => head.map(|row| row.id),
        other => panic!("{other:?}"),
    }
}

fn remove(chain: &MockChain, path: &str) {
    let commit = files::Op::Commit {
        base: head(chain),
        message: "done with it".into(),
        changes: vec![files::Change::Remove { path: path.into() }],
    };
    chain
        .submit(Origin::Signed(OTHER_KEY.to_vec()), files::PROGRAM, &commit)
        .unwrap();
}

#[test]
fn an_output_is_held_while_its_runs_folder_stands_and_let_go_once_one_above_it_is_removed() {
    let world = with_files();
    let chain = &world.chain;
    let wasm = code(chain, "wasm");
    built(&world, 1, "/shared/builds/r1", &[("out.wasm", wasm)]);
    assert!(head(chain).is_some(), "files took the run's log");
    assert_eq!(held(chain), [wasm]);

    built(&world, 2, "/shared/elsewhere", &[]);
    assert_eq!(held(chain), [wasm], "its folder stands");

    remove(chain, BUILDS);
    built(&world, 3, "/shared/elsewhere", &[]);
    assert!(held(chain).is_empty());
}

#[test]
fn a_run_that_keeps_to_an_earlier_runs_folder_takes_the_place_of_the_outputs_it_names_again() {
    let world = with_files();
    let chain = &world.chain;
    let [first, beside, second] = ["first", "beside", "second"].map(|body| code(chain, body));
    let both = [("a.wasm", first), ("b.wasm", beside)];
    built(&world, 1, "/shared/builds/nightly", &both);
    built(&world, 2, "/shared/builds/nightly", &[("a.wasm", second)]);
    assert_eq!(held(chain), [second, beside]);
}

#[test]
fn each_runs_end_looks_at_the_next_two_folders_whether_or_not_it_put_a_blob() {
    let world = with_files();
    let chain = &world.chain;
    for id in 1..=5 {
        let wasm = code(chain, &format!("wasm {id}"));
        let keep = format!("{BUILDS}/r{id}");
        built(&world, id, &keep, &[("out.wasm", wasm)]);
    }
    assert_eq!(held(chain).len(), 5);
    remove(chain, BUILDS);
    let left = [6, 7, 8].map(|id| {
        built(&world, id, "/shared/elsewhere", &[]);
        held(chain).len()
    });
    assert_eq!(left, [3, 1, 0]);
}

#[test]
fn an_output_whose_log_was_not_kept_is_held_until_files_answers_that_its_folder_is_not_there() {
    let mut world = world();
    offered(&world.chain, OWNER_KEY, NODE, Some(offer(&[], false))).unwrap();
    let wasm = code(&world.chain, "wasm");
    built(&world, 1, "/shared/builds/r1", &[("out.wasm", wasm)]);
    built(&world, 2, "/shared/elsewhere", &[]);
    assert_eq!(held(&world.chain), [wasm], "nothing answers for its folder");

    world.chain.seat::<files::Files>(files::PROGRAM);
    built(&world, 3, "/shared/elsewhere", &[]);
    assert!(held(&world.chain).is_empty());
}
