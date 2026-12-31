//! A merge line and forge-ci apart: forge stages, waits for the statuses it requires and lands;
//! forge-ci checks the squash, says what it cannot check, and never leaves the line waiting for a
//! word nobody sends.
use crate::common;
use common::*;

#[test]
fn a_staged_squash_runs_the_required_jobs_alone_and_lands_when_they_pass() {
    let mut world = World::new();
    let staged = world.staged_with(ON_MERGE_ONLY, &["ci.toml#build"]);
    assert_eq!(world.jobs(&staged), ["build"]);
    let build = world.check(&staged, "build").id;
    let offers = world.offered(MAC.1);
    let first: Vec<bool> = offers.iter().map(|offer| offer.first.0).collect();
    assert_eq!(
        first,
        [true],
        "every change behind it in the line waits on it"
    );

    world.pass(build);

    assert_eq!(world.head("main"), Some(staged));
}

#[test]
fn the_push_that_lands_a_squash_keeps_its_log_apart_from_the_merge_lines() {
    let mut world = World::new();
    let squash = world.staged_with(BUILD, &["ci.toml#build"]);
    let in_line = world.offered(MAC.1).remove(0);

    world.pass(in_line.check);

    assert_eq!(world.head("main"), Some(squash.clone()));
    let on_main = world.offered(MAC.1).remove(0);
    assert_eq!(on_main.commit, squash);
    assert_ne!(on_main.keep, in_line.keep);
}

#[test]
fn a_change_that_leaves_its_line_ends_what_its_squash_still_runs() {
    let mut world = World::new();
    let staged = world.staged_with(ON_MERGE_ONLY, &["ci.toml#build", "ci.toml#lint"]);
    assert_eq!(world.check(&staged, "lint").state, State::Queued);

    world.fail(world.check(&staged, "build").id);

    assert_eq!(world.staged(), None);
    assert_eq!(world.check(&staged, "lint").state, State::Superseded);
    assert!(world.waiting_for_mac().is_empty());
}

#[test]
fn a_required_job_or_file_the_squash_has_not_takes_the_change_out() {
    for context in ["ci.toml#missing", "other.toml#build"] {
        let mut world = World::new();
        let base = world.commit(&[], &[]);
        world.push(None, base, "main");
        let topic = world.commit(&[base], &[("ci.toml", ON_MERGE_ONLY)]);
        world.push(None, topic, "topic");
        world.require(context);
        world.open("topic");

        world.ask_merge(topic);

        assert_eq!(world.staged(), None, "{context}");
        assert_eq!(world.head("main"), Some(base.to_hex()));
        let run = world.runs(Event::Merge { n: 1 }).remove(0);
        let why = run.error.expect("the run says why");
        assert!(
            why.contains(context.split_once('#').unwrap().0),
            "{context}: {why}"
        );
    }
}

#[test]
fn a_line_that_waits_for_ci_where_ci_is_off_lets_the_change_go_with_its_words() {
    let mut world = World::new();
    let base = world.commit(&[], &[]);
    world.push(None, base, "main");
    let topic = world.commit(&[base], &[("ci.toml", ON_MERGE_ONLY)]);
    world.push(None, topic, "topic");
    world.require("ci.toml#build");
    world.open("topic");
    world.withdraw().unwrap();

    world.ask_merge(topic);

    assert_eq!(world.staged(), None);
    assert_eq!(world.head("main"), Some(base.to_hex()));
    let asked = forge::Query::MergeLeft {
        repo: REPO.into(),
        n: 1,
    };
    let left = format!("{:?}", world.ask_forge(&asked));
    assert!(left.contains("turns it on with Enroll"), "{left}");
}

#[test]
fn a_repository_that_required_its_checks_of_forge_itself_has_them_of_ci() {
    let mut world = World::new();
    let base = world.commit(&[], &[]);
    world.push(None, base, "main");
    let topic = world.commit(&[base], &[("ci.toml", ON_MERGE_ONLY)]);
    world.push(None, topic, "topic");
    world.require_of("ci.toml#build", FORGE_ACCOUNT);
    world.open("topic");
    world.ask_merge(topic);
    let staged = world.staged().expect("the change is staged");
    assert_eq!(world.jobs(&staged), ["build"]);

    world.pass(world.check(&staged, "build").id);

    assert_eq!(world.head("main"), Some(staged));
}

