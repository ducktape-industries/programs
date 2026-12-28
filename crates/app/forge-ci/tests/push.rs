//! A push and forge-ci apart: the push lands whatever forge-ci does with it, and forge-ci acts only
//! where someone who may change a repository's settings turned it on.
use crate::common;
use common::*;

const LAST_CHECK: &[u8] = b"last-check";

#[test]
fn a_push_lands_though_ci_cannot_even_book_its_own_step() {
    let mut world = World::with_a_broken_scheduler();
    world.enroll().unwrap();

    let tip = world.main_with(BUILD);

    assert!(world.checks(&tip.to_hex()).is_empty());
}

#[test]
fn a_step_that_is_refused_leaves_the_push_and_a_run_and_a_status_that_say_why() {
    let mut world = World::new();
    let ci = world.chain.host(forge_ci::PROGRAM).clone();
    ci.borrow_mut()
        .state
        .insert(LAST_CHECK.to_vec(), vec![0xff]);

    let tip = world.main_with(BUILD);

    let commit = tip.to_hex();
    let runs = world.pushes();
    let [run] = &runs[..] else {
        panic!("the refused step left one run, not {}", runs.len());
    };
    let why = run.error.as_deref().expect("the run says why");
    assert!(why.contains("last-check"), "{why}");
    assert_eq!(run.commit, commit);
    assert_eq!(run.by, Some(Principal::Account(OWNER.1)));
    assert!(world.checks(&commit).is_empty());
    let errored = (".forge/workflows".to_owned(), CheckState::Errored);
    assert_eq!(world.statuses(&commit), [errored]);
}

#[test]
fn a_repository_nobody_turned_ci_on_for_starts_nothing() {
    let mut world = World::off();
    world.enroll().unwrap();
    world.withdraw().unwrap();

    let tip = world.main_with(BUILD);
    let nightly = BUILD.replace("push = [\"main\"]", "dispatch = [\"nightly\"]");
    let next = world.next_main(tip, &nightly);
    world.forge(&world.dispatch("nightly", b"")).unwrap();

    for commit in [tip, next] {
        assert!(world.checks(&commit.to_hex()).is_empty());
        assert!(world.statuses(&commit.to_hex()).is_empty());
    }
    assert!(world.pushes().is_empty());
}

#[test]
fn ci_is_turned_on_and_off_by_whoever_may_change_the_repositorys_settings() {
    let world = World::off();
    let on = Op::Enroll {
        repo: REPO.into(),
        change: None,
    };
    let off = Op::Withdraw { repo: REPO.into() };
    for (key, _) in [WRITER, STRANGER] {
        for op in [&on, &off] {
            let refused = world.by(key, forge_ci::PROGRAM, op).unwrap_err();
            assert_eq!(refused.code, code::UNAUTHORIZED, "{refused:?}");
        }
    }
    let enrolled = Query::Enrolled { repo: REPO.into() };
    assert_eq!(world.ask(&enrolled), Reply::Enrolled(None));

    world.enroll().unwrap();

    let Reply::Enrolled(Some(enrolment)) = world.ask(&enrolled) else {
        panic!("the owner turned it on");
    };
    assert_eq!(read(&enrolment).by, OWNER.1);
    let repos = Query::Repos {
        page: PageRequest::default(),
    };
    let Reply::Repos(repos) = world.ask(&repos) else {
        panic!("repos answer Repos");
    };
    assert_eq!(repos.items, [(REPO.to_owned(), enrolment)]);
}

#[test]
fn turning_ci_off_ends_what_is_going_there() {
    let mut world = World::new();
    let tip = world.main_with(BUILD_THEN_SIGN);
    let commit = tip.to_hex();
    world.claim(world.check(&commit, "build").id);

    world.withdraw().unwrap();

    for job in ["build", "sign"] {
        let check = world.check(&commit, job);
        assert_eq!(check.state, State::Superseded);
        assert_eq!(
            check.summary,
            "superseded: forge-ci was turned off for project"
        );
    }
    let build = world.check(&commit, "build").id;
    assert!(world.mac(&passed(build)).is_err());
}

