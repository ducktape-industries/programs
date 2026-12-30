//! What checks leave behind: forge-ci holds each output for as long as something reads it, and
//! hands it to the jobs that need it.
use crate::common;
use common::*;
use runner::Input;

#[test]
fn what_a_job_leaves_is_placed_for_the_jobs_that_need_it() {
    let mut world = World::new();
    let commit = world.main_with(BUILD_THEN_SIGN).to_hex();
    let code = world.built(&commit, "build", b"code");
    assert_eq!(world.held(code), 1);
    let sign = world.offered(MAC.1).remove(0);
    let placed = Input {
        path: "needs/build/founding/forge.wasm".into(),
        from: From::Blob(code),
    };
    assert_eq!(sign.inputs[1..], [placed]);
}

#[test]
fn outputs_that_cannot_be_held_make_a_pass_an_error_that_says_so() {
    let mut world = World::new();
    let commit = world.main_with(BUILD).to_hex();
    let check = world.check(&commit, "build").id;
    world.claim(check);
    let nowhere = CheckOutput {
        path: "code".into(),
        blob: BlobId::Sha256([7; 32]),
        size: 4,
    };
    let report = Op::Report {
        check,
        ended: Ended::Passed,
        summary: "ok".into(),
        log: None,
        outputs: vec![nowhere],
    };
    world.mac(&report).unwrap();

    let ended = world.check_by_id(check);
    assert_eq!(ended.state, State::Errored);
    assert!(
        ended
            .summary
            .starts_with("ok; the outputs were not recorded: "),
        "{}",
        ended.summary
    );
    assert!(ended.outputs.is_empty());
}

#[test]
fn a_newer_run_that_passes_whole_lets_the_older_ones_outputs_go() {
    let mut world = World::new();
    let first = world.main_with(BUILD);
    let first_code = world.built(&first.to_hex(), "build", b"first");
    let second = world.next_main(first, BUILD);
    assert_eq!(world.held(first_code), 1);

    let second_code = world.built(&second.to_hex(), "build", b"second");

    assert_eq!(world.held(first_code), 0);
    assert_eq!(world.held(second_code), 1);
    world.chain.drop_blob(&first_code);
    let left = |commit: Oid| world.check(&commit.to_hex(), "build").outputs;
    assert!(left(first).is_empty());
    assert_eq!(left(second)[0].blob, second_code);
}

#[test]
fn of_runs_that_do_not_pass_whole_only_the_newest_ones_outputs_stay_beside_the_last_whole_ones() {
    let ends: [fn(&World, &Check); 2] = [
        |world, sign| world.fail(sign.id),
        |world, sign| {
            world.ci(&Op::Stop { run: sign.run }).unwrap();
        },
    ];
    for end in ends {
        let mut world = World::new();
        let whole = world.main_with(BUILD_THEN_SIGN);
        let whole_code = world.built(&whole.to_hex(), "build", b"whole");
        world.pass(world.check(&whole.to_hex(), "sign").id);
        let mut parent = whole;
        let mut left = Vec::new();
        for code in [b"red 1", b"red 2", b"red 3"] {
            parent = world.next_main(parent, BUILD_THEN_SIGN);
            left.push(world.built(&parent.to_hex(), "build", code));
            end(&world, &world.check(&parent.to_hex(), "sign"));
        }

        let held: Vec<usize> = left.iter().map(|code| world.held(*code)).collect();
        assert_eq!(held, [0, 0, 1]);
        assert_eq!(world.held(whole_code), 1);

        let next = world.next_main(parent, BUILD_THEN_SIGN);
        world.built(&next.to_hex(), "build", b"next");
        world.pass(world.check(&next.to_hex(), "sign").id);

        assert_eq!(world.held(left[2]), 0);
        assert_eq!(world.held(whole_code), 0);
    }
}

#[test]
fn an_older_run_whose_outputs_went_takes_no_newer_ones_place_and_goes_on_once_built_again() {
    let mut world = World::new();
    let whole = world.main_with(BUILD_THEN_SIGN);
    let whole_code = world.built(&whole.to_hex(), "build", b"whole");
    world.pass(world.check(&whole.to_hex(), "sign").id);
    let first = world.next_main(whole, BUILD_THEN_SIGN);
    let first_code = world.built(&first.to_hex(), "build", b"first");
    let build = world.check(&first.to_hex(), "build").id;
    let sign = world.check(&first.to_hex(), "sign").id;
    world.fail(sign);
    let second = world.next_main(first, BUILD_THEN_SIGN);
    let second_code = world.built(&second.to_hex(), "build", b"second");
    world.fail(world.check(&second.to_hex(), "sign").id);
    assert_eq!(world.held(first_code), 0);
    world.chain.drop_blob(&first_code);

    world.ci(&Op::Rerun { check: build }).unwrap();
    let again = world.built(&first.to_hex(), "build", b"again");
    world.ci(&Op::Rerun { check: sign }).unwrap();

    assert_eq!(world.check(&first.to_hex(), "sign").state, State::Queued);
    assert_eq!(world.held(again), 1);
    assert_eq!(world.held(second_code), 1);
    assert_eq!(world.held(whole_code), 1);
}

#[test]
fn a_job_run_again_after_what_it_needs_was_let_go_says_what_to_run_first() {
    let mut world = World::new();
    let first = world.main_with(BUILD_THEN_SIGN);
    let code = world.built(&first.to_hex(), "build", b"first");
    let build = world.check(&first.to_hex(), "build").id;
    let sign = world.check(&first.to_hex(), "sign").id;
    world.fail(sign);
    let second = world.next_main(first, BUILD_THEN_SIGN);
    world.built(&second.to_hex(), "build", b"second");
    world.pass(world.check(&second.to_hex(), "sign").id);
    assert_eq!(world.held(code), 0);
    world.chain.drop_blob(&code);

    world.ci(&Op::Rerun { check: sign }).unwrap();

    let refused = world.check(&first.to_hex(), "sign");
    assert_eq!(refused.state, State::Errored);
    let first_run_that = format!("run check {build} again first, then this one");
    assert!(
        refused.summary.ends_with(&first_run_that),
        "{}",
        refused.summary
    );
}

#[test]
fn what_a_squash_left_goes_with_its_change_landed_or_not() {
    let mut world = World::new();
    let staged = world.staged_with(ON_MERGE_ONLY, &["ci.toml#build"]);
    let landed = world.built(&staged, "build", b"landed");
    assert_eq!(world.head("main"), Some(staged));
    assert_eq!(world.held(landed), 0);

    let mut world = World::new();
    let staged = world.staged_with(ON_MERGE_ONLY, &["ci.toml#build", "ci.toml#lint"]);
    let closed = world.built(&staged, "build", b"closed");
    assert_eq!(world.held(closed), 1);
    world.close();
    assert_eq!(world.held(closed), 0);
}

#[test]
fn what_a_changes_own_checks_left_goes_with_it() {
    let mut world = World::new();
    let topic = world.ready_to_merge(ON_CHANGE, &[], CI_ACCOUNT);
    let left = world.built(&topic.to_hex(), "build", b"left");
    assert_eq!(world.held(left), 1);

    world.close();

    assert_eq!(world.held(left), 0);
}

#[test]
fn what_a_squash_left_goes_with_its_change_where_ci_is_off_by_then() {
    let mut world = World::new();
    let staged = world.staged_with(ON_MERGE_ONLY, &["ci.toml#build", "ci.toml#lint"]);
    let left = world.built(&staged, "build", b"left");
    world.withdraw().unwrap();
    assert_eq!(world.held(left), 1);

    world.close();

    assert_eq!(world.held(left), 0);
}