#[test]
fn nobody_starts_or_repeats_a_check_beside_the_squash_a_line_is_checking() {
    let mut world = World::new();
    let staged = world.staged_with(ON_MERGE_ONLY, &["ci.toml#build"]);
    let trigger = Op::Trigger {
        repo: REPO.into(),
        commit: staged.clone(),
    };
    let refused = world.ci(&trigger).unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE);

    let build = world.check(&staged, "build").id;
    world.claim(build);
    let stranger = world.by(STRANGER.0, forge_ci::PROGRAM, &Op::Rerun { check: build });
    assert_eq!(stranger.unwrap_err().code, code::UNAUTHORIZED);

    assert_eq!(world.checks(&staged).len(), 1);
    world.mac(&passed(build)).unwrap();
    assert_eq!(world.head("main"), Some(staged));
}

#[test]
fn a_landed_squash_is_a_commit_like_any_other_and_takes_a_trigger() {
    let mut world = World::new();
    let staged = world.staged_with(ON_MERGE_ONLY, &["ci.toml#build"]);
    let build = world.check(&staged, "build").id;
    world.pass(build);
    assert_eq!(world.head("main"), Some(staged));

    let trigger = Op::Trigger {
        repo: REPO.into(),
        commit: "main".into(),
    };
    world.ci(&trigger).unwrap();

    assert_eq!(world.runs(Event::Trigger).len(), 1);
    let again = world.ci(&Op::Rerun { check: build }).unwrap_err();
    assert_eq!(again.code, code::WRONG_STATE);
}

#[test]
fn a_refused_step_of_a_staged_squash_takes_the_change_out_instead_of_leaving_it_waiting() {
    let mut world = World::new();
    let base = world.commit(&[], &[]);
    world.push(None, base, "main");
    let topic = world.commit(&[base], &[("ci.toml", ON_MERGE_ONLY)]);
    world.push(None, topic, "topic");
    world.require("ci.toml#build");
    world.open("topic");
    let ci = world.chain.host(forge_ci::PROGRAM).clone();
    let counter = b"last-check".to_vec();
    ci.borrow_mut().state.insert(counter, vec![0xff]);

    world.ask_merge(topic);

    assert_eq!(world.staged(), None);
    let run = world.runs(Event::Merge { n: 1 }).remove(0);
    assert_eq!(run.workflow, "ci.toml");
    assert!(run.error.expect("the run says why").contains("last-check"));
}

#[test]
fn a_squash_ci_took_and_was_turned_off_before_checking_leaves_its_line_with_cis_words() {
    let mut world = World::new();
    let topic = world.ready_to_merge(ON_MERGE_ONLY, &["ci.toml#build"], CI_ACCOUNT);
    let ask = merge_of(topic);
    world.unsettled(OWNER.0, forge::PROGRAM, &ask).unwrap();
    assert!(world.staged().is_some());

    world.withdraw().unwrap();

    assert_eq!(world.staged(), None);
    let run = world.runs(Event::Merge { n: 1 }).remove(0);
    let why = run.error.expect("the run says why");
    assert!(why.contains("turns it on with Enroll"), "{why}");
}

#[test]
fn a_squash_is_checked_once_however_often_it_is_told() {
    let mut world = World::new();
    let staged = world.staged_with(ON_MERGE_ONLY, &["ci.toml#build"]);
    world.require("ci.toml#lint");
    let lint = world.staged().expect("restaged for the new requirement");
    assert_eq!(world.jobs(&lint), ["build", "lint"]);
    let builds = |commit: &str| {
        let going = world.checks(commit).into_iter();
        let builds = going.filter(|check| check.job == "build" && check.state.going());
        builds.count()
    };
    assert_eq!(builds(&lint), 1);
    if staged != lint {
        assert_eq!(builds(&staged), 0);
    }
}

