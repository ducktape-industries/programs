//! A workflow file that names an address under `announced`: what is announced there starts it at the
//! default branch's newest commit, and `Listeners` says what it came to and what still waits.
use crate::common;
use common::*;
use messaging_trait::Resource;

const HEARS_NEWS: &str = r#"
name = "known holes"

[on]
push = ["main"]
announced = ["@acme/bakery/news"]

[[jobs]]
id = "build"
runs-on = ["mac"]
runners = [4]
steps = ["make"]
"#;

fn hearing(addresses: &str) -> String {
    HEARS_NEWS.replace("\"@acme/bakery/news\"", addresses)
}

fn build_of(world: &World, run: &Run) -> u64 {
    let checks = world.checks(&run.commit).into_iter();
    let of_run = checks.filter(|check| check.run == run.id);
    of_run.map(|check| check.id).max().expect("its check")
}

fn newest(runs: Vec<Run>) -> Run {
    let newest = runs.into_iter().max_by_key(|run| run.id);
    newest.expect("a run")
}

/// A repository whose file listens, with its first push over.
fn listens(world: &mut World) -> Oid {
    let tip = world.main_with(HEARS_NEWS);
    world.pass(world.check(&tip.to_hex(), "build").id);
    assert!(world.listeners(true).is_empty(), "nothing is amiss");
    tip
}

#[test]
fn what_is_announced_at_an_address_or_below_it_starts_the_file_at_mains_newest_commit() {
    let mut world = World::new();
    let first = listens(&mut world);
    let tip = world.next_main(first, HEARS_NEWS);
    world.pass(world.check(&tip.to_hex(), "build").id);
    assert_eq!(Vec::from_iter(world.subscribed()), [NEWS]);

    world.came(CELLAR);
    assert!(world.for_the_news().is_empty(), "nobody listens there");
    world.came(&format!("{NEWS}/sourdough/7"));

    let runs = world.for_the_news();
    let [run] = &runs[..] else {
        panic!("one run, not {}", runs.len());
    };
    assert_eq!((&run.commit, &run.by), (&tip.to_hex(), &None));
    let waits = world.listening();
    assert!(waits.unanswered.is_some() && !waits.red);
    assert_eq!(world.listeners(true), [waits]);

    world.pass(build_of(&world, run));
    let file = world.listening();
    assert_eq!(file.file, format!("{REPO} ci.toml"));
    assert_eq!(
        (file.run, file.red, file.unanswered),
        (Some(run.id), false, None)
    );
    assert!(world.listeners(true).is_empty());

    world.came(NEWS);
    assert_eq!(world.for_the_news().len(), 2);
}

#[test]
fn what_comes_at_once_starts_one_run_and_what_comes_after_it_began_another() {
    let mut world = World::new();
    listens(&mut world);
    for _ in 0..3 {
        world.came_unsettled(NEWS, None);
    }
    world.settle();
    let first = newest(world.for_the_news());
    assert_eq!(world.for_the_news().len(), 1);
    let since = world.listening().unanswered.expect("it waits");

    world.claim(build_of(&world, &first));
    world.came(NEWS);
    let second = newest(world.for_the_news());
    assert_ne!(second.id, first.id, "the first may have looked before");
    world.came(NEWS);
    assert_eq!(
        world.for_the_news().len(),
        2,
        "the second has not looked yet"
    );
    assert_eq!(world.listening().unanswered, Some(since));

    world.mac(&passed(build_of(&world, &first))).unwrap();
    assert!(
        world.listening().unanswered > Some(since),
        "the second waits"
    );
    world.pass(build_of(&world, &second));
    assert_eq!(world.listening().unanswered, None);
}

