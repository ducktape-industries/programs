//! forge-ci and the program that runs its checks, by the `runner` trait alone: what a run is made of, and each way one ends: reported, refused, let go of without a word, withdrawn, or nobody
//! to offer it.
use crate::common;
use common::*;
use runner::{Branch, Cache, Input};

const ON_MACHINE: &str = r#"
[on]
push = ["main"]

[[jobs]]
id = "build"
runs-on = ["fast"]
image = "rust-1.96.1"
steps = ["make", "make check"]
env = {LEVEL = "2"}
outputs = "program"

[[jobs]]
id = "lint"
runs-on = []
keep = "files"
steps = ["make lint"]
"#;

const NIGHTLY_ON_MACHINE: &str = r#"
[on]
push = ["main"]

[[jobs]]
id = "build"
runs-on = []
steps = ["make"]
"#;

/// The op a run's words begin with.
const TOLD: u8 = 16;

fn at_machine(check: u64) -> Option<String> {
    Some(format!("{MACHINE}/run/{check}"))
}

#[test]
fn a_job_that_names_no_account_is_offered_whole_to_the_program_ci_names() {
    let mut world = World::new();
    let commit = world.main_with(ON_MACHINE).to_hex();
    let build = world.check(&commit, "build");
    assert_eq!(build.state, State::Running);
    assert_eq!(build.claimant, Some(MACHINE_ACCOUNT));
    assert_eq!(build.at, at_machine(build.id));

    let checkout = Input {
        path: REPO.into(),
        from: From::Forge {
            repo: REPO.into(),
            commit: commit.clone(),
            depth: 1,
            beside: None,
        },
    };
    let expected = CheckOffer {
        check: build.id,
        repo: REPO.into(),
        commit: commit.clone(),
        workflow: "ci.toml".into(),
        job: "build".into(),
        attempt: 1,
        runs_on: vec!["fast".into()],
        toolchain: Some("rust-1.96.1".into()),
        folder: REPO.into(),
        steps: vec!["make".into(), "make check".into()],
        env: vec![("LEVEL".into(), "2".into())],
        inputs: vec![checkout],
        keep: format!(
            "/home/{}/checks/{REPO}/{commit}/ci/build-{}",
            forge_ci::PROGRAM,
            build.id
        ),
        outputs: Keep::Blobs {
            kind: Some("program".into()),
        },
        cache: Cache {
            line: format!("{REPO}/ci/build refs/heads/main"),
            writes: true,
        },
        ahead: false,
        first: Later(false),
        with: Later(String::new()),
    };
    assert_eq!(world.offer("build"), expected);
    assert_eq!(world.offer("lint").outputs, Keep::Files);
    assert_eq!(
        world.ask(&Query::Offer { check: build.id }),
        Reply::Offer(Some(expected.into()))
    );

    world.machine(&ToldMachine::Say(passed(build.id)));

    assert_eq!(world.check_by_id(build.id).state, State::Passed);
    assert_eq!(
        world.status(&commit, "ci.toml#build"),
        Some(CheckState::Passed)
    );
    assert_eq!(
        world.ask(&Query::Offer { check: build.id }),
        Reply::Offer(None)
    );
}

#[test]
fn a_check_is_run_as_one_script_of_its_steps_whose_outputs_ci_holds() {
    let mut world = World::new();
    let commit = world.main_with(ON_MACHINE).to_hex();
    let build = world.offer("build");
    let runs = world.handed();
    let run = runs.iter().find(|run| run.keep == build.keep);
    let run = run.expect("the build's run");
    assert_eq!(run.labels, ["fast"]);

    let job: serde_json::Value = serde_json::from_slice(&run.job).unwrap();
    let script = "set -e\nexport NEEDS=\"$WORK/needs\"\ncd \"$WORK\"/'project'\n\
                  printf '%s\\n' '$ make'\nmake\nprintf '%s\\n' '$ make check'\nmake check\n";
    let expected = serde_json::json!({
        "label": format!("check {} {REPO}/ci/build", build.check),
        "toolchain": "rust-1.96.1",
        "command": ["sh", "-c", script],
        "env": {"LEVEL": "2"},
        "inputs": [
            {"path": REPO, "forge": {"repo": REPO, "commit": commit, "depth": 1}},
        ],
        "keep": {"outputs": "handed", "kind": "program"},
        "cache": {"line": format!("{REPO}/ci/build refs/heads/main"), "writes": true},
    });
    assert_eq!(job, expected);
}