fn tested(world: &World) -> Vec<(u64, String)> {
    let asked = forge::Query::MergeTested {
        repo: REPO.into(),
        into: MAIN.to_vec(),
        page: PageRequest::first(16),
    };
    let forge::Reply::MergeTested { page, .. } = world.ask_forge(&asked) else {
        panic!("MergeTested answers MergeTested");
    };
    let rows = page.items.iter().map(read);
    rows.filter_map(|row| row.staged().map(|staged| (staged.n, staged.commit.clone())))
        .collect()
}

fn two_tested_at_once(world: &mut World) -> [String; 2] {
    let base = world.main_with(ON_MERGE_ONLY);
    world.require("ci.toml#build");
    let depth = forge::Op::SetMergeDepth {
        repo: REPO.into(),
        depth: 2,
    };
    world.forge(&depth).unwrap();
    for (n, branch) in [(1, "first"), (2, "second")] {
        let head = world.commit(&[base], &[("ci.toml", ON_MERGE_ONLY)]);
        world.push(None, head, branch);
        world.open(branch);
        let ask = forge::Op::MergeAsk {
            repo: REPO.into(),
            n,
            expected_from: head.to_hex(),
        };
        world.forge(&ask).unwrap();
    }
    let [(1, first), (2, second)] = &tested(world)[..] else {
        panic!("both changes are staged");
    };
    [first.clone(), second.clone()]
}

#[test]
fn changes_a_line_tests_at_once_are_checked_side_by_side() {
    let mut world = World::new();
    let [first, second] = two_tested_at_once(&mut world);
    let ahead = world.check(&first, "build");
    let behind = world.check(&second, "build");
    assert_eq!([ahead.state, behind.state], [State::Queued, State::Queued]);
    let base = world.head("main");

    world.pass(behind.id);
    assert_eq!(world.head("main"), base);
    world.pass(ahead.id);

    assert_eq!(world.head("main"), Some(second));
}

#[test]
fn a_squash_built_again_ends_the_run_of_the_one_it_replaces() {
    let mut world = World::new();
    let [first, second] = two_tested_at_once(&mut world);

    world.fail(world.check(&first, "build").id);

    let [(2, again)] = &tested(&world)[..] else {
        panic!("change 2 alone is staged");
    };
    assert_ne!(*again, second);
    assert_eq!(world.check(&second, "build").state, State::Superseded);
    assert_eq!(world.jobs(again), ["build"]);
    world.pass(world.check(again, "build").id);
    assert_eq!(world.head("main"), Some(again.clone()));
}

#[test]
fn a_change_that_leaves_from_behind_ends_its_own_run_alone() {
    let mut world = World::new();
    let [first, second] = two_tested_at_once(&mut world);

    let leave = forge::Op::MergeLeave {
        repo: REPO.into(),
        n: 2,
    };
    world.forge(&leave).unwrap();

    assert_eq!(world.check(&second, "build").state, State::Superseded);
    let build = world.check(&first, "build");
    assert_eq!(build.state, State::Queued);
    world.pass(build.id);
    assert_eq!(world.head("main"), Some(first));
}

#[test]
fn a_status_of_cis_is_required_only_where_ci_is_on() {
    let world = World::off();
    let required = forge::Op::RequireStatus {
        repo: REPO.into(),
        context: "ci.toml#build".into(),
        reporter: Principal::Account(CI_ACCOUNT),
        required: true,
    };
    let refused = world.forge(&required).unwrap_err();
    let turns_it_on = r#"{"enroll": {"repo": "project", "change": null}}"#;
    assert!(refused.message.contains(turns_it_on), "{refused}");

    world.enroll().unwrap();
    assert_eq!(still_runs(&world.forge(&required).unwrap()), None);
}

fn still_runs(answer: &[u8]) -> Option<String> {
    match abi::decode(answer).unwrap() {
        forge::OpReply::Required { still_runs, .. } => still_runs,
        other => panic!("{other:?}"),
    }
}

#[test]
fn whoever_stops_requiring_a_status_of_cis_hears_that_its_checks_go_on_and_what_stops_them() {
    let world = World::new();
    let lifted = forge::Op::RequireStatus {
        repo: REPO.into(),
        context: "ci.toml#build".into(),
        reporter: Principal::Account(CI_ACCOUNT),
        required: false,
    };
    world.require("ci.toml#build");
    for _ in 0..2 {
        let stops_them = r#"{"withdraw": {"repo": "project"}}"#;
        let said = still_runs(&world.forge(&lifted).unwrap()).unwrap();
        assert!(said.contains(stops_them), "{said}");
    }
}