#[test]
fn a_file_is_red_from_a_failure_until_its_next_verdict_whatever_gives_way_between() {
    let mut world = World::new();
    let tip = listens(&mut world);
    world.came(NEWS);
    let failed = newest(world.for_the_news());
    world.fail(build_of(&world, &failed));
    let red = |world: &World| {
        let file = world.listening();
        (file.red, file.run)
    };
    assert_eq!(red(&world), (true, Some(failed.id)));
    assert_eq!(world.listeners(true).len(), 1);

    world.came(NEWS);
    let gives_way = newest(world.for_the_news());
    let next = world.next_main(tip, HEARS_NEWS);
    world.came(NEWS);
    let check = world.check_by_id(build_of(&world, &gives_way));
    assert_eq!(check.state, State::Superseded);
    assert_eq!(red(&world), (true, Some(failed.id)), "it said nothing");

    let pushed = newest(world.pushes());
    world.pass(build_of(&world, &pushed));
    assert_eq!(red(&world), (false, Some(pushed.id)));
    let latest = newest(world.for_the_news());
    assert_eq!(latest.commit, next.to_hex());
    world.fail(build_of(&world, &latest));
    assert_eq!(red(&world), (true, Some(latest.id)));

    let check = build_of(&world, &latest);
    world.ci(&Op::Rerun { check }).unwrap();
    world.pass(build_of(&world, &latest));
    assert_eq!(red(&world), (false, Some(latest.id)));
    assert!(world.listeners(true).is_empty());
}

#[test]
fn a_file_whose_runs_would_start_it_again_is_refused() {
    const FILES: &str = "ducktape-industries/files";
    let its_logs = format!("@{FILES}/home/{}/checks/12", forge_ci::PROGRAM);
    let addresses = [
        format!("@{}", forge_ci::PROGRAM),
        format!("@{}/check/12", forge_ci::PROGRAM),
        format!("@{}/{REPO}", forge::PROGRAM),
        MACHINE.to_owned(),
        format!("{MACHINE}/run/7"),
        format!("@{FILES}"),
        format!("@{FILES}/home"),
        its_logs,
    ];
    for address in addresses {
        let mut world = World::new();
        world.chain.give_role(files_trait::NAME, FILES);
        world.main_with(&hearing(&format!("{address:?}")));

        let why = newest(world.pushes()).error.expect("the run says why");
        assert!(why.contains("would start the next"), "{address}: {why}");
        assert!(world.subscribed().is_empty(), "{address}");
    }

    let mut world = World::new();
    world.chain.give_role(files_trait::NAME, FILES);
    world.main_with(&hearing(&format!("\"@{FILES}/shared/prices\"")));
    assert_eq!(newest(world.pushes()).error, None);
}

#[test]
fn two_addresses_that_hear_the_same_are_refused() {
    let mut world = World::new();
    world.main_with(&hearing("\"@acme/bakery/news/rye\", \"@acme/bakery/news\""));
    let why = newest(world.pushes()).error.expect("the run says why");
    assert!(why.contains("keep the shorter"), "{why}");
}

#[test]
fn a_file_is_red_while_nothing_can_come_at_one_of_its_addresses() {
    let silent = [
        (OVEN, "the oven was sold"),
        (CELLAR, "nothing comes there"),
        ("@acme/butcher/news", "no program runs here as acme/butcher"),
    ];
    for (address, why) in silent {
        let mut world = World::new();
        let tip = world.main_with(&hearing(&format!("{NEWS:?}, {address:?}")));
        world.pass(world.check(&tip.to_hex(), "build").id);

        let file = world.listening();
        let said: Vec<Option<String>> = (file.addresses.into_iter()).map(|at| at.silent).collect();
        assert!(file.red, "{address}");
        assert_eq!(said[0], None);
        assert!(
            said[1].as_ref().is_some_and(|said| said.contains(why)),
            "{said:?}"
        );

        world.came(address);
        let its_own = Event::Announced {
            address: address.into(),
        };
        world.pass(build_of(&world, &newest(world.runs(its_own))));
        assert!(!world.listening().red, "something came there after all");
    }
}

#[test]
fn a_file_is_red_once_what_it_hears_was_closed_and_nothing_comes_after() {
    let mut world = World::new();
    let tip = world.main_with(&hearing(&format!("{NEWS:?}, {OVEN:?}")));
    world.pass(world.check(&tip.to_hex(), "build").id);
    world.came(OVEN);
    let its_own = Event::Announced {
        address: OVEN.into(),
    };
    world.pass(build_of(&world, &newest(world.runs(its_own))));
    world.closed(&format!("{NEWS}/sourdough"));
    world.pass(build_of(&world, &newest(world.for_the_news())));
    assert!(!world.listening().red, "other news still come");

    world.closed(OVEN);
    let its_own = Event::Announced {
        address: OVEN.into(),
    };
    world.pass(build_of(&world, &newest(world.runs(its_own))));
    let file = world.listening();
    let said = file.addresses[1].silent.as_deref();
    assert!(said.is_some_and(|said| said.contains("the oven was sold")));
    assert!(file.red, "its run passed, and nothing starts another");
}