fn told_of_the_build(world: &World) -> serde_json::Value {
    let build = world.offer("build");
    let runs = world.handed();
    let run = runs.iter().find(|run| run.keep == build.keep);
    serde_json::from_slice(&run.expect("the build's run").job).unwrap()
}

fn with_words(file: &str, words: &str) -> String {
    file.replace(
        "steps = [\"make\"]",
        &format!("steps = [\"make\"]\nwith = {words}"),
    )
}

#[test]
fn a_file_a_protected_branch_holds_tells_the_runner_what_forge_ci_has_no_word_for() {
    let mut world = World::new();
    let plain = told_of_the_build(&{
        let mut world = World::new();
        world.main_with(NIGHTLY_ON_MACHINE);
        world
    });
    world.main_with(&with_words(
        NIGHTLY_ON_MACHINE,
        "{ reads = { these = [\"bakery/orders\"] } }",
    ));

    let mut told = told_of_the_build(&world);
    let reads = told.as_object_mut().unwrap().remove("reads");
    assert_eq!(reads, Some(serde_json::json!({"these": ["bakery/orders"]})));
    let but_the_commit = |told: &serde_json::Value| {
        let mut told = told.clone();
        told["inputs"] = serde_json::Value::Null;
        told
    };
    assert_eq!(but_the_commit(&told), but_the_commit(&plain));
}

#[test]
fn what_a_change_writes_there_is_told_nobody_until_it_is_merged() {
    let mut world = World::new();
    let on_change = NIGHTLY_ON_MACHINE.replace("push = [\"main\"]", "change = [\"opened\"]");
    let base = world.commit(&[], &[]);
    let wanting = with_words(&on_change, "{ reads = \"everything\" }");
    let topic = world.commit(&[base], &[("ci.toml", &wanting)]);
    world.push(None, base, "main");
    world.push(None, topic, "topic");

    world.open("topic");

    assert_eq!(world.offer("build").with, Later(String::new()));
    assert_eq!(told_of_the_build(&world).get("reads"), None);
}

#[test]
fn a_check_handed_over_in_words_from_before_the_runner_trait_runs_again_as_new_code_lands() {
    let mut world = World::new();
    let commit = world.main_with(NIGHTLY_ON_MACHINE).to_hex();
    let first = world.check(&commit, "build").id;
    let row = [b"checks/".as_slice(), &first.to_be_bytes()].concat();
    let words = [vec![TOLD], abi::encode(&first)].concat();
    let ci = world.chain.host(forge_ci::PROGRAM);
    let is_words = |bytes: &[u8]| bytes == words;
    let kept = ci.borrow().state[&row].clone();
    let at = kept.windows(words.len()).position(is_words).unwrap();
    let mut kept = kept;
    kept[at] = TOLD + 5;
    ci.borrow_mut().state.insert(row, kept);

    let lands = || {
        let older = BlobId::Sha256([7; 32]);
        world.chain.upgrade(forge_ci::PROGRAM, older).unwrap();
        world.settle();
    };
    lands();
    assert_eq!(world.check_by_id(first).state, State::Superseded);
    let mut going = world.checks(&commit);
    going.retain(|check| check.state == State::Running);
    let [again] = going.try_into().unwrap();
    assert_eq!((again.job.as_str(), again.attempt), ("build", 2));

    lands();
    assert_eq!(world.check_by_id(again.id).state, State::Running);
    world.machine(&ToldMachine::Say(passed(again.id)));
    let passed = Some(CheckState::Passed);
    assert_eq!(world.status(&commit, "ci.toml#build"), passed);
}

