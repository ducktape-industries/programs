//! Two people press the same button of one repository's checks: what the first one started goes on,
//! once, and whoever turned the workflows on stays named.
use crate::common;
use common::*;

fn rerun(check: u64) -> Op {
    Op::Rerun { check }
}

#[test]
fn two_people_who_run_one_failure_again_get_one_attempt_that_goes_on() {
    let mut world = World::new();
    let commit = world.main_with(BUILD).to_hex();
    let build = world.check(&commit, "build").id;
    world.fail(build);

    world.ci(&rerun(build)).unwrap();
    let again = world.check(&commit, "build");
    world.claim(again.id);
    let second = world.by(WRITER.0, forge_ci::PROGRAM, &rerun(build));

    second.expect("what they ask for goes already");
    assert_eq!(world.check(&commit, "build").id, again.id);
    assert_eq!(world.check_by_id(again.id).state, State::Running);
    assert!(world.waiting_for_mac().is_empty());

    world.ci(&rerun(again.id)).unwrap();
    assert_eq!(world.check_by_id(again.id).state, State::Superseded);
    assert_eq!(world.check(&commit, "build").attempt, 3);
}

#[test]
fn a_failure_runs_again_once_its_newer_attempt_ended_too() {
    let mut world = World::new();
    let commit = world.main_with(BUILD).to_hex();
    let build = world.check(&commit, "build").id;
    world.fail(build);
    world.ci(&rerun(build)).unwrap();
    world.fail(world.check(&commit, "build").id);

    world.ci(&rerun(build)).unwrap();

    let third = world.check(&commit, "build");
    assert_eq!((third.attempt, third.state), (3, State::Queued));
}

#[test]
fn two_triggers_at_one_commit_make_one_run_until_it_ends() {
    let mut world = World::new();
    let commit = world.main_with(BUILD).to_hex();
    let trigger = Op::Trigger {
        repo: REPO.into(),
        commit: commit.clone(),
    };

    world.ci(&trigger).unwrap();
    let first = world.check(&commit, "build").id;
    let second = world.by(WRITER.0, forge_ci::PROGRAM, &trigger);

    second.expect("what they ask for goes already");
    assert_eq!(world.runs(Event::Trigger).len(), 1);
    assert_eq!(world.check(&commit, "build").id, first);

    world.pass(first);
    world.ci(&trigger).unwrap();
    assert_eq!(world.runs(Event::Trigger).len(), 2);
}

#[test]
fn whoever_turned_a_repository_on_stays_named_when_someone_turns_it_on_again() {
    let world = World::new();
    let enrolled = || {
        let asked = Query::Enrolled { repo: REPO.into() };
        match world.ask(&asked) {
            Reply::Enrolled(Some(enrolment)) => read(&enrolment),
            other => panic!("the repository is on: {other:?}"),
        }
    };
    let first = enrolled();

    world.enroll().unwrap();

    assert_eq!(enrolled(), first);
}