#[test]
fn whose_word_the_lifted_requirement_named_does_not_hide_that_the_checks_go_on() {
    let world = World::new();
    world.require("ci.toml#build");
    let lifted = forge::Op::RequireStatus {
        repo: REPO.into(),
        context: "ci.toml#build".into(),
        reporter: Principal::Account(OWNER.1),
        required: false,
    };
    let said = still_runs(&world.forge(&lifted).unwrap()).unwrap();
    assert!(
        said.contains(r#"{"withdraw": {"repo": "project"}}"#),
        "{said}"
    );

    world.withdraw().unwrap();
    assert_eq!(still_runs(&world.forge(&lifted).unwrap()), None);
}

const STANDS: &str = r#"
[on]
change = ["opened", "updated"]
stands = true

[[jobs]]
id = "build"
runs-on = ["mac"]
runners = [4]
steps = ["make"]

[[jobs]]
id = "lint"
runs-on = ["mac"]
runners = [4]
steps = ["lint"]
"#;

fn opened_with(world: &mut World, workflow: &str) -> (Oid, Oid) {
    let base = world.main_with(workflow);
    let topic = world.commit(&[base], &[("ci.toml", workflow)]);
    world.push(None, topic, "topic");
    world.open("topic");
    (base, topic)
}

fn pass_at(world: &World, commit: &str, jobs: &[&str]) {
    for job in jobs {
        world.pass(world.check(commit, job).id);
    }
}

fn asked_in(world: &World, topic: Oid) {
    world.require("ci.toml#build");
    world.require("ci.toml#lint");
    world.ask_merge(topic);
}

#[test]
fn what_passed_on_a_changes_head_stands_for_its_squash() {
    let mut world = World::new();
    let (base, topic) = opened_with(&mut world, STANDS);
    let head = topic.to_hex();
    pass_at(&world, &head, &["build", "lint"]);

    asked_in(&world, topic);

    assert_eq!(world.staged(), None);
    let landed = world.head("main").expect("main has a head");
    assert_ne!(landed, base.to_hex());
    assert_eq!(world.jobs(&landed), ["build", "lint"]);
    for job in ["build", "lint"] {
        let stood = world.check(&landed, job);
        assert_eq!(stood.state, State::Passed);
        assert_eq!(stood.log, world.check(&head, job).log);
    }
    assert!(world.waiting_for_mac().is_empty());
}

fn first_for_mac(world: &World) -> Vec<(u64, bool)> {
    let offers = world.offered(MAC.1).into_iter();
    offers.map(|offer| (offer.check, offer.first.0)).collect()
}

#[test]
fn a_squash_waits_for_what_its_head_still_runs_and_that_goes_first() {
    let mut world = World::new();
    let (_, topic) = opened_with(&mut world, STANDS);
    let head = topic.to_hex();
    let [build, lint] = ["build", "lint"].map(|job| world.check(&head, job).id);
    world.claim(build);
    assert_eq!(first_for_mac(&world), [(lint, false)]);

    asked_in(&world, topic);

    let staged = world.staged().expect("the change is staged");
    for job in ["build", "lint"] {
        let check = world.check(&staged, job);
        assert_eq!(check.state, State::Waiting);
        let why = "waits for what this file says at the change's head";
        assert_eq!(check.summary, why);
    }
    assert_eq!(world.check(&head, "build").id, build, "it runs already");
    let again = world.check(&head, "lint");
    assert_eq!((again.attempt, again.state), (2, State::Queued));
    assert_eq!(world.check_by_id(lint).state, State::Superseded);
    assert_eq!(first_for_mac(&world), [(again.id, true)]);

    world.mac(&passed(build)).unwrap();
    assert_eq!(world.check(&staged, "build").state, State::Waiting);
    world.pass(again.id);

    assert_eq!(world.head("main"), Some(staged.clone()));
    for job in ["build", "lint"] {
        let stood = world.check(&staged, job);
        assert_eq!((stood.attempt, stood.state), (1, State::Passed));
        assert_eq!(stood.log, world.check(&head, job).log);
    }
}

#[test]
fn what_an_approved_changes_head_still_has_to_say_goes_first_before_its_line_tests_it() {
    let mut world = World::new();
    let (_, topic) = opened_with(&mut world, STANDS);
    let head = topic.to_hex();
    let [build, lint] = ["build", "lint"].map(|job| world.check(&head, job).id);
    world.require("ci.toml#build");
    world.require("ci.toml#lint");
    world.claim(build);

    world.review(topic, forge::Verdict::RequestChanges);
    assert_eq!(first_for_mac(&world), [(lint, false)]);

    world.review(topic, forge::Verdict::Approve);
    assert_eq!(world.check(&head, "build").id, build, "it runs already");
    let again = world.check(&head, "lint");
    assert_eq!((again.attempt, again.state), (2, State::Queued));
    assert_eq!(world.check_by_id(lint).state, State::Superseded);
    assert_eq!(first_for_mac(&world), [(again.id, true)]);

    world.review(topic, forge::Verdict::Approve);
    world.ask_merge(topic);
    let staged = world.staged().expect("the change is staged");
    assert_eq!(world.check(&staged, "lint").state, State::Waiting);
    assert_eq!(
        world.check(&head, "lint").id,
        again.id,
        "it goes first already"
    );

    world.mac(&passed(build)).unwrap();
    world.pass(again.id);
    assert_eq!(world.head("main"), Some(staged));
}

#[test]
fn an_approval_moves_no_check_its_merge_does_not_wait_for() {
    let runs_again_in_the_line = STANDS.replace("stands = true", "stands = false");
    for (workflow, required) in [
        (STANDS, "other.toml#lint"),
        (&runs_again_in_the_line, "ci.toml#lint"),
    ] {
        let mut world = World::new();
        let (_, topic) = opened_with(&mut world, workflow);
        world.require(required);
        let before = first_for_mac(&world);
        assert_eq!(before.len(), 2);

        world.review(topic, forge::Verdict::Approve);

        assert_eq!(first_for_mac(&world), before, "{required}");
    }
}

#[test]
fn a_change_whose_head_fails_as_its_squash_waits_leaves_its_line() {
    let mut world = World::new();
    let (base, topic) = opened_with(&mut world, STANDS);
    let head = topic.to_hex();
    asked_in(&world, topic);
    let staged = world.staged().expect("the change is staged");

    pass_at(&world, &head, &["build"]);
    world.fail(world.check(&head, "lint").id);

    assert_eq!(world.staged(), None);
    assert_eq!(world.head("main"), Some(base.to_hex()));
    let lint = world.check(&staged, "lint");
    let failed = world.check(&head, "lint");
    assert_eq!((lint.state, lint.log), (State::Failed, failed.log));
    let why = world.why_it_left_its_line().expect("it says why");
    assert!(why.contains("ci.toml#lint failed"), "{why}");
}

#[test]
fn a_job_that_fails_at_a_changes_head_takes_it_out_whatever_becomes_of_the_others() {
    let in_turn = STANDS.replace("id = \"lint\"", "id = \"lint\"\nneeds = [\"build\"]");
    for (workflow, lint_there) in [(STANDS, State::Queued), (&*in_turn, State::Skipped)] {
        let mut world = World::new();
        let (base, topic) = opened_with(&mut world, workflow);
        let head = topic.to_hex();
        asked_in(&world, topic);
        let staged = world.staged().expect("the change is staged");

        world.fail(world.check(&head, "build").id);

        assert_eq!(world.staged(), None);
        assert_eq!(world.head("main"), Some(base.to_hex()));
        assert_eq!(world.check(&head, "lint").state, lint_there);
        let ended = ["build", "lint"].map(|job| world.check(&staged, job).state);
        assert_eq!(ended, [State::Failed, State::Skipped]);
        let why = world.why_it_left_its_line().expect("it says why");
        assert!(why.contains("ci.toml#build failed"), "{why}");
    }
}

#[test]
fn a_squash_runs_the_file_itself_where_its_heads_run_is_stopped() {
    let mut world = World::new();
    let (_, topic) = opened_with(&mut world, STANDS);
    let head = topic.to_hex();
    asked_in(&world, topic);
    let staged = world.staged().expect("the change is staged");

    let run = world.check(&head, "build").run;
    world.ci(&Op::Stop { run }).unwrap();

    let checks = ["build", "lint"].map(|job| world.check(&staged, job));
    let goes_itself = checks.each_ref().map(|check| (check.id, true));
    assert_eq!(first_for_mac(&world), goes_itself);
    for check in checks {
        assert_eq!((check.state, check.summary.as_str()), (State::Queued, ""));
        world.pass(check.id);
    }
    assert_eq!(world.head("main"), Some(staged));
}

#[test]
fn a_squash_that_waited_for_its_head_and_runs_the_file_itself_reads_its_inputs_then() {
    let mut world = World::new();
    let tools = world.commit(&[], &[]);
    world.push(None, tools, "tools");
    let input = "inputs = [{path = 'tools', forge = {repo = 'project', rev = 'tools'}}]";
    let with_tools = STANDS.replace("runners = [4]", &format!("runners = [4]\n{input}"));
    let (_, topic) = opened_with(&mut world, &with_tools);
    asked_in(&world, topic);
    let staged = world.staged().expect("the change is staged");
    assert_eq!(world.check(&staged, "build").state, State::Waiting);
    let newer = world.commit(&[tools], &[]);
    world.push(Some(tools), newer, "tools");

    let run = world.check(&topic.to_hex(), "build").run;
    world.ci(&Op::Stop { run }).unwrap();

    for job in ["build", "lint"] {
        let check = world.check(&staged, job).id;
        assert_eq!(world.input_commit(check, "tools"), newer.to_hex());
    }
}

fn two_asked(world: &mut World, base: Oid, workflows: &[(&str, &str)]) -> [String; 2] {
    [(1, "first"), (2, "second")].map(|(n, branch)| {
        let head = world.commit(&[base], workflows);
        world.push(None, head, branch);
        world.open(branch);
        let ask = forge::Op::MergeAsk {
            repo: REPO.into(),
            n,
            expected_from: head.to_hex(),
        };
        world.forge(&ask).unwrap();
        head.to_hex()
    })
}

#[test]
fn a_squash_built_again_waits_for_the_same_checks_of_its_head() {
    let mut world = World::new();
    let base = world.main_with(STANDS);
    world.require("ci.toml#lint");
    let depth = forge::Op::SetMergeDepth {
        repo: REPO.into(),
        depth: 2,
    };
    world.forge(&depth).unwrap();
    let heads = two_asked(&mut world, base, &[("ci.toml", STANDS)]);
    let lint = world.check(&heads[1], "lint");
    assert_eq!(lint.attempt, 2);

    world.fail(world.check(&heads[0], "lint").id);

    let [(2, again)] = &tested(&world)[..] else {
        panic!("change 2 alone is staged");
    };
    assert_eq!(world.check(again, "lint").state, State::Waiting);
    assert_eq!(world.check(&heads[1], "lint").id, lint.id);
    world.pass(lint.id);
    assert_eq!(world.head("main"), Some(again.clone()));
}

#[test]
fn a_squash_runs_a_file_that_does_not_let_its_head_stand_or_whose_steps_main_changed_since() {
    let says_nothing = STANDS.replace("stands = true\n", "");
    let other_steps = STANDS.replace("steps = [\"lint\"]", "steps = [\"lint all\"]");
    for (file, on_main_since) in [(says_nothing.as_str(), None), (STANDS, Some(other_steps))] {
        let mut world = World::new();
        let (base, topic) = opened_with(&mut world, file);
        pass_at(&world, &topic.to_hex(), &["build", "lint"]);
        if let Some(text) = on_main_since {
            world.next_main(base, &text);
        }

        asked_in(&world, topic);

        let staged = world.staged().expect("the change is staged");
        for job in ["build", "lint"] {
            assert_eq!(world.check(&staged, job).state, State::Queued);
        }
    }
}

const LINT_STANDS: &str = r#"
[on]
change = ["opened", "updated"]
stands = true

[[jobs]]
id = "clippy"
runs-on = ["mac"]
runners = [4]
steps = ["clippy"]
"#;

/// Two changes in a line that tests one at a time: their heads, and the squash of the first.
fn two_in_line(world: &mut World, lint: &str) -> ([String; 2], String) {
    let files = [("ci.toml", ON_MERGE_ONLY), ("lint.toml", lint)];
    let base = world.commit(&[], &files);
    world.push(None, base, "main");
    world.require("ci.toml#build");
    world.require("lint.toml#clippy");
    let heads = two_asked(world, base, &files);
    let [(1, front)] = &tested(world)[..] else {
        panic!("one change is tested at a time");
    };
    (heads, front.clone())
}

fn waiting_for_head(world: &World, commit: &str) -> Vec<String> {
    let asked = Query::WaitForHead {
        repo: REPO.into(),
        commit: commit.into(),
    };
    match world.ask(&asked) {
        Reply::WaitForHead(contexts) => contexts,
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_next_change_is_tested_while_the_front_squash_waits_only_for_its_head() {
    let mut world = World::new();
    let (heads, front) = two_in_line(&mut world, LINT_STANDS);
    assert_eq!(waiting_for_head(&world, &front), ["lint.toml#clippy"]);

    world.pass(world.check(&front, "build").id);

    let both = tested(&world);
    let [(1, first), (2, second)] = &both[..] else {
        panic!("change 2 is tested on change 1's squash: {both:?}");
    };
    assert_eq!(first, &front);
    assert_eq!(world.check(second, "build").state, State::Queued);

    world.pass(world.check(&heads[0], "clippy").id);

    assert_eq!(world.head("main"), Some(front));
    assert_eq!(tested(&world), both[1..]);
}

fn merges_took(world: &World) -> forge::MergesTook {
    let asked = forge::Query::MergeTimes {
        page: PageRequest::default(),
    };
    let forge::Reply::MergeTimes(page) = world.ask_forge(&asked) else {
        panic!("MergeTimes answers MergeTimes");
    };
    let repository = page.items.iter().map(read).next();
    repository.map(|times| times.took).unwrap_or_default()
}

#[test]
fn a_squash_that_waits_only_for_its_head_is_tested_no_longer() {
    for head_ends in [World::pass, World::fail] {
        let mut world = World::new();
        let (heads, front) = two_in_line(&mut world, LINT_STANDS);
        assert_eq!(merges_took(&world), forge::MergesTook::default());

        world.pass(world.check(&front, "build").id);

        let tested = merges_took(&world).tested;
        assert_eq!(tested.spread.values().sum::<u64>(), 1);

        for _ in 0..30 {
            world.settle();
        }
        head_ends(&world, world.check(&heads[0], "clippy").id);

        assert_ne!(world.staged(), Some(front));
        assert_eq!(merges_took(&world).tested, tested);
    }
}

#[test]
fn a_front_squash_that_lints_itself_while_its_head_is_linted_too_keeps_the_next_waiting() {
    let runs_at_both = LINT_STANDS.replace("stands = true\n", "");
    let mut world = World::new();
    let (heads, front) = two_in_line(&mut world, &runs_at_both);
    assert!(waiting_for_head(&world, &front).is_empty());

    world.pass(world.check(&front, "build").id);

    assert_eq!(world.check(&heads[0], "clippy").state, State::Queued);
    assert_eq!(tested(&world), [(1, front.clone())]);

    world.pass(world.check(&front, "clippy").id);

    assert_eq!(world.head("main"), Some(front));
    let next = tested(&world).into_iter().map(|(n, _)| n);
    assert_eq!(next.collect::<Vec<_>>(), [2]);
}

#[test]
fn a_front_squash_whose_heads_lint_is_stopped_lints_itself_and_keeps_the_next_waiting() {
    let mut world = World::new();
    let (heads, front) = two_in_line(&mut world, LINT_STANDS);
    let run = world.check(&heads[0], "clippy").run;
    world.ci(&Op::Stop { run }).unwrap();

    world.pass(world.check(&front, "build").id);

    assert_eq!(world.check(&front, "clippy").state, State::Queued);
    assert_eq!(tested(&world), [(1, front)]);
}
