//! A file whose runs wait for each other (`supersede = "waiting"`): a push's run handed to a runner,
//! and a dispatch's that started, go to their end, however it ends, and of those that came meanwhile
//! only the newest goes next, once, with its inputs as they stand then.
use crate::common;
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

const RELEASE: &str = r#"
[on]
dispatch = ["stable"]
supersede = "waiting"

[[jobs]]
id = "build"
runs-on = ["mac"]
runners = [4]
steps = ["make"]
inputs = [{path = "codes", forge = {repo = "project", rev = "codes"}}]
"#;

struct OneGoesAndOneWaits {
    goes: u64,
    waits: Check,
    main: Oid,
    codes: Oid,
}

fn one_release_goes_and_one_waits(world: &mut World) -> OneGoesAndOneWaits {
    let codes = world.commit(&[], &[]);
    world.push(None, codes, "codes");
    let first = world.main_with(RELEASE);
    world.forge(&world.dispatch("stable", b"")).unwrap();
    let goes = world.check(&first.to_hex(), "build").id;
    world.claim(goes);
    let main = world.next_main(first, RELEASE);
    let stable = world.dispatch("stable", b"");
    world.asks(forge::PROGRAM, &stable).unwrap();
    let waits = world.check(&main.to_hex(), "build");
    assert_eq!(waits.state, State::Waiting);
    OneGoesAndOneWaits {
        goes,
        waits,
        main,
        codes,
    }
}

fn next_codes(world: &mut World, codes: Oid) -> Oid {
    let next = world.commit(&[codes], &[]);
    world.push(Some(codes), next, "codes");
    next
}

#[test]
fn a_run_that_waited_reads_its_inputs_as_its_turn_comes_and_keeps_its_own_commit() {
    let mut world = World::new();
    let release = one_release_goes_and_one_waits(&mut world);
    let published = next_codes(&mut world, release.codes).to_hex();
    world.next_main(release.main, RELEASE);
    let of_the_one_that_goes = world.input_commit(release.goes, "codes");
    assert_eq!(of_the_one_that_goes, release.codes.to_hex());

    world.mac(&passed(release.goes)).unwrap();

    let next = world.check_by_id(release.waits.id);
    assert_eq!((next.state, next.summary.as_str()), (State::Queued, ""));
    assert_eq!(next.commit, release.main.to_hex());
    assert_eq!(world.input_commit(next.id, "codes"), published);
}

#[test]
fn a_run_whose_input_is_gone_as_its_turn_comes_says_so_and_reads_it_as_it_is_run_again() {
    let mut world = World::new();
    let release = one_release_goes_and_one_waits(&mut world);
    let gone = forge::Op::DeleteBranch {
        repo: REPO.into(),
        branch: b"refs/heads/codes".to_vec(),
        expected: release.codes.to_hex(),
    };
    world.forge(&gone).unwrap();

    world.mac(&passed(release.goes)).unwrap();

    let ended = world.check_by_id(release.waits.id);
    let why = world.run(ended.run).unwrap().error.expect("it says why");
    let names_it = r#"job "build": input "codes" names project at codes, which forge cannot read"#;
    assert!(why.starts_with(names_it), "{why}");
    assert_eq!((ended.state, &ended.summary), (State::Skipped, &why));
    let at = release.main.to_hex();
    let status = world.status(&at, "ci.toml#build");
    assert_eq!(status, Some(CheckState::Errored));
    assert!(world.waiting_for_mac().is_empty());
    let told = world.sent().pop().unwrap().ended.expect("it is over");
    assert_eq!(told.went, WorkWent::Failed);
    let first_line = why.lines().next().unwrap();
    assert!(told.said.contains(first_line), "{}", told.said);

    let again = Op::Rerun { check: ended.id };
    let refused = world.ci(&again).unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE);
    assert!(refused.message.contains(&why), "{refused}");
    let back = world.commit(&[], &[]);
    world.push(None, back, "codes");
    world.ci(&again).unwrap();

    let build = world.check(&at, "build");
    assert_eq!((build.attempt, build.state), (2, State::Queued));
    assert_eq!(world.input_commit(build.id, "codes"), back.to_hex());
    assert_eq!(world.run(build.run).unwrap().error, None);
}

#[test]
fn a_run_stopped_as_it_waited_reads_its_inputs_as_it_is_run_again_and_keeps_them_once_it_ran() {
    let mut world = World::new();
    let release = one_release_goes_and_one_waits(&mut world);
    let run = release.waits.run;
    world.ci(&Op::Stop { run }).unwrap();
    let published = next_codes(&mut world, release.codes);

    let check = release.waits.id;
    world.ci(&Op::Rerun { check }).unwrap();

    let at = release.main.to_hex();
    let second = world.check(&at, "build").id;
    assert_eq!(world.input_commit(second, "codes"), published.to_hex());
    world.fail(second);
    next_codes(&mut world, published);

    world.ci(&Op::Rerun { check: second }).unwrap();

    let third = world.check(&at, "build").id;
    assert_ne!(third, second);
    assert_eq!(world.input_commit(third, "codes"), published.to_hex());
}

#[test]
fn a_run_that_waits_answers_a_dispatch_of_its_commit_wherever_its_inputs_have_moved() {
    let mut world = World::new();
    let release = one_release_goes_and_one_waits(&mut world);
    let published = next_codes(&mut world, release.codes).to_hex();

    world.forge(&world.dispatch("stable", b"")).unwrap();

    let stable = Event::Dispatch {
        event_type: "stable".into(),
    };
    let newest = world.runs(stable).pop().expect("the dispatch's own run");
    let why = newest.error.expect("it says which run answers it");
    let answers = format!("run {} already answers this dispatch", release.waits.run);
    assert!(why.starts_with(&answers), "{why}");
    let waits = release.waits.id;
    assert_eq!(world.check_by_id(waits).state, State::Waiting);
    world.mac(&passed(release.goes)).unwrap();
    assert_eq!(world.waiting_for_mac(), [waits]);
    assert_eq!(world.input_commit(waits, "codes"), published);
}
