//! A run somebody stops: what of it still goes ends superseded, never red, and its first check run
//! again starts the rest.
use crate::common;
use common::*;

fn a_release(world: &mut World) -> (String, Check) {
    let release = BUILD_THEN_SIGN.replace("push = [\"main\"]", "dispatch = [\"stable\"]");
    let commit = world.main_with(&release).to_hex();
    world.forge(&world.dispatch("stable", b"")).unwrap();
    let build = world.check(&commit, "build");
    (commit, build)
}

#[test]
fn a_stopped_release_reads_superseded_and_its_first_check_run_again_starts_the_rest() {
    let mut world = World::new();
    let (commit, build) = a_release(&mut world);
    world.claim(build.id);

    world.ci(&Op::Stop { run: build.run }).unwrap();

    for job in ["build", "sign"] {
        let check = world.check(&commit, job);
        assert_eq!(check.state, State::Superseded, "{job}");
        assert_eq!(check.summary, format!("stopped by account {}", OWNER.1));
        let status = world.status(&commit, &format!("ci.toml#{job}"));
        assert_eq!(status, Some(CheckState::Superseded { by: None }), "{job}");
    }
    assert!(world.mac(&passed(build.id)).is_err());

    world.ci(&Op::Rerun { check: build.id }).unwrap();

    let again = world.check(&commit, "build");
    assert_eq!((again.attempt, again.state), (2, State::Queued));
    assert_eq!(world.check(&commit, "sign").state, State::Waiting);
    world.pass(again.id);
    assert_eq!(world.check(&commit, "sign").state, State::Queued);
}

#[test]
fn a_check_run_again_in_a_run_a_newer_one_replaced_starts_nothing_after_it() {
    for (ends_first, sign_ended) in [(true, State::Skipped), (false, State::Superseded)] {
        let mut world = World::new();
        let first = world.main_with(BUILD_THEN_SIGN);
        let build = world.check(&first.to_hex(), "build").id;
        match ends_first {
            true => world.fail(build),
            false => world.claim(build),
        }
        let second = world.next_main(first, BUILD_THEN_SIGN).to_hex();
        world.pass(world.check(&second, "build").id);
        world.pass(world.check(&second, "sign").id);
        let sign = world.check(&first.to_hex(), "sign");
        assert_eq!(sign.state, sign_ended);

        world.ci(&Op::Rerun { check: build }).unwrap();
        world.pass(world.check(&first.to_hex(), "build").id);

        assert_eq!(world.check(&first.to_hex(), "sign"), sign);
    }
}

#[test]
fn whoever_may_push_stops_a_run_that_goes_and_no_other() {
    let mut world = World::new();
    let (_, build) = a_release(&mut world);
    let stop = |world: &World, key: &[u8], run| world.by(key, forge_ci::PROGRAM, &Op::Stop { run });

    let by_a_stranger = stop(&world, STRANGER.0, build.run).unwrap_err();
    assert_eq!(by_a_stranger.code, code::UNAUTHORIZED);
    let unknown = stop(&world, WRITER.0, build.run + 100).unwrap_err();
    assert_eq!(unknown.code, code::NOT_FOUND);

    stop(&world, WRITER.0, build.run).unwrap();

    let ended = stop(&world, WRITER.0, build.run).unwrap_err();
    assert_eq!(ended.code, code::WRONG_STATE);
}

#[test]
fn a_merge_lines_run_is_its_lines_to_end() {
    let mut world = World::new();
    let staged = world.staged_with(ON_MERGE_ONLY, &["ci.toml#build"]);
    let build = world.check(&staged, "build");

    let refused = world.ci(&Op::Stop { run: build.run }).unwrap_err();

    assert_eq!(refused.code, code::WRONG_STATE);
    assert!(refused.message.contains("MergeLeave"), "{refused}");
    assert_eq!(world.check_by_id(build.id).state, State::Queued);
}
