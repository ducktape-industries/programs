//! What two computers tell of the same programs.
use super::*;

const PLACE: Option<&str> = Some("place_order");
const OF: Option<&str> = Some(SHOP);

fn told(placed: u64, queries: u64, free: u64) -> Op {
    tells(&[
        (None, None, Counted::DiskFree, free),
        (OF, PLACE, Counted::Ops, placed),
        (OF, None, Counted::Queries, queries),
    ])
}

fn placing() -> String {
    part_of(SHOP, "place_order")
}

#[test]
fn what_every_node_counts_alike_is_counted_once_and_the_rest_together() {
    let world = network();
    let tells = |key: &[u8], placed, queries, free| {
        world.submit(key, &told(placed, queries, free)).unwrap();
    };
    tells(HERE, 1_000, 50, 70);
    tells(THERE, 400, 9, 30);
    world.rounds(1);
    tells(HERE, 1_010, 53, 60);
    tells(THERE, 410, 11, 40);
    let ops = Counted::Ops.name();
    assert_eq!(world.newest(ops), [(placing(), Some(10))]);
    let queries = Counted::Queries.name();
    assert_eq!(world.newest(queries), all(&[(SHOP, Some(5))]));
    let free = Counted::DiskFree.name();
    let (here, there) = (abi::hex(NODE_HERE), abi::hex(NODE_THERE));
    assert_eq!(world.newest(free), [(here, Some(60)), (there, Some(40))]);
}

#[test]
fn another_computer_goes_on_where_the_one_that_told_went_silent() {
    let world = network();
    let tells = |key: &[u8], placed| {
        world.submit(key, &told(placed, 0, 1)).unwrap();
    };
    let ops = Counted::Ops.name();
    tells(HERE, 1_000);
    world.rounds(1);
    tells(THERE, 400);
    assert_eq!(world.newest(ops), Vec::new(), "nothing came of it yet");
    world.rounds(1);
    tells(THERE, 430);
    world.rounds(1);
    tells(THERE, 450);
    assert_eq!(world.newest(ops), [(placing(), Some(20))]);
    tells(HERE, 9_000);
    assert_eq!(world.newest(ops), [(placing(), Some(20))]);
    let now = world.now();
    let line = world.line(ops, &placing(), now - 2 * EVERY, now, EVERY);
    assert_eq!(line, [None, Some(20)], "another's first total is no count");
}

#[test]
fn a_computer_that_held_back_what_all_count_does_not_take_over() {
    let world = network();
    let ops = Counted::Ops.name();
    world.submit(HERE, &told(1_000, 0, 1)).unwrap();
    world.rounds(2);
    let its_part = tells(&[(OF, None, Counted::Queries, 9)]);
    world.submit(THERE, &its_part).unwrap();
    world.submit(HERE, &told(1_030, 0, 1)).unwrap();
    assert_eq!(
        world.newest(ops),
        [(placing(), Some(15))],
        "30 over two rounds, and nothing began anew"
    );
}

#[test]
fn all_there_is_of_a_program_comes_with_what_was_most_first() {
    let world = network();
    let greeting = Some("greet");
    let counts = |greeted, placed, refused, took| {
        let tell = tells(&[
            (OF, None, Counted::BlockTime, took),
            (OF, greeting, Counted::Ops, greeted),
            (OF, greeting, Counted::OpsRefused, 0),
            (OF, PLACE, Counted::Ops, placed),
            (OF, PLACE, Counted::OpsRefused, refused),
            (OF, Some("shop"), Counted::RowsWritten, placed),
        ]);
        world.submit(HERE, &tell).unwrap();
    };
    counts(1, 5, 1, 70);
    world.rounds(1);
    counts(3, 50, 2, 90);
    let program = SHOP.to_owned();
    let page = PageRequest::first(10);
    let Reply::Standings(page) = world.ask(&Query::Program { program, page }).unwrap() else {
        panic!("Program answers standings");
    };
    let standings = page.items.into_iter().map(|one| one.read().unwrap());
    let first: Vec<_> = standings
        .map(|one: Standing| (one.series.figure, one.series.thing))
        .collect();
    let of = |of: Counted, part: &str| (of.name().to_owned(), part_of(SHOP, part));
    let expected = [
        (Counted::BlockTime.name().to_owned(), SHOP.to_owned()),
        of(Counted::Ops, "place_order"),
        of(Counted::OpsRefused, "place_order"),
        of(Counted::Ops, "greet"),
        of(Counted::RowsWritten, "shop"),
    ];
    assert_eq!(first, expected);
}

