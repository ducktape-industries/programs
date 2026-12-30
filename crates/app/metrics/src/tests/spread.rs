//! What so many of a hundred stayed under, beside the mean they make up.
use abi::spread::{Spread, most_in};

use super::*;

const PLACE: &str = "place_order";
const QUICK: u16 = 80;
const SLOW: u16 = 184;
const MEAN: &str = "op-time";
const SLOWEST_OF_IT: &str = "op-time@95";

fn placing() -> String {
    part_of(SHOP, PLACE)
}

fn took(orders: u64, took: u64) -> Told {
    Told {
        program: Some(SHOP.to_owned()),
        part: Some(PLACE.to_owned()),
        counts: vec![Count {
            of: Counted::OpTime,
            total: took,
            per: Some(orders),
        }],
    }
}

fn tally(began: u64, orders: u64, buckets: &[(u16, u64)]) -> Op {
    let node = Counts {
        began,
        told: vec![took(orders, orders * 1_000)],
    };
    let spread = Spreads {
        of: Counted::OpTime,
        program: Some(SHOP.to_owned()),
        part: Some(PLACE.to_owned()),
        buckets: buckets.to_vec(),
    };
    let tally = Tally {
        node: Some(node),
        halo: None,
        spreads: vec![spread],
    };
    Op::Tally {
        tally: tally.into(),
    }
}

impl World {
    fn tallies(&self, key: &[u8], began: u64, orders: u64, buckets: &[(u16, u64)]) {
        self.submit(key, &tally(began, orders, buckets)).unwrap();
    }

    fn newest_of(&self, figure: &str, thing: &str) -> Option<u64> {
        let mut newest = self.newest(figure).into_iter();
        newest.find(|(of, _)| of == thing)?.1
    }

    fn placing(&self, figure: &str) -> Option<u64> {
        self.newest_of(figure, &placing())
    }
}

#[test]
fn a_few_slow_ones_show_by_their_share_and_the_next_round_forgets_them() {
    let world = network();
    world.tallies(HERE, START, 1_000, &[(QUICK, 1_000)]);
    assert_eq!(world.placing(SLOWEST_OF_IT), None);
    world.rounds(1);
    world.tallies(HERE, START, 1_100, &[(QUICK, 1_094), (SLOW, 6)]);
    assert_eq!(world.placing(MEAN), Some(1_000));
    let of_both = ["op-time@94", SLOWEST_OF_IT].map(|figure| world.placing(figure));
    assert_eq!(of_both, [Some(most_in(QUICK)), Some(most_in(SLOW))]);
    world.rounds(1);
    world.tallies(HERE, START, 1_200, &[(QUICK, 1_194)]);
    assert_eq!(world.placing("op-time@99"), Some(most_in(QUICK)));
    let now = world.now();
    let line = |figure, step| world.line(figure, &placing(), now - 2 * EVERY, now, step);
    let each = [Some(most_in(SLOW)), Some(most_in(QUICK))];
    assert_eq!(line(SLOWEST_OF_IT, EVERY), each);
    assert_eq!(line(SLOWEST_OF_IT, 2 * EVERY), [Some(most_in(QUICK))]);
    assert_eq!(line("op-time@98", 2 * EVERY), [Some(most_in(SLOW))]);
}

#[test]
fn what_nobody_knows_the_spread_of_is_no_value() {
    let world = network();
    let older = |orders| Op::Tell {
        node: Some(Counts {
            began: START,
            told: vec![took(orders, orders * 1_000)],
        }),
        halo: None,
    };
    for orders in [1_000, 1_010] {
        world.submit(HERE, &older(orders)).unwrap();
        world.rounds(1);
    }
    let both = || (world.placing(MEAN), world.placing(SLOWEST_OF_IT));
    assert_eq!(both(), (Some(1_000), None));
    world.tallies(HERE, START, 1_020, &[(QUICK, 1_000), (SLOW, 20)]);
    assert_eq!(
        both(),
        (Some(1_000), None),
        "nobody knows how many came now"
    );
    world.rounds(1);
    world.tallies(HERE, START, 1_030, &[(QUICK, 1_010)]);
    assert_eq!(both(), (Some(1_000), Some(most_in(QUICK))));
}

#[test]
fn a_spread_goes_on_past_a_restart_and_past_the_computer_that_told_it() {
    let world = network();
    world.tallies(HERE, START - DAY, 1_000, &[(QUICK, 1_000)]);
    world.rounds(1);
    world.tallies(HERE, world.now() - MINUTE, 3, &[(SLOW, 3)]);
    assert_eq!(world.placing(SLOWEST_OF_IT), Some(most_in(SLOW)));
    world.rounds(3);
    world.tallies(THERE, START - DAY, 900, &[(QUICK, 880), (SLOW, 20)]);
    assert_eq!(world.placing(SLOWEST_OF_IT), None);
    world.rounds(1);
    world.tallies(THERE, START - DAY, 910, &[(QUICK, 890)]);
    assert_eq!(world.placing(SLOWEST_OF_IT), Some(most_in(QUICK)));
}