#[test]
fn an_offer_its_runner_refuses_or_lets_go_of_ends_errored_with_why() {
    let mut world = World::new();
    let nowhere = NIGHTLY_ON_MACHINE.replace("runs-on = []", "runs-on = [\"moon\"]");
    let first = world.main_with(&nowhere);
    let refused = world.check(&first.to_hex(), "build");
    assert_eq!(refused.state, State::Errored);
    assert_eq!(refused.summary, "no machine carries moon");
    assert_eq!(
        world.status(&first.to_hex(), "ci.toml#build"),
        Some(CheckState::Errored)
    );

    let second = world.next_main(first, NIGHTLY_ON_MACHINE);
    let check = world.check(&second.to_hex(), "build").id;
    world.machine(&ToldMachine::LetGo { check });

    let dropped = world.check_by_id(check);
    assert_eq!(dropped.state, State::Errored);
    assert_eq!(
        dropped.summary,
        "its runner let it go without saying how it ended"
    );
}

#[test]
fn a_check_nobody_can_be_asked_to_run_ends_and_hides_no_other_from_its_account() {
    const BUILD_PACK_AND_LINT: &str = r#"
[on]
push = ["main"]

[[jobs]]
id = "build"
runs-on = ["mac"]
runners = [4]
steps = ["make"]

[[jobs]]
id = "pack"
runs-on = ["mac"]
runners = [4]
needs = ["build"]
steps = ["pack"]

[[jobs]]
id = "lint"
runs-on = ["mac"]
runners = [4]
steps = ["make lint"]
"#;
    let mut world = World::new();
    let commit = world.main_with(BUILD_PACK_AND_LINT).to_hex();
    let build = world.check(&commit, "build").id;
    world.claim(build);
    let outside = CheckOutput {
        path: "../code".into(),
        blob: world.chain.put_blob("code", b"code".to_vec()).unwrap(),
        size: 4,
    };
    let report = Op::Report {
        check: build,
        ended: Ended::Passed,
        summary: "ok".into(),
        log: None,
        outputs: vec![outside],
    };
    world.mac(&report).unwrap();

    let pack = world.check(&commit, "pack");
    assert_eq!(pack.state, State::Errored);
    assert!(
        pack.summary.contains("would land outside needs/build"),
        "{}",
        pack.summary
    );
    assert_eq!(world.waiting_for_mac(), [world.check(&commit, "lint").id]);
}

#[test]
fn a_claim_and_a_report_keep_the_bytes_a_runner_outside_the_network_writes() {
    let hex = |op: &Op| -> String {
        let bytes = abi::encode(op);
        bytes.iter().map(|byte| format!("{byte:02x}")).collect()
    };
    let claim = Op::Claim { check: 7, at: None };
    assert_eq!(hex(&claim), "03070000000000000000");
    let report = Op::Report {
        check: 7,
        ended: Ended::Passed,
        summary: "done".into(),
        log: None,
        outputs: vec![CheckOutput {
            path: "app.dmg".into(),
            blob: BlobId::Sha256([0xab; 32]),
            size: 5,
        }],
    };
    let blob = "ab".repeat(32);
    let expected = format!(
        "0407000000000000000004000000646f6e650001000000070000006170702e646d6700{blob}0500000000000000"
    );
    assert_eq!(hex(&report), expected);
}

#[test]
fn with_no_program_named_a_job_that_names_no_account_errs_saying_so() {
    let mut world = World::with(None);
    world.enroll().unwrap();
    let commit = world.main_with(ON_MACHINE).to_hex();
    for job in ["build", "lint"] {
        let check = world.check(&commit, job);
        assert_eq!(check.state, State::Errored);
        assert!(
            check.summary.contains("has no program at the runner role"),
            "{}",
            check.summary
        );
    }
}