#[test]
fn forge_ci_listens_from_when_it_is_turned_on_until_it_is_turned_off() {
    let mut world = World::off();
    world.main_with(HEARS_NEWS);
    assert!(world.subscribed().is_empty());

    world.enroll().unwrap();
    assert_eq!(Vec::from_iter(world.subscribed()), [NEWS]);
    world.came_unsettled(NEWS, None);
    world.withdraw().unwrap();

    assert!(world.subscribed().is_empty());
    assert!(world.listeners(false).is_empty());
    assert!(
        world.for_the_news().is_empty(),
        "what was booked starts nothing"
    );
}

#[test]
fn a_file_listens_as_main_has_it_and_goes_on_while_it_does_not_read() {
    let mut world = World::new();
    let tip = listens(&mut world);
    let topic = world.commit(&[tip], &[("ci.toml", &hearing("\"@acme/bakery/oven\""))]);
    world.push(None, topic, "topic");
    assert_eq!(Vec::from_iter(world.subscribed()), [NEWS]);

    let tip = world.next_main(tip, &HEARS_NEWS.replace("[on]", "[on"));
    world.came(NEWS);
    assert!(world.for_the_news().is_empty());
    let file = world.listening();
    assert!(file.red && file.unanswered.is_some());

    let tip = world.next_main(tip, HEARS_NEWS);
    let mended = newest(world.pushes());
    world.pass(build_of(&world, &mended));
    assert!(
        world.listeners(true).is_empty(),
        "the push looked after it came"
    );

    world.next_main(tip, BUILD);
    assert!(world.subscribed().is_empty());
    assert!(world.listeners(false).is_empty());
}

#[test]
fn what_forge_ci_did_itself_starts_nothing() {
    let mut world = World::new();
    listens(&mut world);
    world.came_unsettled(NEWS, Some(CI_ACCOUNT));
    world.settle();
    assert!(world.for_the_news().is_empty());
    assert!(world.listeners(true).is_empty());

    world.came_unsettled(NEWS, Some(OWNER.1));
    world.settle();
    assert_eq!(world.for_the_news().len(), 1);
}

#[test]
fn a_start_that_is_refused_leaves_a_run_that_says_why() {
    let mut world = World::new();
    let tip = listens(&mut world);
    let ci = world.chain.host(forge_ci::PROGRAM).clone();
    let last_check = b"last-check".to_vec();
    ci.borrow_mut().state.insert(last_check, vec![0xff]);

    world.came(NEWS);

    let run = newest(world.for_the_news());
    let why = run.error.expect("the run says why");
    assert!(why.contains("last-check"), "{why}");
    assert_eq!(run.commit, tip.to_hex());
    let file = world.listening();
    assert_eq!(
        (file.red, file.run, file.unanswered),
        (true, Some(run.id), None)
    );
}

#[test]
fn a_red_file_that_listens_is_told_where_it_says_and_to_no_author() {
    let room =
        "[notify]\nprogram = \"ducktape-industries/chat\"\nkind = \"room\"\nid = \"bakers\"\n";
    let mut world = World::new();
    let base = listens(&mut world);
    let topic = world.commit(&[base], &[("ci.toml", &format!("{HEARS_NEWS}{room}"))]);
    world.push(None, topic, "topic");
    world.open("topic");
    world.ask_merge(topic);
    let landed = world.head("main").expect("main stands");
    world.fail(world.check(&landed, "build").id);

    let red = world.told_once();
    let bakers = Resource::new("ducktape-industries/chat", "room", "bakers");
    assert_eq!((red.at, red.text), (bakers, None));

    world.came(NEWS);
    let run = newest(world.for_the_news());
    world.fail(build_of(&world, &run));
    assert_eq!(world.told().len(), 2);
    assert_eq!(world.told()[1].notice.concerns, Vec::<u64>::new());
}
