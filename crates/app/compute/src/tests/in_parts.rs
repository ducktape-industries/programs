//! A run that left more files than go in at once: its node sends them in parts, beside files, and
//! the run ends whole, refused in the middle, cancelled in the middle or handed out again.
use super::outputs::{head, with_files};
use super::*;

const HANDED_AT: u64 = 1;

fn asked() -> World {
    let world = with_files();
    run(&world.chain, world.agent, &[]);
    let Some(State::Handed { call, .. }) = state(&world.chain, 1) else {
        panic!("the run is at its node")
    };
    assert_eq!(call.assigned, HANDED_AT);
    world.chain.at(2, 0);
    world
}

fn left(chain: &MockChain, path: &str) -> KeptFile {
    let bytes = path.as_bytes().to_vec();
    KeptFile {
        path: path.into(),
        size: bytes.len() as u64,
        chunks: vec![chain.put_blob(files::CHUNK, bytes).unwrap()],
        exec: false,
    }
}

fn part(chain: &MockChain, paths: &[&str]) -> Op {
    Op::KeptPart {
        id: 1,
        assigned: HANDED_AT,
        files: paths.iter().map(|path| left(chain, path)).collect(),
    }
}

fn last(chain: &MockChain, paths: &[&str]) -> Op {
    let kept = KeptFiles {
        outcome: Outcome::Passed,
        exit_code: Some(0),
        line: "exit code 0".into(),
        tail: String::new(),
        files: paths.iter().map(|path| left(chain, path)).collect(),
        outputs: Vec::new(),
    };
    Op::KeptFiles {
        id: 1,
        events: 0,
        kept,
    }
}

fn stand(chain: &MockChain, paths: &[&str]) -> Vec<bool> {
    let paths = paths.iter().map(|path| (*path).to_owned()).collect();
    match chain
        .query(files::PROGRAM, &files::Query::Entries { paths })
        .unwrap()
    {
        files::Reply::Entries(entries) => entries.iter().map(Option::is_some).collect(),
        other => panic!("{other:?}"),
    }
}

fn last_word(chain: &MockChain) -> Value {
    let (name, said) = data(caller(chain).1.last().unwrap());
    assert_eq!(name, "ended");
    said
}

fn rows_of_parts(chain: &MockChain) -> usize {
    let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
    PARTS_IN.all(&ctx).unwrap().len()
}

#[test]
fn a_run_goes_on_until_its_last_part_is_in_and_ends_with_the_folder_that_holds_them_all() {
    let World { chain, .. } = asked();
    from_the_node(&chain, &part(&chain, &["/shared/x/log", "/shared/x/out/a"])).unwrap();
    let first = head(&chain);
    assert_eq!(
        stand(&chain, &["/shared/x/log", "/shared/x/out/a"]),
        [true; 2]
    );
    assert!(state(&chain, 1).is_some(), "it ends with its last part");

    from_the_node(&chain, &part(&chain, &["/shared/x/out/b"])).unwrap();
    from_the_node(&chain, &last(&chain, &["/shared/x/out/c"])).unwrap();
    assert!(state(&chain, 1).is_none());
    let said = last_word(&chain);
    assert_eq!(said["outcome"], "passed");
    assert_ne!(head(&chain), first);
    assert_eq!(said["kept"]["snapshot"], json!(Id(head(&chain).unwrap())));
    let all = ["/shared/x/out/a", "/shared/x/out/b", "/shared/x/out/c"];
    assert_eq!(stand(&chain, &all), [true; 3]);
    assert_eq!(rows_of_parts(&chain), 0);
}

#[test]
fn a_part_comes_from_the_runs_own_node_for_the_attempt_it_was_handed() {
    let World { chain, .. } = asked();
    let sent = part(&chain, &["/shared/x/out/a"]);
    let stranger = chain
        .submit(Origin::Signed(RESERVED.to_vec()), PROGRAM, &sent)
        .unwrap_err();
    assert_eq!(stranger.code, code::UNAUTHORIZED);
    let Op::KeptPart { files, .. } = sent else {
        unreachable!()
    };
    let before = Op::KeptPart {
        id: 1,
        assigned: HANDED_AT - 1,
        files,
    };
    let late = from_the_node(&chain, &before).unwrap_err();
    assert_eq!(late.code, code::WRONG_STATE);
    assert_eq!(stand(&chain, &["/shared/x/out/a"]), [false]);
}

#[test]
fn once_files_refuses_a_part_no_later_one_goes_in_and_the_run_that_passed_did_not() {
    let outside = "/shared/elsewhere/a";
    let ends = |before: &[&str]| {
        let World { chain, .. } = asked();
        for path in before {
            from_the_node(&chain, &part(&chain, &[*path])).unwrap();
        }
        from_the_node(&chain, &part(&chain, &["/shared/x/out/b", outside])).unwrap();
        from_the_node(&chain, &part(&chain, &["/shared/x/out/c"])).unwrap();
        from_the_node(&chain, &last(&chain, &["/shared/x/log"])).unwrap();
        let later = [
            "/shared/x/out/b",
            "/shared/x/out/c",
            "/shared/x/log",
            outside,
        ];
        assert_eq!(stand(&chain, &later), [false; 4]);
        assert_eq!(rows_of_parts(&chain), 0);
        let said = last_word(&chain);
        assert_eq!(said["outcome"], "errored");
        assert!(said["kept"].is_null());
        said["line"].as_str().unwrap().to_owned()
    };
    let line = ends(&[]);
    let nothing = "its log and out were not kept in /shared/x: /shared/elsewhere/a is outside";
    assert!(line.contains(nothing), "{line}");
    let line = ends(&["/shared/x/out/a"]);
    let some =
        "its log and out were kept only in part in /shared/x: /shared/elsewhere/a is outside";
    assert!(line.contains(some), "{line}");
}