#[test]
fn a_program_named_that_does_not_run_here_errs_the_check_it_would_take() {
    let mut world = World::with(Some("gone"));
    world.chain.register("gone", 906);
    world.enroll().unwrap();
    let commit = world.main_with(NIGHTLY_ON_MACHINE).to_hex();
    let check = world.check(&commit, "build");
    assert_eq!(check.state, State::Errored);
    assert!(!check.summary.is_empty());
}

#[test]
fn a_check_a_newer_run_ends_is_withdrawn_from_its_runner_whose_late_word_is_refused() {
    let mut world = World::new();
    let latest = NIGHTLY_ON_MACHINE.replace("[on]", "[on]\nsupersede = 'latest'");
    let first = world.main_with(&latest);
    let old = world.check(&first.to_hex(), "build").id;
    let second = world.next_main(first, &latest);

    let withdrawn = Asked::Withdrawn { check: old };
    assert!(world.asked().contains(&withdrawn));
    let late = ToldMachine::Say(passed(old));
    let refused = world.by(OWNER.0, MACHINE, &late).unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE);

    assert_eq!(world.check_by_id(old).state, State::Superseded);
    assert_eq!(
        world.status(&first.to_hex(), "ci.toml#build"),
        Some(superseded_by(second))
    );
    assert_eq!(world.check(&second.to_hex(), "build").state, State::Running);
}

#[test]
fn a_check_no_machine_has_yet_gives_way_to_the_next_push() {
    let mut world = World::new();
    let busy = NIGHTLY_ON_MACHINE.replace("runs-on = []", "runs-on = [\"busy\"]");
    let first = world.main_with(&busy);
    let old = world.check(&first.to_hex(), "build");
    assert_eq!(old.state, State::Queued);

    let second = world.next_main(first, &busy);

    assert_eq!(world.check_by_id(old.id).state, State::Superseded);
    let withdrawn = Asked::Withdrawn { check: old.id };
    assert!(world.asked().contains(&withdrawn));
    assert_eq!(world.check(&second.to_hex(), "build").state, State::Queued);
}

#[test]
fn a_check_its_runner_has_goes_on_where_cis_code_changes() {
    let mut world = World::new();
    let commit = world.main_with(NIGHTLY_ON_MACHINE).to_hex();
    let build = world.check(&commit, "build").id;

    world.chain.cancel_parked(forge_ci::PROGRAM);
    world.settle();
    assert_eq!(world.check_by_id(build).state, State::Running);

    world.machine(&ToldMachine::Say(passed(build)));
    assert_eq!(world.check_by_id(build).state, State::Passed);
}

#[test]
fn only_the_runner_a_check_went_to_says_how_it_ended() {
    let mut world = World::new();
    let commit = world.main_with(NIGHTLY_ON_MACHINE).to_hex();
    let build = world.check(&commit, "build").id;
    let refused = world.mac(&passed(build)).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    assert_eq!(world.check_by_id(build).state, State::Running);

    let mut world = World::new();
    let commit = world.main_with(BUILD).to_hex();
    let build = world.check(&commit, "build").id;
    let unclaimed = world.mac(&passed(build)).unwrap_err();
    assert_eq!(unclaimed.code, code::WRONG_STATE);
    let gave_up = Op::Report {
        check: build,
        ended: Ended::Errored,
        summary: "the machine is off".into(),
        log: None,
        outputs: Vec::new(),
    };
    world.mac(&gave_up).unwrap();
    assert_eq!(world.check_by_id(build).state, State::Errored);
    assert!(world.waiting_for_mac().is_empty());
}

#[test]
fn a_push_checks_out_its_branchs_previous_head_down_to_their_merge_base() {
    let mut world = World::new();
    let first = world.main_with(NIGHTLY_ON_MACHINE);
    let second = world.next_main(first, NIGHTLY_ON_MACHINE);
    let offer = world.offers().pop().expect("the second push's offer");
    let beside = Branch {
        name: "main".into(),
        commit: first.to_hex(),
        depth: 1,
    };
    let checkout = From::Forge {
        repo: REPO.into(),
        commit: second.to_hex(),
        depth: 2,
        beside: Some(beside),
    };
    assert_eq!(offer.inputs[0].from, checkout);
}