#[test]
fn what_was_not_read_a_whole_day_yet_stands_in_the_order_of_its_last_hour() {
    let world = network();
    let mut told = (0, 0);
    let mut counts = |greeted, placed| {
        told = (told.0 + greeted, told.1 + placed);
        let tell = tells(&[
            (OF, Some("greet"), Counted::Ops, told.0),
            (OF, PLACE, Counted::Ops, told.1),
        ]);
        world.submit(HERE, &tell).unwrap();
        world.rounds(1);
    };
    counts(1, 1);
    counts(1, 900);
    for _ in 0..HOUR / EVERY {
        counts(10, 1);
    }
    let asked = Query::Standings {
        figure: Counted::Ops.name().into(),
        things: Vec::new(),
        page: PageRequest::first(10),
    };
    let Reply::Standings(page) = world.ask(&asked).unwrap() else {
        panic!("Standings answers standings");
    };
    let standings = page.items.into_iter().map(|one| one.read().unwrap());
    let said: Vec<_> = standings
        .map(|one: Standing| (one.series.thing, one.hour, one.day))
        .collect();
    let greeting = (part_of(SHOP, "greet"), Some(120), None);
    assert_eq!(said, [greeting, (placing(), Some(12), None)]);
}

#[test]
fn a_round_in_which_a_node_began_to_count_anew_is_a_gap_of_what_grows_and_no_dip() {
    let world = network();
    let since = |began, ran, took| {
        let count = |of, total, per| Count { of, total, per };
        let told = vec![Told {
            program: OF.map(str::to_owned),
            part: PLACE.map(str::to_owned),
            counts: vec![
                count(Counted::Ops, ran, None),
                count(Counted::OpTime, took, Some(ran)),
            ],
        }];
        let node = Some(Counts { began, told });
        world.submit(HERE, &Op::Tell { node, halo: None }).unwrap();
    };
    let from = world.now();
    since(START - DAY, 1_000, 50_000);
    world.rounds(1);
    since(START - DAY, 1_010, 50_500);
    world.rounds(1);
    since(world.now() - MINUTE, 2, 160);
    let newest = |figure: Counted| world.newest(figure.name());
    assert_eq!(newest(Counted::Ops), [(placing(), None)]);
    assert_eq!(newest(Counted::OpTime), [(placing(), Some(80))]);
    world.rounds(1);
    since(world.now() - MINUTE - EVERY, 12, 660);
    let line = |step| world.line(Counted::Ops.name(), &placing(), from, world.now(), step);
    assert_eq!(line(EVERY), [Some(10), None, Some(10)]);
    assert_eq!(line(3 * EVERY), [Some(30)], "at the pace of what was read");
}

#[test]
fn a_computer_that_starts_again_in_each_round_shows_it_in_what_it_counts_of_itself() {
    let world = network();
    let starts = |began| {
        let once = tells_since(began, &[(None, None, Counted::HeadsBegun, 1)]);
        world.submit(HERE, &once).unwrap();
        let newest = world.newest(Counted::HeadsBegun.name()).into_iter();
        newest.map(|(_, starts)| starts).collect::<Vec<_>>()
    };
    starts(START - DAY);
    for _ in 0..3 {
        world.rounds(1);
        assert_eq!(starts(world.now() - MINUTE), [Some(1)]);
    }
}

#[test]
fn one_that_tells_nothing_of_what_all_count_does_not_lead() {
    let world = network();
    let runs = |total| tells(&[(OF, None, Counted::PlacedRuns, total)]);
    let tells = |key: &[u8], op: &Op| world.submit(key, op).unwrap();
    tells(ALONE, &runs(5));
    tells(THERE, &told(400, 0, 1));
    world.rounds(1);
    tells(ALONE, &runs(8));
    tells(THERE, &told(410, 0, 1));
    assert_eq!(world.newest(Counted::Ops.name()), [(placing(), Some(10))]);
    let placed = Counted::PlacedRuns.name();
    assert_eq!(world.newest(placed), all(&[(SHOP, Some(3))]));
}

#[test]
fn a_total_that_began_before_the_last_one_told_is_another_nodes_and_counts_from_there() {
    let world = network();
    let ops = Counted::Ops.name();
    let since = |began, placed| {
        let tell = tells_since(began, &[(OF, PLACE, Counted::Ops, placed)]);
        world.submit(HERE, &tell).unwrap();
    };
    for (began, placed) in [(DAY, 1_000), (DAY, 1_010), (HOUR, 500), (HOUR, 507)] {
        since(START - began, placed);
        world.rounds(1);
    }
    let last = world.now() - EVERY;
    let line = world.line(ops, &placing(), last - 3 * EVERY, last, EVERY);
    assert_eq!(line, [Some(10), None, Some(7)]);
}

