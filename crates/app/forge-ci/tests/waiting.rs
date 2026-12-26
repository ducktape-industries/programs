//! A file whose runs wait for each other (`supersede = "waiting"`): a push's run handed to a runner,
//! and a dispatch's that started, go to their end, however it ends, and of those that came meanwhile
//! only the newest goes next, once.
mod common;
use common::*;

fn waiting(workflow: &str) -> String {
    workflow.replace("[on]", "[on]\nsupersede = 'waiting'")
}

fn started(world: &mut World, workflow: &str) -> (Oid, u64) {
    let first = world.main_with(workflow);
    let build = world.check(&first.to_hex(), "build").id;
    world.claim(build);
    (first, build)
}

#[test]
fn a_started_run_ends_first_and_of_the_newer_ones_only_the_newest_goes_next() {
    for ends in [passed, failed] {
        let mut world = World::new();
        let build = waiting(BUILD);
        let (first, running) = started(&mut world, &build);
        let second = world.next_main(first, &build);
        let third = world.next_main(second, &build);

        assert_eq!(world.check_by_id(running).state, State::Running);
        assert_eq!(
            world.status(&second.to_hex(), "ci.toml#build"),
            Some(superseded_by(third))
        );
        let next = world.check(&third.to_hex(), "build");
        assert_eq!(next.state, State::Waiting);
        assert_eq!(
            next.summary,
            "waits for the run of this file before it to end"
        );
        assert_eq!(
            world.status(&third.to_hex(), "ci.toml#build"),
            Some(CheckState::Pending)
        );
        assert!(world.waiting_for_mac().is_empty());

        world.mac(&ends(running)).unwrap();

        let next = world.check_by_id(next.id);
        assert_eq!((next.state, next.summary.as_str()), (State::Queued, ""));
        assert_eq!(world.waiting_for_mac(), [next.id]);
        world.pass(next.id);
        assert_eq!(
            world.status(&third.to_hex(), "ci.toml#build"),
            Some(CheckState::Passed)
        );
    }
}

#[test]
fn the_next_run_waits_until_every_job_of_the_started_one_ended() {
    let mut world = World::new();
    let both = waiting(BUILD_THEN_SIGN);
    let (first, build) = started(&mut world, &both);
    let second = world.next_main(first, &both);
    world.mac(&passed(build)).unwrap();

    let sign = world.check(&first.to_hex(), "sign").id;
    assert_eq!(world.waiting_for_mac(), [sign]);

    world.pass(sign);

    let next = world.check(&second.to_hex(), "build").id;
    assert_eq!(world.waiting_for_mac(), [next]);
    let its_sign = world.check(&second.to_hex(), "sign");
    assert_eq!(its_sign.state, State::Waiting);
    assert_eq!(its_sign.summary, "");
    world.pass(next);
    assert_eq!(world.waiting_for_mac(), [its_sign.id]);
}

#[test]
fn a_pushs_run_keeps_its_place_before_a_runner_that_has_not_come_to_it() {
    let mut world = World::new();
    let build = waiting(BUILD);
    let first = world.main_with(&build);
    let handed = world.check(&first.to_hex(), "build").id;
    let second = world.next_main(first, &build);
    let third = world.next_main(second, &build);

    assert_eq!(world.waiting_for_mac(), [handed]);
    assert_eq!(
        world.status(&second.to_hex(), "ci.toml#build"),
        Some(superseded_by(third))
    );
    let next = world.check(&third.to_hex(), "build");
    assert_eq!(next.state, State::Waiting);

    world.pass(handed);

    assert_eq!(world.waiting_for_mac(), [next.id]);
}

#[test]
fn a_dispatchs_run_that_has_not_started_gives_way_at_once() {
    let mut world = World::new();
    let release = waiting(BUILD).replace("push = [\"main\"]", "dispatch = [\"stable\"]");
    let first = world.main_with(&release);
    world.forge(&world.dispatch("stable", b"")).unwrap();
    let second = world.next_main(first, &release);
    world.forge(&world.dispatch("stable", b"")).unwrap();

    assert_eq!(
        world.status(&first.to_hex(), "ci.toml#build"),
        Some(superseded_by(second))
    );
    let newest = world.check(&second.to_hex(), "build").id;
    assert_eq!(world.waiting_for_mac(), [newest]);
}