#[test]
fn a_change_checks_out_its_target_down_to_their_merge_base_and_only_reads_its_cache() {
    let mut world = World::new();
    let on_change = NIGHTLY_ON_MACHINE.replace("push = [\"main\"]", "change = [\"opened\"]");
    let base = world.commit(&[], &[]);
    let moved = world.commit(&[base], &[]);
    let topic = world.commit(&[base], &[("ci.toml", &on_change)]);
    world.push(None, moved, "main");
    world.push(None, topic, "topic");

    world.open("topic");

    let offer = world.offer("build");
    let beside = Branch {
        name: "main".into(),
        commit: moved.to_hex(),
        depth: 2,
    };
    let checkout = From::Forge {
        repo: REPO.into(),
        commit: topic.to_hex(),
        depth: 2,
        beside: Some(beside),
    };
    assert_eq!(offer.inputs[0].from, checkout);
    assert_eq!(offer.cache.line, format!("{REPO}/ci/build refs/heads/main"));
    assert!(!offer.cache.writes);
}

#[test]
fn a_change_into_a_branch_no_run_writes_the_cache_of_reads_the_heads() {
    let mut world = World::new();
    let on_change = NIGHTLY_ON_MACHINE.replace("push = [\"main\"]", "change = [\"opened\"]");
    let base = world.commit(&[], &[]);
    let topic = world.commit(&[base], &[("ci.toml", &on_change)]);
    world.push(None, base, "main");
    world.push(None, base, "whole-screen");
    world.push(None, topic, "topic");

    world.open_into("topic", "whole-screen");

    let offer = world.offer("build");
    assert_eq!(offer.cache.line, format!("{REPO}/ci/build refs/heads/main"));
    assert!(!offer.cache.writes);
}

#[test]
fn the_configured_default_owns_the_line_even_where_every_push_builds() {
    let mut world = World::new();
    let base = world.commit(&[], &[]);
    world.push(None, base, "main");
    world.push(None, base, "trunk");
    world
        .forge(&forge::Op::SettingsEdit {
            repo: REPO.into(),
            head: Some(b"refs/heads/trunk".to_vec()),
            allow_force: None,
            allow_delete: None,
        })
        .unwrap();
    let pushes = NIGHTLY_ON_MACHINE.replace("[\"main\"]", "[\"*\"]");
    let workflow = with_words(&pushes, "{ reads = \"everything\" }");
    let tip = world.commit(&[base], &[("ci.toml", &workflow)]);
    let line = format!("{REPO}/ci/build refs/heads/trunk");

    world.push(None, tip, "topic");
    let topic = world.offer("build");
    assert_eq!(topic.cache.line, line);
    assert!(!topic.cache.writes);
    assert_eq!(told_of_the_build(&world).get("reads"), None);
    world.machine(&ToldMachine::Say(passed(topic.check)));

    world.push(Some(base), tip, "trunk");
    assert_eq!(world.offer("build").cache, Cache { line, writes: true });
    assert_eq!(told_of_the_build(&world)["reads"], "everything");
}

fn into_release(on: &str) -> (World, Oid) {
    let mut world = World::new();
    let workflow = NIGHTLY_ON_MACHINE.replace("push = [\"main\"]", on);
    let workflow = with_words(&workflow, "{ reads = { these = [\"bakery/orders\"] } }");
    let base = world.commit(&[], &[]);
    let topic = world.commit(&[base], &[("ci.toml", &workflow)]);
    world.push(None, base, "main");
    world.push(None, base, "release/one");
    world.push(None, topic, "topic");
    world
        .forge(&forge::Op::Protect {
            repo: REPO.into(),
            branch: b"refs/heads/release/one".to_vec(),
            protected: true,
        })
        .unwrap();
    world.require("ci.toml#build");
    world.open_into("topic", "release/one");
    (world, topic)
}

