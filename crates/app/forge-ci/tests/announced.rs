//! Each check is announced at its own address as it is asked for, as a runner takes it up and once as
//! it is over, however it ended, and until then LinkEnds says that its end is still to come: whoever
//! waits on a check hears of it, or learns as they come that it is over.
use crate::common;
use common::*;
use store::ends::{LinkEnds, WaitEnd};

type Run = fn(&World, u64);

fn end(world: &World, path: &[&str]) -> Option<WaitEnd> {
    let ask = LinkEnds {
        paths: vec![path.iter().map(|part| (*part).to_owned()).collect()],
        page: PageRequest::default(),
    };
    let Reply::LinkEnds(mut page) = world.ask(&Query::LinkEnds(ask)) else {
        panic!("what ends a wait there");
    };
    page.items.remove(0).1.map(|end| read(&end))
}

fn end_of(world: &World, check: u64) -> Option<WaitEnd> {
    end(world, &["check", &check.to_string()])
}

#[test]
fn a_check_says_its_end_is_to_come_until_it_is_announced_passed_or_failed() {
    let kinds = |world: &World| -> Vec<String> {
        let said = world.announced().into_iter();
        said.map(|said| said.kind).collect()
    };
    let runs: [(Run, &str); 2] = [
        (World::pass, "passed, ok"),
        (World::fail, "failed, exit code 101"),
    ];
    for (run, went) in runs {
        let mut world = World::new();
        let commit = world.main_with(BUILD).to_hex();
        let check = world.check(&commit, "build").id;
        assert_eq!(end_of(&world, check), Some(WaitEnd::Comes));
        assert_eq!(kinds(&world), ["asked"], "nothing ended yet");
        run(&world, check);

        assert_eq!(kinds(&world), ["asked", "started", "ended"]);
        let said = world.announced().remove(2);
        let id = check.to_string();
        let its_own = ducklink::path(forge_ci::PROGRAM, &["check", &id]).unwrap();
        assert_eq!(said.addresses, [its_own]);
        let flags = (said.settles, said.asks, said.closed, said.by);
        assert_eq!(flags, (true, false, true, None));
        let text = format!("check {check}, ci.toml#build on {commit} in {REPO}: {went}");
        assert_eq!(said.text, text);
        assert_eq!(end_of(&world, check), Some(WaitEnd::Came { text }));
    }
}

#[test]
fn a_check_that_ends_without_its_runners_word_is_announced_as_well() {
    let the_one_it_needs_fails = |world: &mut World, _: Oid, build: u64| world.fail(build);
    let ci_is_turned_off = |world: &mut World, _: Oid, _: u64| {
        world.withdraw().unwrap();
    };
    let a_newer_push_comes = |world: &mut World, tip: Oid, _: u64| {
        world.next_main(tip, BUILD_THEN_SIGN);
    };
    let ends: [fn(&mut World, Oid, u64); 3] =
        [the_one_it_needs_fails, ci_is_turned_off, a_newer_push_comes];
    for ends in ends {
        let mut world = World::new();
        let tip = world.main_with(BUILD_THEN_SIGN);
        let commit = tip.to_hex();
        let ids = ["build", "sign"].map(|job| world.check(&commit, job).id);
        ends(&mut world, tip, ids[0]);

        let announced = world.announced();
        for id in ids {
            let check = world.check_by_id(id);
            assert!(!check.state.going(), "{:?}", check.state);
            let its_own = ducklink::path(forge_ci::PROGRAM, &["check", &id.to_string()]);
            let told = (announced.iter()).filter(|said| said.addresses.first() == its_own.as_ref());
            let over: Vec<&str> = (told.filter(|said| said.closed))
                .map(|said| said.kind.as_str())
                .collect();
            let word = match check.state {
                State::Failed => "ended",
                _ => "withdrawn",
            };
            assert_eq!(over, [word], "check {id}, {:?}", check.state);
            assert!(matches!(end_of(&world, id), Some(WaitEnd::Came { .. })));
        }
    }
}

#[test]
fn nothing_ends_a_wait_where_no_check_of_that_number_is_announced() {
    let mut world = World::new();
    let commit = world.main_with(BUILD).to_hex();
    let check = world.check(&commit, "build").id;
    let padded = format!("0{check}");
    let unmade = (check + 1).to_string();
    let run = world.check_by_id(check).run.to_string();
    let elsewhere: [&[&str]; 7] = [
        &[],
        &["check"],
        &["check", &padded],
        &["check", &unmade],
        &["check", "build"],
        &["run", &run],
        &[REPO, "commit", &commit],
    ];
    for path in elsewhere {
        assert_eq!(end(&world, path), None, "{path:?}");
    }
}