fn says_of(counted: Counted, part: &str, began: u64, buckets: Option<&[(u16, u64)]>) -> Op {
    let held = |buckets: &[(u16, u64)]| buckets.iter().map(|(_, held)| held).sum::<u64>();
    let part = (!part.is_empty()).then(|| part.to_owned());
    let count = |buckets| Count {
        of: counted,
        total: held(buckets) * 1_000,
        per: Some(held(buckets)),
    };
    let told = Told {
        program: Some(SHOP.to_owned()),
        part: part.clone(),
        counts: buckets.map(count).into_iter().collect(),
    };
    let spread = |buckets: &[(u16, u64)]| Spreads {
        of: counted,
        program: Some(SHOP.to_owned()),
        part: part.clone(),
        buckets: buckets.to_vec(),
    };
    let tally = Tally {
        node: Some(Counts {
            began,
            told: vec![told],
        }),
        halo: None,
        spreads: buckets.map(spread).into_iter().collect(),
    };
    Op::Tally {
        tally: tally.into(),
    }
}

#[test]
fn a_restart_after_which_nothing_came_at_first_leaves_nothing_of_the_count_before() {
    let world = network();
    let asked = |began, buckets| {
        let told = says_of(Counted::QueryTime, "", began, buckets);
        world.submit(HERE, &told).unwrap();
        let stood = [50, 95].map(|n| world.newest_of(&at_percentile("query-time", n), SHOP));
        world.rounds(1);
        stood
    };
    asked(START - DAY, Some(&[(QUICK, 1_000), (SLOW, 5)]));
    let anew = world.now();
    assert_eq!(asked(anew, None), [None, None]);
    let first = asked(anew, Some(&[(QUICK, 94), (SLOW, 6)]));
    assert_eq!(first, [QUICK, SLOW].map(|bucket| Some(most_in(bucket))));
    let next = asked(anew, Some(&[(QUICK, 194)]));
    assert_eq!(next, [Some(most_in(QUICK)); 2]);
}

#[test]
fn what_first_comes_again_long_after_a_restart_or_from_another_computer_is_known_whole() {
    for (teller, rounds_away) in [(HERE, 1), (THERE, 3)] {
        let world = network();
        let does = |teller, began, part: &str, held| {
            let told = says_of(Counted::OpTime, part, began, Some(&[(SLOW, held)]));
            world.submit(teller, &told).unwrap();
        };
        does(HERE, START - DAY, PLACE, 7);
        world.rounds(rounds_away);
        let anew = world.now();
        does(teller, anew, "ship_order", 1);
        world.rounds(1);
        does(teller, anew, PLACE, 2);
        let line = |figure| world.line(figure, &placing(), anew, world.now() + EVERY, EVERY);
        let ends = |figure| line(figure).into_iter().flatten().last();
        assert_eq!(ends(MEAN), Some(1_000));
        assert_eq!(ends(SLOWEST_OF_IT), Some(most_in(SLOW)));
    }
}

#[test]
fn a_spread_is_kept_by_the_day_once_no_week_before_asks_for_its_hours() {
    let world = network();
    let midnight = START / DAY * DAY + DAY;
    let hours = 11 * DAY / HOUR;
    for hour in 0..=hours {
        world.at_the_time(midnight + hour * HOUR);
        let slow = (hour + 12) / 24;
        let buckets = [(QUICK, 1_000 + hour - slow), (SLOW, slow)];
        world.tallies(HERE, midnight, 1_000 + hour, &buckets);
    }
    let line = |from, to, step| world.line("op-time@99", &placing(), from, to, step);
    let days = line(midnight, midnight + 11 * DAY, DAY);
    assert_eq!(days, vec![Some(most_in(SLOW)); 11]);
    let of_hours = |from| line(from, from + DAY, HOUR).iter().flatten().count();
    let a_week_before = of_hours(midnight + 3 * DAY);
    assert_eq!(a_week_before, 24);
    let first = of_hours(midnight);
    assert!(first <= 1, "{first} readings of a day that is one by then");
}