#[test]
fn a_check_no_runner_came_to_is_offered_again_and_the_next_run_goes_once_it_ends() {
    let mut world = World::new();
    let build = waiting(BUILD);
    let first = world.main_with(&build);
    let unclaimed = world.check(&first.to_hex(), "build").id;
    let second = world.next_main(first, &build);
    let next = world.check(&second.to_hex(), "build").id;

    world.ci(&Op::Rerun { check: unclaimed }).unwrap();

    assert_eq!(world.check_by_id(unclaimed).state, State::Superseded);
    let again = world.check(&first.to_hex(), "build");
    assert_eq!((again.attempt, again.state), (2, State::Queued));
    assert_eq!(world.waiting_for_mac(), [again.id]);
    assert_eq!(world.check_by_id(next).state, State::Waiting);

    world.fail(again.id);

    assert_eq!(world.waiting_for_mac(), [next]);
}

#[test]
fn a_file_waits_for_its_own_runs_on_its_own_line_alone() {
    let mut world = World::new();
    let release = waiting(BUILD)
        .replace("build", "release")
        .replace("push = ", "dispatch = [\"stable\"]\npush = ");
    let files = [("release.toml", release.as_str()), ("tests.toml", BUILD)];
    let first = world.commit(&[], &files);
    world.push(None, first, "main");
    for job in ["release", "build"] {
        world.claim(world.check(&first.to_hex(), job).id);
    }
    let second = world.commit(&[first], &files);
    world.push(Some(first), second, "main");

    let tests = world.check(&second.to_hex(), "build").id;
    assert_eq!(world.waiting_for_mac(), [tests]);
    let pushed = world.check(&second.to_hex(), "release");
    assert_eq!(pushed.state, State::Waiting);

    world.forge(&world.dispatch("stable", b"")).unwrap();

    let dispatched = world.check(&second.to_hex(), "release");
    assert_ne!(dispatched.run, pushed.run);
    assert_eq!(world.waiting_for_mac(), [tests, dispatched.id]);
    assert_eq!(world.check_by_id(pushed.id).state, State::Waiting);
}

#[test]
fn a_run_that_gives_way_leaves_its_commit_to_the_run_of_another_line_there() {
    for has_passed in [false, true] {
        let mut world = World::new();
        let both = waiting(BUILD).replace("push = ", "dispatch = [\"nightly\"]\npush = ");
        let (first, _) = started(&mut world, &both);
        let second = world.commit(&[first], &[("ci.toml", &both)]);
        world.push(None, second, "topic");
        let at = Revision::Oid(second.to_hex());
        let nightly = world.dispatch_at("nightly", b"", at);
        world.forge(&nightly).unwrap();
        let dispatched = world.check(&second.to_hex(), "build").id;
        world.claim(dispatched);
        if has_passed {
            world.mac(&passed(dispatched)).unwrap();
        }
        world.push(Some(first), second, "main");
        let pushed = world.check(&second.to_hex(), "build").id;
        assert_ne!(pushed, dispatched);
        assert_eq!(world.check_by_id(pushed).state, State::Waiting);

        world.next_main(second, &both);

        assert_eq!(world.check_by_id(pushed).state, State::Superseded);
        let says = match has_passed {
            true => CheckState::Passed,
            false => CheckState::Pending,
        };
        assert_eq!(world.status(&second.to_hex(), "ci.toml#build"), Some(says));
    }
}

#[test]
fn a_check_run_again_holds_the_next_run_until_the_new_attempt_ends() {
    let mut world = World::new();
    let build = waiting(BUILD);
    let (first, lost) = started(&mut world, &build);
    let second = world.next_main(first, &build);
    let next = world.check(&second.to_hex(), "build").id;
    assert!(world.ci(&Op::Rerun { check: next }).is_err());

    world.ci(&Op::Rerun { check: lost }).unwrap();

    let again = world.check(&first.to_hex(), "build").id;
    assert_eq!(world.waiting_for_mac(), [again]);
    world.fail(again);
    assert_eq!(world.waiting_for_mac(), [next]);
}