#[test]
fn what_stands_still_is_none_came_and_what_was_not_told_is_no_value() {
    let world = network();
    let tells_of = |op: &Op| world.submit(HERE, op).unwrap();
    tells_of(&told(5, 3, 1));
    world.rounds(1);
    tells_of(&told(8, 4, 1));
    world.rounds(1);
    let still = Told {
        program: Some(SHOP.into()),
        part: None,
        counts: Vec::new(),
    };
    let signed = Told {
        program: None,
        part: Some(abi::hex(HERE)),
        counts: vec![Count {
            of: Counted::SignedBehind,
            total: 0,
            per: None,
        }],
    };
    let itself = Told::itself(vec![Count {
        of: Counted::OpenAsks,
        total: 1,
        per: None,
    }]);
    let node = Some(Counts {
        began: START,
        told: vec![itself, signed, still],
    });
    tells_of(&Op::Tell { node, halo: None });
    let ops = Counted::Ops.name();
    assert_eq!(world.newest(ops), [(placing(), Some(0))]);
    let queries = Counted::Queries.name();
    assert_eq!(world.newest(queries), all(&[(SHOP, Some(0))]));
    assert_eq!(world.each(ops, |one| one.hour), [(placing(), None)]);
    let now = world.now();
    let line = world.line(ops, &placing(), now - 2 * EVERY, now + EVERY, EVERY);
    assert_eq!(line, [Some(3), Some(0), None]);
    world.at_the_time(now + GONE_AFTER + EVERY);
    assert_eq!(
        world.newest(ops),
        Vec::new(),
        "an op nobody sends any more is gone"
    );
}

#[test]
fn only_the_networks_own_computers_that_metrics_is_placed_on_tell() {
    let world = network();
    for stranger in [MAKER, LAPTOP] {
        let refused = world.submit(stranger, &told(1, 1, 1)).unwrap_err();
        assert_eq!(refused.code, code::UNAUTHORIZED);
    }
}

#[test]
fn what_a_computer_counts_of_itself_is_told_of_no_other() {
    let world = network();
    let there = abi::hex(THERE);
    for (program, part) in [(None, Some(there.as_str())), (OF, None)] {
        let free = tells(&[(program, part, Counted::DiskFree, 1)]);
        let refused = world.submit(HERE, &free).unwrap_err();
        assert_eq!(refused.code, code::INVALID_INPUT);
    }
    assert_eq!(world.newest(Counted::DiskFree.name()), Vec::new());
}

#[test]
fn what_a_program_asks_is_kept_by_computer_and_what_waits_on_one_is_not_halved_by_another() {
    let world = network();
    let next = Some("http.next");
    let tells = |key: &[u8], answered, took, longest| {
        let asks = Told {
            program: Some(SHOP.to_owned()),
            part: next.map(str::to_owned),
            counts: vec![
                Count {
                    of: Counted::PlacedAskTime,
                    total: took,
                    per: Some(answered),
                },
                Count {
                    of: Counted::PlacedAskLongest,
                    total: longest,
                    per: None,
                },
            ],
        };
        let halo = Counts {
            began: START,
            told: vec![asks],
        };
        let tell = Op::Tell {
            node: None,
            halo: Some(halo),
        };
        world.submit(key, &tell).unwrap();
    };
    let on = |node: &[u8]| part_of(&part_of(SHOP, "http.next"), &abi::hex(node));
    let (here, there) = (on(NODE_HERE), on(NODE_THERE));
    tells(HERE, 10, 100, 0);
    tells(THERE, 10, 100, 0);
    world.rounds(1);
    tells(HERE, 20, 300, 600);
    tells(THERE, 20, 200, 0);
    let longest = Counted::PlacedAskLongest.name();
    let stands = [(here.clone(), Some(600)), (there.clone(), Some(0))];
    assert_eq!(world.newest(longest), stands);
    let time = Counted::PlacedAskTime.name();
    let took = [(here.clone(), Some(20)), (there.clone(), Some(10))];
    assert_eq!(world.newest(time), took);
    world.rounds(1);
    tells(THERE, 21, 210, 0);
    let as_it_was = [(here.clone(), Some(600)), (there.clone(), Some(0))];
    assert_eq!(
        world.newest(longest),
        as_it_was,
        "what one tells first takes nothing from another that tells later"
    );
    let all_of_it = Query::Program {
        program: SHOP.to_owned(),
        page: PageRequest::first(50),
    };
    let Reply::Standings(all_of_it) = world.ask(&all_of_it).unwrap() else {
        panic!("Program answers standings");
    };
    let standings = all_of_it.items.iter().map(|one| one.read().unwrap());
    let things: Vec<String> = standings
        .filter(|one: &Standing| one.series.figure == longest)
        .map(|one| one.series.thing)
        .collect();
    assert_eq!(things, [here.clone(), there]);
    let runs = Told {
        program: Some(SHOP.to_owned()),
        part: None,
        counts: vec![Count {
            of: Counted::PlacedRuns,
            total: 5,
            per: None,
        }],
    };
    world.rounds(1);
    let of_an_older_halo = Some(Counts {
        began: world.now(),
        told: vec![runs],
    });
    let tell = Op::Tell {
        node: None,
        halo: of_an_older_halo,
    };
    world.submit(HERE, &tell).unwrap();
    let now = world.now();
    let line = world.line(time, &here, now - 3 * EVERY, now + EVERY, EVERY);
    assert_eq!(
        line,
        [Some(20), None, None, None],
        "a halo that doesn't count it is no halo on which nothing is asked"
    );
}