#[test]
fn a_run_cancelled_between_two_parts_ends_there_and_says_that_part_of_it_stays() {
    let World { chain, agent } = asked();
    from_the_node(&chain, &part(&chain, &["/shared/x/out/a"])).unwrap();
    ask(&chain, agent, Op::Cancel { id: 1 });
    let said = last_word(&chain);
    assert_eq!(said["outcome"], "cancelled");
    let line = said["line"].as_str().unwrap();
    assert!(
        line.ends_with("part of what it left was already written and is not taken out"),
        "{line}"
    );
    from_the_node(&chain, &part(&chain, &["/shared/x/out/b"])).unwrap_err();
    assert_eq!(
        stand(&chain, &["/shared/x/out/a", "/shared/x/out/b"]),
        [true, false]
    );
    assert_eq!(rows_of_parts(&chain), 0);
}

#[test]
fn a_run_handed_out_again_is_not_refused_for_what_its_attempt_before_sent() {
    let World { chain, .. } = asked();
    from_the_node(&chain, &part(&chain, &["/shared/elsewhere/a"])).unwrap();
    let why = "its halo lost it".to_owned();
    from_the_node(&chain, &Op::Requeue { id: 1, why }).unwrap();
    let Some(State::Handed { call, .. }) = state(&chain, 1) else {
        panic!("it is handed out again")
    };
    assert_eq!(call.assigned, 2);
    chain.at(3, 0);
    from_the_node(&chain, &last(&chain, &["/shared/x/log"])).unwrap();
    assert_eq!(last_word(&chain)["outcome"], "passed");
    assert_eq!(stand(&chain, &["/shared/x/log"]), [true]);
}

fn change(chain: &MockChain, change: files::Change) {
    let commit = files::Op::Commit {
        base: head(chain),
        message: "beside the run".into(),
        changes: vec![change],
    };
    chain
        .submit(Origin::Signed(OTHER_KEY.to_vec()), files::PROGRAM, &commit)
        .unwrap();
}

#[test]
fn sending_the_parts_again_after_a_reload_works_also_as_somebody_writes_elsewhere() {
    let World { chain, .. } = asked();
    let first = part(&chain, &["/shared/x/out/a"]);
    from_the_node(&chain, &first).unwrap();
    change(
        &chain,
        files::Change::Mkdir {
            path: "/shared/y".into(),
        },
    );
    from_the_node(&chain, &first).unwrap();
    from_the_node(&chain, &last(&chain, &["/shared/x/log"])).unwrap();
    assert_eq!(last_word(&chain)["outcome"], "passed");
    assert_eq!(
        stand(&chain, &["/shared/x/out/a", "/shared/x/log", "/shared/y"]),
        [true; 3]
    );
}

#[test]
fn no_snapshot_is_said_to_hold_all_the_files_if_somebody_took_out_one_already_in() {
    let World { chain, .. } = asked();
    let path = "/shared/x/out/a";
    from_the_node(&chain, &part(&chain, &[path])).unwrap();
    change(&chain, files::Change::Remove { path: path.into() });
    from_the_node(&chain, &last(&chain, &["/shared/x/log"])).unwrap();
    let said = last_word(&chain);
    assert!(said["kept"].is_null());
    assert_eq!(said["outcome"], "errored");
    assert!(
        said["line"]
            .as_str()
            .unwrap()
            .contains("/shared/x changed between two parts"),
        "{said}"
    );
    assert_eq!(stand(&chain, &[path, "/shared/x/log"]), [false; 2]);
}

#[test]
fn a_commit_files_refuses_ends_the_run_at_its_last_part_without_writing_more() {
    let World { chain, .. } = asked();
    let path = "/shared/x/out/a";
    from_the_node(&chain, &part(&chain, &[path, path])).unwrap();
    assert!(state(&chain, 1).is_some());
    from_the_node(&chain, &last(&chain, &["/shared/x/log"])).unwrap();
    assert_eq!(last_word(&chain)["outcome"], "errored");
    assert_eq!(stand(&chain, &[path, "/shared/x/log"]), [false; 2]);
    assert_eq!(rows_of_parts(&chain), 0);
}

#[test]
fn a_run_lost_between_parts_says_what_was_written_and_forgets_its_attempt() {
    let World { chain, .. } = asked();
    let path = "/shared/x/out/a";
    from_the_node(&chain, &part(&chain, &[path])).unwrap();
    unplaced(&chain, &NODE);
    let lost = Op::Lost {
        node: NODE.to_vec(),
        limit: 10,
    };
    chain
        .submit(Origin::Signed(OTHER_KEY.to_vec()), PROGRAM, &lost)
        .unwrap();
    let (_, heard) = caller(&chain);
    let mut notes = heard.iter().map(data);
    assert!(notes.any(|(name, event)| {
        name == "note"
            && event["line"]
                .as_str()
                .is_some_and(|line| line.contains("already written"))
    }));
    assert_eq!(stand(&chain, &[path]), [true]);
    assert_eq!(rows_of_parts(&chain), 0);
}