#[test]
fn a_run_whose_last_check_ends_as_it_is_run_again_lets_the_next_one_go() {
    let mut world = World::new();
    let both = waiting(BUILD_THEN_SIGN);
    let (first, build) = started(&mut world, &both);
    world.mac(&passed(build)).unwrap();
    let lost = world.check(&first.to_hex(), "sign").id;
    world.claim(lost);
    let second = world.next_main(first, &both);
    world.ci(&Op::Rerun { check: build }).unwrap();
    world.fail(world.check(&first.to_hex(), "build").id);
    let next = world.check(&second.to_hex(), "build").id;
    assert_eq!(world.check_by_id(next).state, State::Waiting);

    world.ci(&Op::Rerun { check: lost }).unwrap();

    assert_eq!(world.check_by_id(lost).state, State::Superseded);
    let again = world.check(&first.to_hex(), "sign");
    assert_eq!(again.state, State::Skipped);
    assert_eq!(world.waiting_for_mac(), [next]);
}

#[test]
fn a_failed_run_is_run_again_beside_the_next_one_and_the_one_after_waits_for_both() {
    let mut world = World::new();
    let build = waiting(BUILD);
    let (first, running) = started(&mut world, &build);
    let second = world.next_main(first, &build);
    world.mac(&failed(running)).unwrap();
    let next = world.check(&second.to_hex(), "build").id;
    world.claim(next);

    world.ci(&Op::Rerun { check: running }).unwrap();

    let again = world.check(&first.to_hex(), "build").id;
    assert_eq!(world.waiting_for_mac(), [again]);
    world.claim(again);
    let third = world.next_main(second, &build);
    let last = world.check(&third.to_hex(), "build").id;
    world.mac(&failed(again)).unwrap();
    assert_eq!(world.check_by_id(last).state, State::Waiting);
    world.mac(&passed(next)).unwrap();
    assert_eq!(world.waiting_for_mac(), [last]);
}

#[test]
fn a_run_somebody_stops_lets_the_next_one_go() {
    let mut world = World::new();
    let build = waiting(BUILD);
    let (first, running) = started(&mut world, &build);
    let second = world.next_main(first, &build);
    let next = world.check(&second.to_hex(), "build").id;

    let run = world.check_by_id(running).run;
    world.ci(&Op::Stop { run }).unwrap();

    assert_eq!(world.check_by_id(running).state, State::Superseded);
    assert_eq!(world.waiting_for_mac(), [next]);
}

#[test]
fn a_run_stopped_while_it_waits_never_goes() {
    let mut world = World::new();
    let build = waiting(BUILD);
    let (first, running) = started(&mut world, &build);
    let second = world.next_main(first, &build);
    let next = world.check(&second.to_hex(), "build");

    world.ci(&Op::Stop { run: next.run }).unwrap();
    world.mac(&passed(running)).unwrap();

    assert_eq!(world.check_by_id(next.id).state, State::Superseded);
    assert!(world.waiting_for_mac().is_empty());
}

#[test]
fn turning_ci_off_leaves_no_run_waiting() {
    let mut world = World::new();
    let build = waiting(BUILD);
    let (first, running) = started(&mut world, &build);
    let second = world.next_main(first, &build);
    let next = world.check(&second.to_hex(), "build").id;

    world.withdraw().unwrap();

    for check in [running, next] {
        assert_eq!(world.check_by_id(check).state, State::Superseded);
    }
    world.enroll().unwrap();
    world.ci(&Op::Rerun { check: next }).unwrap();
    let again = world.check(&second.to_hex(), "build").id;
    assert_eq!(world.waiting_for_mac(), [again]);
}

#[test]
fn a_file_that_now_replaces_its_runs_ends_the_started_one_and_the_one_that_waits() {
    let mut world = World::new();
    let build = waiting(BUILD);
    let (first, running) = started(&mut world, &build);
    let second = world.next_main(first, &build);
    let waits = world.check(&second.to_hex(), "build").id;
    let latest = BUILD.replace("[on]", "[on]\nsupersede = 'latest'");

    let third = world.next_main(second, &latest);

    for check in [running, waits] {
        assert_eq!(world.check_by_id(check).state, State::Superseded);
    }
    let newest = world.check(&third.to_hex(), "build").id;
    assert_eq!(world.waiting_for_mac(), [newest]);
}