#[test]
fn a_program_that_runs_under_another_name_keeps_its_figures() {
    let world = network();
    let ops = Counted::Ops.name();
    let of = |program: &str, placed| {
        let tell = tells(&[(Some(program), PLACE, Counted::Ops, placed)]);
        world.submit(HERE, &tell).unwrap();
    };
    of(SHOP, 10);
    world.rounds(1);
    of(SHOP, 17);
    let shops = "acme/shops";
    world.chain.borrow().rename(SHOP, shops).unwrap();
    let under_the_new = part_of(shops, "place_order");
    assert_eq!(world.newest(ops), [(under_the_new.clone(), Some(7))]);
    world.rounds(1);
    of(shops, 2);
    world.rounds(1);
    of(shops, 6);
    assert_eq!(world.newest(ops), [(under_the_new, Some(4))]);
}

#[test]
fn a_day_says_whether_it_had_another_to_be_laid_beside() {
    let world = network();
    let round = Op::Work { work: Work::Round };
    world.submit(OTHER, &round).unwrap();
    let compared = || match world.ask(&Query::Compared).unwrap() {
        Reply::Compared(compared) => compared.map(|one| one.read().unwrap()),
        other => panic!("Compared answers the last day laid beside others: {other:?}"),
    };
    assert_eq!(compared(), None);
    world.rounds(3);
    let first = START / DAY * DAY;
    let the_last = |day: u64, had_others: bool| Some(Compared { day, had_others });
    let unread = first - DAY;
    assert_eq!(compared(), the_last(unread, false));
    for (day, had_others) in [(first, false), (first + DAY, true)] {
        let before = compared();
        world.at_the_time(day + DAY);
        assert_eq!(compared(), before, "the day is only over");
        world.rounds(3);
        assert_eq!(compared(), the_last(day, had_others));
    }
}

#[test]
fn what_moved_a_figure_most_in_a_day_stands_first() {
    let world = network();
    let round = Op::Work { work: Work::Round };
    world.submit(OTHER, &round).unwrap();
    let midnight = START / DAY * DAY + DAY;
    let day = |at: u64, shop: u64, mail: u64, greet: u64| {
        world.at_the_time(midnight + at * DAY);
        let of = |program, total| (Some(program), None, Counted::BlockTime, total);
        let tell = tells(&[
            of("acme/orders", shop),
            of("acme/mail", mail),
            of("acme/greet", greet),
        ]);
        world.submit(HERE, &tell).unwrap();
    };
    day(0, 0, 0, 0);
    day(1, 1_000, 5_000, 1);
    day(2, 9_000, 11_000, 4);
    let moved = |day: Option<u64>| {
        let page = PageRequest::first(10);
        world.ask(&Query::Moved { day, page })
    };
    let Reply::Moved(before) = moved(None).unwrap() else {
        panic!("Moved answers what moved");
    };
    assert_eq!(before.items.len(), 0, "the day is only over");
    world.rounds(3);
    let Reply::Moved(page) = moved(None).unwrap() else {
        panic!("Moved answers what moved");
    };
    let moved_most = page.items.into_iter().map(|one| one.read().unwrap());
    let moved_most: Vec<_> = moved_most
        .map(|one| (one.series.thing, one.day_before, one.value, one.week_before))
        .collect();
    let first = [
        ("acme/orders".to_owned(), Some(1_000), 8_000, None),
        ("acme/mail".to_owned(), Some(5_000), 6_000, None),
    ];
    assert_eq!(moved_most, first, "3 of 14003 is no more than nothing");
    assert!(moved(Some(midnight + 9 * DAY)).is_err());
}