#[test]
fn a_push_queues_each_job_and_reports_it_from_cis_own_account() {
    let mut world = World::new();
    let commit = world.main_with(BUILD_THEN_SIGN).to_hex();
    let build = world.check(&commit, "build");
    assert_eq!(build.state, State::Queued);
    assert_eq!(world.check(&commit, "sign").state, State::Waiting);
    assert_eq!(world.waiting_for_mac(), [build.id]);
    assert_eq!(
        world.status(&commit, "ci.toml#build"),
        Some(CheckState::Pending)
    );

    let claim = Op::Claim {
        check: build.id,
        at: None,
    };
    let stranger = world.ci(&claim).unwrap_err();
    assert_eq!(stranger.code, code::UNAUTHORIZED);
    world.claim(build.id);
    assert_eq!(world.check(&commit, "build").state, State::Running);
    assert!(world.waiting_for_mac().is_empty());
    world.mac(&passed(build.id)).unwrap();

    let sign = world.check(&commit, "sign");
    assert_eq!(sign.state, State::Queued);
    let met = Need {
        job: "build".into(),
        check: Some(build.id),
    };
    assert_eq!(sign.needs, [met]);
    assert_eq!(
        world.status(&commit, "ci.toml#build"),
        Some(CheckState::Passed)
    );
}

#[test]
fn a_run_reads_back_by_its_id_with_who_started_it() {
    let mut world = World::new();
    let commit = world.main_with(BUILD).to_hex();
    let build = world.check(&commit, "build");

    let run = world.run(build.run).expect("the check's run");

    assert_eq!((run.id, run.commit.as_str()), (build.run, commit.as_str()));
    assert_eq!(run.by, Some(Principal::Account(OWNER.1)));
    assert_eq!(run.jobs, ["build"]);
    assert_eq!(world.run(build.run + 100), None);
}

#[test]
fn a_push_runs_a_file_that_names_its_branch_or_what_it_starts_with() {
    let mut world = World::new();
    let releases = BUILD.replace("push = [\"main\"]", "push = [\"release/*\"]");
    let tip = world.commit(&[], &[("releases.toml", &releases)]);
    world.push(None, tip, "main");
    assert!(world.checks(&tip.to_hex()).is_empty());

    world.push(None, tip, "release/1.0");

    assert_eq!(world.jobs(&tip.to_hex()), ["build"]);
}

#[test]
fn a_file_that_does_not_read_makes_a_run_that_says_why_and_leaves_the_others() {
    let mut world = World::new();
    let broken = BUILD.replace("[on]", "[on");
    let tip = world.commit(&[], &[("broken.toml", &broken), ("ci.toml", BUILD)]);
    world.push(None, tip, "main");

    let commit = tip.to_hex();
    assert_eq!(world.jobs(&commit), ["build"]);
    assert_eq!(
        world.status(&commit, "broken.toml"),
        Some(CheckState::Errored)
    );
    let errored = world.pushes().into_iter().find(|run| run.error.is_some());
    assert_eq!(errored.expect("its run").workflow, "broken.toml");
}

#[test]
fn what_a_failed_need_skipped_waits_again_as_soon_as_that_need_is_run_again() {
    let mut world = World::new();
    let announced =
        "[[jobs]]\nid = 'announce'\nrunners = [4]\nneeds = ['sign']\nsteps = ['announce']";
    let commit = world
        .main_with(&format!("{BUILD_THEN_SIGN}\n{announced}"))
        .to_hex();
    let build = world.check(&commit, "build").id;
    world.fail(build);
    let stand = |world: &World, state, says: CheckState| {
        for job in ["sign", "announce"] {
            assert_eq!(world.check(&commit, job).state, state, "{job}");
            let status = world.status(&commit, &format!("ci.toml#{job}"));
            assert_eq!(status, Some(says.clone()), "{job}");
        }
    };
    stand(&world, State::Skipped, CheckState::Errored);

    world.ci(&Op::Rerun { check: build }).unwrap();
    stand(&world, State::Waiting, CheckState::Pending);
    let second = world.check(&commit, "build");
    assert_eq!(second.attempt, 2);
    world.fail(second.id);
    stand(&world, State::Skipped, CheckState::Errored);

    world.ci(&Op::Rerun { check: second.id }).unwrap();
    world.pass(world.check(&commit, "build").id);

    let sign = world.check(&commit, "sign");
    assert_eq!((sign.attempt, sign.state), (3, State::Queued));
    assert_eq!(world.check(&commit, "announce").state, State::Waiting);
}