#[test]
fn only_what_spreads_has_a_percentile_and_it_stands_beside_the_mean() {
    let world = network();
    let mean = world.figure(MEAN).unwrap();
    let slowest = world.figure(SLOWEST_OF_IT).unwrap();
    assert_eq!(slowest.figure, SLOWEST_OF_IT);
    assert_eq!((slowest.unit, slowest.takes), (mean.unit, mean.takes));
    assert!(slowest.title.contains("95"), "{}", slowest.title);
    assert!(slowest.also.iter().all(|also| also.title.contains("95")));
    for none in ["ops@95", "op-time@0", "nothing@95"] {
        assert_eq!(world.figure(none), None);
        let things = Vec::new();
        let page = PageRequest::first(10);
        let figure = none.to_owned();
        let asked = Query::Standings {
            figure,
            things,
            page,
        };
        assert!(world.ask(&asked).is_err(), "{none}");
    }
    let page = PageRequest::first(1_000);
    let Reply::Figures(all) = world.ask(&Query::Figures { page }).unwrap() else {
        panic!("Figures answers figures");
    };
    let all = all.items.into_iter().map(|one| one.read().unwrap().figure);
    let all: Vec<String> = all.collect();
    for listed in [MEAN, SLOWEST_OF_IT, "ops"] {
        assert_eq!(all.iter().filter(|figure| *figure == listed).count(), 1);
    }
    world.tallies(HERE, START, 1_000, &[(QUICK, 1_000)]);
    world.rounds(1);
    world.tallies(HERE, START, 1_010, &[(QUICK, 1_010)]);
    let program = Query::Program {
        program: SHOP.to_owned(),
        page: PageRequest::first(10),
    };
    let Reply::Standings(of_the_shop) = world.ask(&program).unwrap() else {
        panic!("Program answers standings");
    };
    let standings = of_the_shop.items.into_iter().map(|one| one.read().unwrap());
    let figures: Vec<_> = standings
        .map(|one: Standing| (one.series.figure, one.newest))
        .collect();
    let beside = [
        (MEAN.to_owned(), Some(1_000)),
        (SLOWEST_OF_IT.to_owned(), Some(most_in(QUICK))),
    ];
    assert_eq!(figures, beside);
}

#[test]
fn a_day_on_which_only_a_few_were_slow_is_among_what_moved() {
    let world = network();
    let round = Op::Work { work: Work::Round };
    world.submit(OTHER, &round).unwrap();
    let midnight = START / DAY * DAY + DAY;
    let days: [&[(u16, u64)]; 3] = [
        &[(QUICK, 1_000)],
        &[(QUICK, 1_100)],
        &[(QUICK, 1_190), (SLOW, 10)],
    ];
    for (day, buckets) in (0..).zip(days) {
        world.at_the_time(midnight + day * DAY);
        world.tallies(HERE, START, 1_000 + day * 100, buckets);
    }
    world.rounds(3);
    let page = PageRequest::first(10);
    let Reply::Moved(moved) = world.ask(&Query::Moved { day: None, page }).unwrap() else {
        panic!("Moved answers what moved");
    };
    let moved = moved.items.into_iter().map(|one| one.read().unwrap());
    let moved: Vec<_> = moved
        .map(|one| (one.series.figure, one.day_before, one.value))
        .collect();
    let slowest = SLOWEST_OF_IT.to_owned();
    let expected = (slowest, Some(most_in(QUICK)), most_in(SLOW));
    assert_eq!(moved, [expected]);
}

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
struct Packed {
    took: u64,
    each: Spread,
}

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
enum Packing {
    Packed(Packed),
}

/// A shop's program that knows how long each order it sent took to pack: what is waiting took a second.
struct Packs;

impl Program for Packs {
    const NAME: &'static str = SHOP;
    type Op = Put;
    type Query = Orders;
    type Reply = Packing;
    const TABLES: &'static [::program::schema::Table] = &[SHOPS.table()];

    fn execute(ctx: &ExecCtx, put: Put) -> Result<(), Error> {
        Shops::execute(ctx, put)
    }

    fn query(ctx: &QueryCtx, _: Orders) -> Result<Packing, Error> {
        let (mut took, mut each) = (0, Spread::default());
        for (_, shop) in SHOPS.all(ctx)? {
            for (orders, one) in [(shop.sent, 1_000), (shop.waiting, 1_000_000)] {
                took += orders * one;
                (0..orders).for_each(|_| each.count(one));
            }
        }
        Ok(Packing::Packed(Packed { took, each }))
    }
}

fn packing(takes: Takes, per: &str) -> Definition {
    let mut packing = waiting(false);
    packing.title = "Time to pack an order".into();
    packing.unit = Unit::Microseconds;
    packing.takes = takes;
    packing.source = Source {
        query: r#""greeting""#.into(),
        at: "/packed/took".into(),
        thing: None,
        per: Some(per.into()),
    };
    packing
}

#[test]
fn a_program_that_keeps_a_spread_has_its_percentiles_by_one_op() {
    let world = network();
    world.installs::<Packs>();
    world.shop("Mill", 0, 100);
    let refused = Op::Define {
        program: SHOP.to_owned(),
        figure: packing(Takes::Spread, "/packed/took"),
    };
    let refused = world.submit(MAKER, &refused).unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT);
    let figure = world.defines(packing(Takes::Spread, "/packed/each"));
    world.shop("Mill", 6, 194);
    world.rounds(1);
    let newest = |figure: &str| world.newest(figure)[0].1;
    assert_eq!(newest(&figure), Some((94 * 1_000 + 6 * 1_000_000) / 100));
    assert_eq!(newest(&at_percentile(&figure, 50)), Some(1_024));
    let slow = abi::spread::bucket_of(1_000_000);
    assert_eq!(newest(&at_percentile(&figure, 95)), Some(most_in(slow)));
}
