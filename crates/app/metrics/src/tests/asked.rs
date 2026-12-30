//! Figures of a program that prepared nothing for them.
use super::*;

fn mend(figure: &str, at: &str) -> Op {
    let mut source = waiting(true).source;
    source.at = at.into();
    Op::Mend {
        figure: figure.into(),
        source,
    }
}

fn end(figure: &str) -> Op {
    Op::End {
        figure: figure.into(),
    }
}

#[test]
fn one_op_makes_a_figure_of_a_program_that_never_heard_of_any() {
    let world = world();
    let figure = &world.defines(waiting(true));
    let three = all(&[("Dock", Some(0)), ("Mill", Some(4)), ("Quay", Some(2))]);
    assert_eq!(world.newest(figure), three);
    world.rounds(6);
    world.shop("Mill", 16, 100);
    world.rounds(6);
    let hour = world.each(figure, |one| one.hour);
    assert_eq!(hour[1], ("Mill".into(), Some(10)));
    world.rounds(DAY / EVERY);
    let day_later = world.line(figure, "Mill", START, START + 2 * HOUR, HOUR);
    assert_eq!(day_later, [Some(10), Some(16)]);
    assert_eq!(world.standings(figure)[1].hour_a_week_before, None);
}

#[test]
fn what_was_most_over_the_last_day_stands_first() {
    let world = world();
    let figure = world.defines(waiting(true));
    let page = PageRequest::first(2);
    let things = Vec::new();
    let asked = Query::Standings {
        figure,
        things,
        page,
    };
    let Reply::Standings(page) = world.ask(&asked).unwrap() else {
        panic!("Standings answers standings");
    };
    let named = page
        .items
        .iter()
        .map(|one| one.read().unwrap().series.thing);
    assert_eq!(named.collect::<Vec<_>>(), ["Mill", "Quay"]);
    assert!(page.next.is_some());
}

#[test]
fn a_figure_of_the_whole_is_each_of_a_list_added_up() {
    let world = world();
    let figure = &world.defines(waiting(false));
    assert_eq!(world.newest(figure), all(&[("", Some(6))]));
}

#[test]
fn a_total_that_grows_is_told_as_what_came_and_has_a_gap_where_it_fell() {
    let world = world();
    let figure = &world.defines(sent());
    assert_eq!(
        world.newest(figure)[1],
        ("Mill".into(), None),
        "not all of it"
    );
    world.rounds(1);
    world.shop("Mill", 0, 112);
    world.rounds(1);
    let came = all(&[("Dock", Some(0)), ("Mill", Some(12)), ("Quay", Some(0))]);
    assert_eq!(world.newest(figure), came);
    world.puts("Dock", None);
    world.rounds(1);
    let left = all(&[("Mill", Some(0)), ("Quay", Some(0))]);
    assert_eq!(world.newest(figure), left, "what no answer names is gone");
    world.shop("Mill", 0, 5);
    world.rounds(1);
    let trouble = world.figure(figure).unwrap().trouble.unwrap();
    let why = trouble.why;
    assert!(why.contains("Mill fell from 112 to 5"), "{why}");
    assert!(!trouble.is_resting);
    assert_eq!(world.newest(figure)[0], ("Mill".into(), None));
    world.shop("Mill", 0, 9);
    world.rounds(1);
    assert_eq!(world.figure(figure).unwrap().trouble, None);
    let now = world.now();
    let line = world.line(figure, "Mill", now - 3 * EVERY, now, EVERY);
    assert_eq!(line, [Some(0), None, Some(4)]);
}

#[test]
fn a_time_is_told_as_how_long_ago_and_a_yes_as_one() {
    let world = world();
    let mut oldest = waiting(false);
    oldest.unit = Unit::Microseconds;
    oldest.takes = Takes::Since;
    oldest.source.at = "/shops/items/*/first_placed".into();
    let oldest = &world.defines(oldest);
    let an_hour = HOUR * 1_000;
    assert_eq!(world.newest(oldest), all(&[("", Some(an_hour))]));
    let mut open = waiting(false);
    open.source.at = "/shops/items/*/is_open".into();
    let open = &world.defines(open);
    assert_eq!(world.newest(open), all(&[("", Some(2))]));
}