#[test]
fn a_job_with_another_need_still_failed_stays_skipped() {
    let mut world = World::new();
    let commit = world
        .main_with(
            &(BUILD.to_owned()
                + "[[jobs]]\nid = 'lint'\nrunners = [4]\nsteps = ['lint']\n\
                   [[jobs]]\nid = 'sign'\nrunners = [4]\nneeds = ['build', 'lint']\nsteps = ['sign']"),
        )
        .to_hex();
    let build = world.check(&commit, "build").id;
    let lint = world.check(&commit, "lint").id;
    world.fail(build);
    world.fail(lint);

    world.ci(&Op::Rerun { check: build }).unwrap();
    world.pass(world.check(&commit, "build").id);
    let sign = world.check(&commit, "sign");
    assert_eq!((sign.attempt, sign.state), (1, State::Skipped));

    world.ci(&Op::Rerun { check: lint }).unwrap();
    world.pass(world.check(&commit, "lint").id);
    let sign = world.check(&commit, "sign");
    assert_eq!((sign.attempt, sign.state), (2, State::Queued));
}

#[test]
fn the_newest_runs_of_an_event_come_first_a_page_at_a_time() {
    let mut world = World::new();
    let mut tip = world.main_with(BUILD);
    let mut pushed = vec![tip.to_hex()];
    for _ in 0..4 {
        tip = world.next_main(tip, BUILD);
        pushed.insert(0, tip.to_hex());
    }
    let mut after = None;
    let mut read_so_far = Vec::new();
    loop {
        let asked = Query::Latest {
            repo: REPO.into(),
            event: Event::Push {
                reference: MAIN.to_vec(),
            },
            page: PageRequest {
                after,
                limit: Some(2),
            },
        };
        let Reply::Latest(page) = world.ask(&asked) else {
            panic!("another reply");
        };
        read_so_far.extend(page.items.iter().map(|run| read(run).commit));
        after = page.next;
        if after.is_none() {
            break;
        }
    }
    assert_eq!(read_so_far, pushed);
}

#[test]
fn a_rerun_of_a_running_check_leaves_its_status_pending() {
    let mut world = World::new();
    let commit = world.main_with(BUILD_THEN_SIGN).to_hex();
    let build = world.check(&commit, "build").id;
    world.claim(build);

    world.ci(&Op::Rerun { check: build }).unwrap();

    assert_eq!(world.check(&commit, "build").attempt, 2);
    assert_eq!(world.check_by_id(build).state, State::Superseded);
    assert_eq!(
        world.status(&commit, "ci.toml#build"),
        Some(CheckState::Pending)
    );
}

#[test]
fn the_next_push_replaces_what_its_branch_has_not_started() {
    let mut world = World::new();
    let first = world.main_with(BUILD_THEN_SIGN);
    let second = world.next_main(first, BUILD_THEN_SIGN);

    let old = world.check(&first.to_hex(), "build");
    assert_eq!(old.state, State::Superseded);
    assert_eq!(
        world.status(&first.to_hex(), "ci.toml#build"),
        Some(superseded_by(second))
    );
    let new = world.check(&second.to_hex(), "build");
    assert_eq!(new.state, State::Queued);
    assert_eq!(world.waiting_for_mac(), [new.id]);
}

#[test]
fn a_started_run_goes_on_past_newer_pushes_that_replace_each_other() {
    let mut world = World::new();
    let first = world.main_with(BUILD);
    let started = world.check(&first.to_hex(), "build").id;
    world.claim(started);
    let second = world.next_main(first, BUILD);
    let third = world.next_main(second, BUILD);

    assert_eq!(world.check_by_id(started).state, State::Running);
    assert_eq!(
        world.status(&second.to_hex(), "ci.toml#build"),
        Some(superseded_by(third))
    );
    let newest = world.check(&third.to_hex(), "build").id;
    assert_eq!(world.waiting_for_mac(), [newest]);

    world.mac(&passed(started)).unwrap();
    assert_eq!(world.check_by_id(started).state, State::Passed);
}

#[test]
fn a_started_run_gives_way_once_a_newer_one_passes_whole() {
    let mut world = World::new();
    let first = world.main_with(BUILD);
    let old = world.check(&first.to_hex(), "build").id;
    world.claim(old);
    let second = world.next_main(first, BUILD);

    world.pass(world.check(&second.to_hex(), "build").id);

    assert_eq!(world.check_by_id(old).state, State::Superseded);
    assert_eq!(
        world.status(&first.to_hex(), "ci.toml#build"),
        Some(superseded_by(second))
    );
    assert!(world.mac(&passed(old)).is_err());
}

