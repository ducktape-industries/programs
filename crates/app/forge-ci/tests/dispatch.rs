//! A dispatch: forge lets the same accounts send one as may push, and forge-ci starts the files
//! that name its event, once for each thing asked.
use crate::common;
use common::*;

const NIGHTLY: &str = r#"
[on]
dispatch = ["nightly"]

[[jobs]]
id = "build"
runs-on = ["mac"]
runners = [4]
steps = ["make"]

[[jobs]]
id = "mirror"
runs-on = ["mac"]
runners = [4]
needs = ["build"]
steps = ["mirror"]
"#;

fn nightlies(world: &World) -> Vec<Run> {
    world.runs(Event::Dispatch {
        event_type: "nightly".into(),
    })
}

#[test]
fn a_dispatch_meets_the_very_gate_a_push_meets_for_a_writer_a_stranger_and_an_agent() {
    let mut world = World::new();
    let tip = world.main_with(NIGHTLY);
    let agent = world.agent(77);
    for (key, admitted) in [(WRITER.0, true), (STRANGER.0, false)] {
        let name = format!("probe-{}", key.len());
        let push = world.push_op(None, tip, &name);
        let _ = world.by(key, forge::PROGRAM, &push);
        assert_eq!(world.head(&name).is_some(), admitted);
        let before = nightlies(&world).len();
        let payload = key.to_vec();
        let sent = world.by(key, forge::PROGRAM, &world.dispatch("nightly", &payload));
        assert_eq!(sent.is_ok(), admitted);
        assert_eq!(nightlies(&world).len() > before, admitted);
    }
    let before = nightlies(&world).len();
    let sent = world.as_agent(agent, &world.dispatch("nightly", b"agent"));
    assert!(sent.is_err(), "an agent no list names");
    assert_eq!(nightlies(&world).len(), before);
}

#[test]
fn a_dispatch_hands_its_payload_to_the_jobs_of_the_files_that_name_its_event() {
    let mut world = World::new();
    let files = [("ci.toml", BUILD), ("nightly.toml", NIGHTLY)];
    let tip = world.commit(&[], &files);
    world.push(None, tip, "topic");

    let at = Revision::Oid(tip.to_hex());
    let nightly = world.dispatch_at("nightly", b"from the test", at);
    world.by(WRITER.0, forge::PROGRAM, &nightly).unwrap();

    let runs = nightlies(&world);
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].workflow, "nightly.toml");
    assert_eq!(runs[0].by, Some(Principal::Account(WRITER.1)));
    let offers = world.offered(MAC.1);
    let payload = ("DISPATCH_PAYLOAD".to_owned(), "from the test".to_owned());
    assert_eq!(offers[0].env, [payload]);
    assert!(offers[0].ahead, "whoever dispatched it waits on it");
}

#[test]
fn a_payload_that_is_not_text_errs_only_the_files_that_name_its_event() {
    let mut world = World::new();
    let commit = world.main_with(NIGHTLY).to_hex();
    world.forge(&world.dispatch("deploy", &[0xff])).unwrap();
    assert!(world.statuses(&commit).is_empty());

    world.forge(&world.dispatch("nightly", &[0xff])).unwrap();

    let why = "the dispatch's payload is not UTF-8 text, which DISPATCH_PAYLOAD hands its jobs";
    let runs = nightlies(&world);
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].error.as_deref(), Some(why));
    assert!(world.checks(&commit).is_empty());
    let errored = ("ci.toml".to_owned(), CheckState::Errored);
    assert_eq!(world.statuses(&commit), [errored]);
}

#[test]
fn a_run_overtaken_at_its_own_commit_leaves_the_newer_runs_statuses_standing() {
    let mut world = World::new();
    let commit = world.main_with(NIGHTLY).to_hex();
    world.forge(&world.dispatch("nightly", b"first")).unwrap();
    let old = world.check(&commit, "build");
    world.claim(old.id);
    world.forge(&world.dispatch("nightly", b"second")).unwrap();

    for job in ["build", "mirror"] {
        let newer = world.check(&commit, job);
        assert_ne!(newer.run, old.run);
        world.pass(newer.id);
    }

    let olds = world.checks(&commit).into_iter();
    let mut olds = olds.filter(|check| check.run == old.run);
    assert!(olds.all(|check| check.state == State::Superseded));
    let standing = [
        ("ci.toml#build".to_owned(), CheckState::Passed),
        ("ci.toml#mirror".to_owned(), CheckState::Passed),
    ];
    assert_eq!(world.statuses(&commit), standing);
    assert!(world.mac(&passed(old.id)).is_err());
}

#[test]
fn an_older_run_that_ends_says_nothing_over_a_newer_one_at_its_commit() {
    for (newer_passed, says) in [(true, CheckState::Passed), (false, CheckState::Pending)] {
        let mut world = World::new();
        let both = BUILD.replace("push = ", "dispatch = [\"nightly\"]\npush = ");
        let commit = world.main_with(&both).to_hex();
        let pushed = world.check(&commit, "build").id;
        world.claim(pushed);
        world.forge(&world.dispatch("nightly", b"")).unwrap();
        let dispatched = world.check(&commit, "build").id;
        assert_ne!(dispatched, pushed);
        if newer_passed {
            world.pass(dispatched);
        }

        world.mac(&failed(pushed)).unwrap();

        assert_eq!(world.check_by_id(pushed).state, State::Failed);
        assert_eq!(world.status(&commit, "ci.toml#build"), Some(says));
    }
}

#[test]
fn a_dispatch_is_answered_by_a_run_with_the_same_inputs_going_or_passed() {
    let mut world = World::new();
    let extra = "inputs = [{path = 'extra', forge = {repo = 'project', rev = 'extra'}}]";
    let workflow = format!("{NIGHTLY}{extra}").replace("[on]", "[on]\nsupersede = 'latest'");
    let tip = world.main_with(&workflow);
    world.push(None, tip, "extra");
    let commit = tip.to_hex();
    let release = world.dispatch("nightly", b"");
    world.forge(&release).unwrap();
    let build = world.check(&commit, "build");
    world.claim(build.id);
    world.forge(&release).unwrap();
    assert_eq!(world.checks(&commit).len(), 2);
    let answered = nightlies(&world).pop().expect("the second dispatch's run");
    let why = answered.error.expect("it says which run answers it");
    assert!(
        why.starts_with(&format!("run {} already answers", build.run)),
        "{why}"
    );

    let moved = world.commit(&[tip], &[]);
    world.push(Some(tip), moved, "extra");
    world.forge(&release).unwrap();

    let runs = world.checks(&commit);
    assert_eq!(runs.len(), 4);
    let mut replaced = runs.iter().filter(|check| check.run == build.run);
    assert!(replaced.all(|check| check.state == State::Superseded));
    for job in ["build", "mirror"] {
        world.pass(world.check(&commit, job).id);
    }
    world.forge(&release).unwrap();
    assert_eq!(world.checks(&commit).len(), 4);
}