#[test]
fn a_definition_that_reads_nothing_is_refused_saying_what_is_there() {
    let world = world();
    let refused = |program: &str, change: fn(&mut Definition)| {
        let program = program.to_owned();
        let mut figure = waiting(true);
        change(&mut figure);
        let tried = world.tries(&program, figure.clone());
        let define = Op::Define { program, figure };
        let refused = world.submit(MAKER, &define).unwrap_err();
        assert_eq!(tried.trouble, Some(refused.message.clone()));
        refused.message
    };
    let place = refused(SHOP, |figure| {
        figure.source.at = "/shops/items/*/wating".into()
    });
    assert!(place.contains("the fields are"), "{place}");
    assert!(place.contains("waiting"), "{place}");
    let query = refused(SHOP, |figure| {
        figure.source.query = r#"{"stalls":{}}"#.into()
    });
    assert!(query.contains("the variants are"), "{query}");
    let program = refused("acme/order", |_| ());
    assert!(
        program.contains("no program acme/order runs here"),
        "{program}"
    );
    let answer = refused(SHOP, |figure| figure.source.query = r#""greeting""#.into());
    assert!(answer.contains("answered with greeting"), "{answer}");
    assert_eq!(world.figure("1"), None);
}

#[test]
fn an_answer_that_goes_on_past_its_page_is_never_read_as_all_there_is() {
    let world = world();
    let mut in_two = waiting(true);
    in_two.source.query = r#"{"shops":{"page":{"limit":2}}}"#.into();
    let tried = world.tries(SHOP, in_two);
    assert!(tried.trouble.unwrap().contains("goes on past its page"));
    assert!(world.tries(SHOP, waiting(true)).is_whole);
    let mut names = waiting(false);
    names.source.query = r#""names""#.into();
    names.source.at = "/names".into();
    let tried = world.tries(SHOP, names.clone());
    assert_eq!(
        (tried.values, tried.trouble),
        (vec![(String::new(), 3, None)], None)
    );
    assert!(!tried.is_whole, "a list that is no page may be a part");
    let figure = &world.defines(names);
    let From::Asked { is_whole, .. } = world.figure(figure).unwrap().from else {
        panic!("it is read out of an answer");
    };
    assert!(!is_whole);
}

#[test]
fn a_program_that_changes_leaves_its_figure_saying_why_and_since_when() {
    let world = world();
    let figure = &world.defines(waiting(true));
    let not_sent = mend(figure, "/shops/items/*/not_sent");
    let refused = world.submit(MAKER, &mend(figure, "/shops/items/*/sent"));
    let refused = refused.unwrap_err();
    assert!(
        refused.message.contains("reads well"),
        "{}",
        refused.message
    );
    world.rounds(2);
    world.installs::<Renamed>();
    world.rounds(1);
    let since = world.now();
    world.rounds(3);
    let trouble = world.figure(figure).unwrap().trouble.unwrap();
    assert_eq!(trouble.since, since);
    assert!(trouble.why.contains("not_sent"), "{}", trouble.why);
    let stood = world.standings(figure);
    assert_eq!(stood.len(), 3, "what was only not read is there still");
    assert!(stood[0].read < since);
    world.submit(MAKER, &not_sent).unwrap();
    let changed = world.now();
    world.rounds(1);
    let mended = world.figure(figure).unwrap();
    assert_eq!(mended.trouble, None);
    assert_eq!(mended.changed.unwrap().at, changed);
    assert_eq!(world.newest(figure)[1], ("Mill".into(), Some(4)));
    let before = world.line(figure, "Mill", START - EVERY, START, EVERY);
    assert_eq!(before, [Some(4)], "what was kept of it stands");
}

#[test]
fn a_figure_is_settled_by_the_code_that_answers_it_once() {
    let world = world();
    let figure = &world.defines(waiting(true));
    let read_of_code = || {
        let chain = world.chain.borrow();
        let work = chain.host(PROGRAM).borrow().work;
        (work.blob_gets, work.blob_reads)
    };
    let goes_on_unread = |waiting: u64| {
        world.shop("Mill", waiting, 100);
        world.rounds(2);
        let settled = read_of_code();
        world.shop("Mill", waiting + 1, 100);
        world.rounds(3);
        assert_eq!(read_of_code(), settled, "the code is what it was");
        assert_eq!(world.figure(figure).unwrap().trouble, None);
        let now = ("Mill".to_owned(), Some(waiting + 1));
        assert_eq!(world.newest(figure)[1], now);
        settled
    };
    let first = goes_on_unread(7);
    world.installs::<Reordered>();
    let again = goes_on_unread(11);
    assert_ne!(again, first, "other code was read");
}

#[test]
fn a_reading_that_broke_off_rests_and_holds_up_no_other() {
    let world = world();
    let broke = &world.defines(waiting(true));
    let other = &world.defines(waiting(false));
    world.rounds(1);
    let work = Work::Read {
        round: crate::shelf::slot_at(world.now()),
        figure: "1".into(),
    };
    let refusal = abi::Refusal::new("out_of_fuel", "the run used all the fuel it had");
    let refused = scheduler_contract::RunRefused { entry: 1, refusal };
    let refused = Op::WorkRefused { work, refused };
    let by_anybody = world.submit(OTHER, &refused).unwrap_err();
    assert_eq!(by_anybody.code, code::UNAUTHORIZED);
    let scheduler = Origin::Program(scheduler::PROGRAM.into());
    let chain = world.chain.borrow();
    chain.submit(scheduler, PROGRAM, &refused).unwrap();
    drop(chain);
    let rested = world.now();
    world.rounds(2);
    let trouble = world.figure(broke).unwrap().trouble.unwrap();
    assert!(trouble.is_resting);
    assert!(trouble.why.contains("all the fuel"), "{}", trouble.why);
    assert!(world.standings(broke)[0].read <= rested);
    assert_eq!(world.standings(other)[0].read, world.now());
}

#[test]
fn a_source_that_went_silent_says_for_how_long() {
    let world = world();
    let figure = &world.defines(waiting(true));
    let tell = tells(&[(None, None, Counted::DiskFree, 70)]);
    world.submit(HERE, &tell).unwrap();
    let here = abi::hex(NODE_HERE);
    let missed = |rounds: u64| Some(rounds * EVERY * 1_000);
    let stand = |unread: u64, silent: u64| {
        let of_the_figure = [(figure.clone(), missed(unread))];
        assert_eq!(world.newest(UNREAD), of_the_figure);
        let of_the_computer = [(here.clone(), missed(silent))];
        assert_eq!(world.newest(SILENT), of_the_computer);
    };
    world.rounds(1);
    stand(1, 1);
    world.installs::<Renamed>();
    world.rounds(1);
    world.submit(HERE, &tell).unwrap();
    world.rounds(2);
    stand(3, 2);
    world.submit(MAKER, &end(figure)).unwrap();
    world.rounds(1);
    assert_eq!(
        world.newest(UNREAD),
        Vec::new(),
        "one that ended is no source"
    );
}

#[test]
fn a_network_that_slept_was_not_slow_and_missed_nothing() {
    let world = world();
    let figure = &world.defines(waiting(true));
    let began = START - DAY;
    let tells_of = |blocks: u64| {
        let pace = Count {
            of: Counted::BlockPace,
            total: blocks * MINUTE,
            per: Some(world.now() - began),
        };
        let told = vec![Told::itself(vec![pace])];
        let node = Some(Counts { began, told });
        world.submit(HERE, &Op::Tell { node, halo: None }).unwrap();
        world
            .submit(HERE, &tells(&[(None, None, Counted::DiskFree, 70)]))
            .unwrap();
    };
    let slept = 8 * HOUR;
    tells_of(9_000);
    world.rounds(1);
    tells_of(9_300);
    world.at_the_time(world.now() + slept);
    let woke = world.now();
    let missed = Some(EVERY * 1_000);
    assert_eq!(world.newest(UNREAD), [(figure.clone(), missed)]);
    assert_eq!(world.newest(SILENT), [(abi::hex(NODE_HERE), missed)]);
    let stood = Some((slept - EVERY) * 1_000);
    assert_eq!(world.newest(STOOD), all(&[("", stood)]));
    tells_of(9_310);
    world.rounds(1);
    tells_of(9_610);
    let pace = Counted::BlockPace.name();
    let line = |from, to| world.line(pace, "", from, to, EVERY);
    assert_eq!(line(START, START + EVERY), [Some(60)]);
    assert_eq!(line(woke - EVERY, woke + EVERY), [None, Some(60)]);
    assert_eq!(world.newest(STOOD), all(&[("", Some(0))]));
}

#[test]
fn whoever_made_a_figure_changes_it_and_so_do_the_networks_owners() {
    let world = world();
    let figure = &world.defines(waiting(true));
    let reword = Op::Reword {
        figure: figure.clone(),
        title: "Orders not sent".into(),
        meaning: String::new(),
        also: Vec::new(),
    };
    let refused = world.submit(OTHER, &reword).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    world.submit(OWNER, &reword).unwrap();
    assert_eq!(world.figure(figure).unwrap().title, "Orders not sent");
    world.submit(OTHER, &end(figure)).unwrap_err();
    world.submit(MAKER, &end(figure)).unwrap();
    world.settles();
    assert_eq!(world.figure(figure), None);
    let chain = world.chain.borrow();
    let kept = chain.host(PROGRAM).borrow();
    let of_shelves = |key: &[u8]| {
        let mut tables = [&b"places/"[..], b"on/1", b"shelf/figure", b"settled/"].into_iter();
        tables.any(|table| key.starts_with(table))
    };
    let left = kept.state.keys().filter(|key| of_shelves(key)).count();
    assert_eq!(left, 1, "nothing is left but how long ago each was read");
    drop(kept);
    drop(chain);
    let another = world.defines(waiting(true));
    assert_ne!(&another, figure, "a number is never another figure's");
}

#[test]
fn a_full_figure_gives_a_new_thing_the_place_of_the_one_gone_longest() {
    let world = world();
    let named = |at: u64| format!("Shop {at:03}");
    for name in ["Dock", "Mill", "Quay"] {
        world.puts(name, None);
    }
    for at in 0..THINGS as u64 {
        world.shop(&named(at), at + 1, 1_000);
    }
    let mut all_of_them = waiting(true);
    all_of_them.source.query = r#"{"shops":{"page":{"limit":500}}}"#.into();
    let mut came = all_of_them.clone();
    came.takes = Takes::Growing;
    came.source.at = "/shops/items/*/sent".into();
    let (stands, grows) = (&world.defines(all_of_them), &world.defines(came));
    world.rounds(1);
    world.puts(&named(7), None);
    world.rounds(1);
    world.shop("Zebra", 9, 400);
    world.rounds(1);
    let one = |figure: &str, thing: &str| {
        let each = world.newest(figure).into_iter();
        let mut one = each.filter(|(name, _)| name == thing);
        one.next().map(|(_, value)| value)
    };
    assert_eq!(world.newest(stands).len(), THINGS);
    assert_eq!(one(stands, &named(7)), None);
    assert_eq!(one(stands, "Zebra"), Some(Some(9)));
    assert_eq!(one(grows, "Zebra"), Some(None), "nobody knows what came");
    world.shop("Zebra", 9, 403);
    world.rounds(1);
    assert_eq!(one(grows, "Zebra"), Some(Some(3)));
    let now = world.now();
    let line = world.line(stands, "Zebra", now - 3 * EVERY, now, EVERY);
    assert_eq!(line, [None, Some(9), Some(9)]);
    world.shop("One too many", 1, 1);
    world.rounds(1);
    let trouble = world.figure(stands).unwrap().trouble.unwrap();
    assert!(
        trouble.why.contains("goes on past its page"),
        "{}",
        trouble.why
    );
}

#[test]
fn readings_thin_out_as_they_age() {
    let world = world();
    let figure = &world.defines(waiting(false));
    world.rounds(3 * DAY / EVERY);
    let now = START + 3 * DAY;
    let each = world.line(figure, "", now - DAY, now, EVERY);
    assert!(each.iter().all(|value| *value == Some(6)));
    let first_day = world.line(figure, "", START + HOUR, START + DAY, HOUR);
    assert!(first_day.iter().all(|value| *value == Some(6)));
    let finer = world.line(figure, "", START + HOUR, START + 2 * HOUR, EVERY);
    let read = finer.iter().flatten().count();
    assert!(read <= 1, "an hour is one reading by then: {finer:?}");
}