#[test]
fn the_first_latest_run_replaces_only_its_own_file_on_a_shared_branch() {
    let mut world = World::new();
    let old = BUILD.replace("build", "release");
    let latest = old.replace("[on]", "[on]\nsupersede = 'latest'");
    let first = world.commit(&[], &[("release.toml", &old), ("tests.toml", BUILD)]);
    world.push(None, first, "main");
    let tests = world.check(&first.to_hex(), "build").id;
    let release = world.check(&first.to_hex(), "release").id;
    world.claim(release);
    world.claim(tests);

    let files = [("release.toml", latest.as_str()), ("tests.toml", BUILD)];
    let second = world.commit(&[first], &files);
    world.push(Some(first), second, "main");

    world.mac(&passed(tests)).unwrap();
    assert!(world.mac(&passed(release)).is_err());
    assert!(world.ci(&Op::Rerun { check: release }).is_err());
}

#[test]
fn latest_replaces_started_queued_and_waiting_jobs_but_not_a_dispatchs() {
    let mut world = World::new();
    let latest = "[on]\nsupersede = 'latest'\ndispatch = ['stable']";
    let workflow = BUILD_THEN_SIGN.replace("[on]", latest)
        + "\n[[jobs]]\nid = 'linux'\nruns-on = ['linux']\nrunners = [4]\nsteps = ['make']";
    let first = world.main_with(&workflow);
    let linux = world.check(&first.to_hex(), "linux");
    world.claim(linux.id);
    world.forge(&world.dispatch("stable", b"")).unwrap();

    let second = world.next_main(first, &workflow);

    let (replaced, kept): (Vec<Check>, Vec<Check>) = world
        .checks(&first.to_hex())
        .into_iter()
        .partition(|check| check.run == linux.run);
    assert_eq!(replaced.len(), 3);
    assert!(
        replaced
            .iter()
            .all(|check| check.state == State::Superseded)
    );
    assert_eq!(kept.len(), 3);
    assert!(kept.iter().all(|check| check.state.going()));
    assert!(world.mac(&passed(linux.id)).is_err());
    assert!(world.ci(&Op::Rerun { check: linux.id }).is_err());
    assert_eq!(world.checks(&second.to_hex()).len(), 3);
}

#[test]
fn a_pushs_check_goes_ahead_only_where_its_file_says_someone_waits_on_it() {
    let awaited = BUILD.replace("[on]", "[on]\nawaited = true");
    for (file, ahead) in [(BUILD, false), (awaited.as_str(), true)] {
        let mut world = World::new();
        world.main_with(file);
        let offers = world.offered(MAC.1);
        let turns: Vec<(bool, bool)> = (offers.iter())
            .map(|offer| (offer.ahead, offer.first.0))
            .collect();
        assert_eq!(turns, [(ahead, false)]);
    }
}

#[test]
fn a_supersede_no_rule_names_is_read_as_none() {
    let mut world = World::new();
    let never = BUILD.replace("[on]", "[on]\nsupersede = 'never'");
    let first = world.main_with(&never);
    let second = world.next_main(first, &never);

    assert_eq!(
        world.check(&first.to_hex(), "build").state,
        State::Superseded
    );
    assert_eq!(world.check(&second.to_hex(), "build").state, State::Queued);
}

#[test]
fn only_forge_tells_ci_what_happened_and_only_ci_takes_its_own_steps() {
    let mut world = World::new();
    let tip = world.main_with(BUILD);
    let moved = forge::Watched::Moved {
        repo: REPO.into(),
        reference: MAIN.to_vec(),
        old: None,
        new: Some(tip.to_hex()),
        by: Some(Principal::Account(OWNER.1)),
    };
    let check = world.check(&tip.to_hex(), "build").id;
    let steps = [
        Op::Heard(moved.clone()),
        Op::Act {
            event: moved.clone(),
        },
        Op::Make { event: moved },
        Op::Hand { check },
    ];
    for step in steps {
        let refused = world.ci(&step).unwrap_err();
        assert_eq!(refused.code, code::UNAUTHORIZED, "{step:?}");
    }
    assert_eq!(world.checks(&tip.to_hex()).len(), 1);
}

#[test]
fn ci_is_not_turned_on_over_a_workflow_file_that_does_not_read() {
    let mut world = World::off();
    let broken = world.main_with("[test]\njobs = 1\n");

    let refused = world.enroll().unwrap_err();

    let names_the_file = ".forge/workflows/ci.toml at project's newest commit does not read";
    assert!(refused.message.contains(names_the_file), "{refused}");
    let asked = Query::Enrolled { repo: REPO.into() };
    assert_eq!(world.ask(&asked), Reply::Enrolled(None));

    world.next_main(broken, BUILD);
    world.enroll().unwrap();
}