#[test]
fn a_changes_word_that_stands_for_a_release_also_reads_the_default_line() {
    for pushes in [r#"["main"]"#, r#"["main", "release/one"]"#] {
        let on = format!("change = [\"opened\"]\nstands = true\npush = {pushes}");
        let (world, _) = into_release(&on);
        let cache = world.offer("build").cache;
        assert_eq!(cache.line, format!("{REPO}/ci/build refs/heads/main"));
        assert!(!cache.writes);
    }
}

#[test]
fn only_a_squash_into_the_default_branch_can_keep_the_build_of_a_merge_only_job() {
    let (release, topic) = into_release("");
    release.ask_merge(topic);
    let told = told_of_the_build(&release);
    assert_eq!(
        told["inputs"][0]["forge"]["target"]["branch"],
        "release/one"
    );
    assert_eq!(told["reads"]["these"][0], "bakery/orders");
    let line = format!("{REPO}/ci/build refs/heads/main");
    assert_eq!(
        told["cache"],
        serde_json::json!({"line": line, "writes": false})
    );

    let mut main = World::new();
    let workflow = NIGHTLY_ON_MACHINE.replace("push = [\"main\"]", "");
    main.staged_with(&workflow, &["ci.toml#build"]);
    assert_eq!(main.offer("build").cache, Cache { line, writes: true });
}

#[test]
fn a_protected_release_can_pass_runner_words_but_never_keeps_a_line_of_its_own() {
    let (world, topic) = into_release(
        r#"change = ["opened"]
push = ["release/*"]
dispatch = ["nightly"]"#,
    );
    let read_only = Cache {
        line: format!("{REPO}/ci/build refs/heads/main"),
        writes: false,
    };
    let change = world.offer("build");
    assert_eq!(change.cache, read_only);
    assert_eq!(told_of_the_build(&world).get("reads"), None);
    world.machine(&ToldMachine::Say(passed(change.check)));

    world.ask_merge(topic);
    let squash = world.offer("build");
    assert_eq!(squash.cache, read_only);
    world.machine(&ToldMachine::Say(passed(squash.check)));

    let push = world.offer("build");
    assert_eq!(push.commit, squash.commit);
    assert_eq!(push.cache, read_only);
    assert_eq!(
        told_of_the_build(&world)["reads"]["these"][0],
        "bakery/orders"
    );
    world.machine(&ToldMachine::Say(passed(push.check)));

    let at = Revision::Oid(push.commit);
    world.forge(&world.dispatch_at("nightly", b"", at)).unwrap();
    assert_eq!(world.offer("build").cache, read_only);
    assert_eq!(
        told_of_the_build(&world)["reads"]["these"][0],
        "bakery/orders"
    );
}

#[test]
fn a_forge_input_places_a_repositorys_commit_read_as_the_run_starts() {
    let mut world = World::new();
    let tools = "inputs = [{path = 'tools', forge = {repo = 'project', rev = 'main'}}]";
    let commit = world
        .main_with(&format!("{NIGHTLY_ON_MACHINE}{tools}"))
        .to_hex();
    let placed = Input {
        path: "tools".into(),
        from: From::Forge {
            repo: REPO.into(),
            commit,
            depth: 1,
            beside: None,
        },
    };
    assert_eq!(world.offer("build").inputs[1], placed);
}

#[test]
fn a_forge_input_whose_rev_forge_cannot_read_errs_its_run_and_queues_no_check() {
    let mut world = World::new();
    let nowhere = "inputs = [{path = 'tools', forge = {repo = 'project', rev = 'nowhere'}}]";
    let commit = world
        .main_with(&format!("{NIGHTLY_ON_MACHINE}{nowhere}"))
        .to_hex();
    assert_eq!(world.status(&commit, "ci.toml"), Some(CheckState::Errored));
    assert!(world.checks(&commit).is_empty());
}
