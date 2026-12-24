//! A merge line and forge-ci apart: forge stages, waits for the statuses it requires and lands;
//! forge-ci checks the squash, says what it cannot check, and never leaves the line waiting for a
//! word nobody sends.
mod common;
use common::*;

#[test]
fn a_staged_squash_runs_the_required_jobs_alone_and_lands_when_they_pass() {
    let mut world = World::new();
    let staged = world.staged_with(ON_MERGE_ONLY, &["ci.toml#build"]);
    assert_eq!(world.jobs(&staged), ["build"]);
    let build = world.check(&staged, "build").id;
    assert!(world.offered(MAC.1)[0].ahead);

    world.pass(build);

    assert_eq!(world.head("main"), Some(staged));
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
    let mut world = World::off();
    let base = world.commit(&[], &[]);
    world.push(None, base, "main");
    let topic = world.commit(&[base], &[("ci.toml", ON_MERGE_ONLY)]);
    world.push(None, topic, "topic");
    world.require("ci.toml#build");
    world.open("topic");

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
