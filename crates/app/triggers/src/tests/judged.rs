//! What a reading comes to: which limits there are, what counts as a reading in a row, and what is left
//! as it was.
use super::*;

fn part(figure: &str, span: Span, is: Is) -> Part {
    Part {
        figure: figure.into(),
        span,
        is,
    }
}

fn is_met(world: &World, trigger: TriggerId) -> bool {
    world.trigger(trigger).open.is_some()
}

#[test]
fn a_reading_that_says_otherwise_begins_the_count_anew() {
    let world = world();
    world.sets(world.terms());
    for waiting in [23, 23, 5, 23, 23] {
        world.shop("Quay", waiting, 100);
        world.readings(1);
    }
    assert!(!is_met(&world, 1));
    world.readings(1);
    assert!(is_met(&world, 1));
}

#[test]
fn every_part_has_to_be_so_of_one_and_the_same_thing() {
    let world = world();
    let share = Than::ShareOf {
        figure: TAKEN.into(),
        millionths: 200_000,
    };
    world.sets(Terms {
        when: vec![over(20), part(WAITING, Span::Reading, Is::Over(share))],
        readings: 1,
        ..world.terms()
    });
    world.shop("Quay", 23, 1_000);
    world.shop("Mill", 19, 20);
    world.readings(1);
    assert!(!is_met(&world, 1), "one is over each, and none over both");
    world.shop("Quay", 23, 100);
    world.readings(1);
    let (_, _, text) = world.said().pop().unwrap();
    let said = "- Orders waiting of `Quay`: 23, over 20 and over 20% of Orders taken (20)";
    assert!(text.contains(said), "{text}");
}

#[test]
fn a_limit_may_be_one_to_stay_over() {
    let world = world();
    let dry = part(TAKEN, Span::Reading, Is::Under(Than::Number(50)));
    world.sets(Terms {
        when: vec![dry],
        readings: 1,
        ..world.terms()
    });
    world.readings(1);
    assert!(!is_met(&world, 1));
    world.shop("Dock", 0, 49);
    world.readings(1);
    assert_eq!(world.crossed(1, 1), [("Dock".into(), false)]);
}

/// How long an order took to pack, a figure that takes a spread, by its id.
pub(super) fn packing(world: &World) -> String {
    let packing = Definition {
        title: "Time to pack an order".into(),
        meaning: String::new(),
        also: Vec::new(),
        unit: Unit::Microseconds,
        of: Of::Network,
        takes: Takes::Spread,
        source: Source {
            query: r#""packing""#.into(),
            at: "/packing/took".into(),
            thing: None,
            per: Some("/packing/each".into()),
        },
    };
    let packing = Figures::Define {
        program: SHOP.into(),
        figure: packing,
    };
    abi::decode(&world.figures(&packing)).unwrap()
}

fn over_five_seconds(world: &World, figure: &str) -> Terms {
    Terms {
        when: vec![part(
            figure,
            Span::Reading,
            Is::Over(Than::Number(5_000_000)),
        )],
        readings: 1,
        ..world.terms()
    }
}

#[test]
fn a_few_slow_ones_meet_a_limit_that_their_mean_stays_under() {
    let world = world();
    let packing = packing(&world);
    let slowest = at_percentile(&packing, 95);
    for figure in [&packing, &slowest] {
        world.sets(over_five_seconds(&world, figure));
    }
    let refused = Op::Set {
        terms: over_five_seconds(&world, &at_percentile(WAITING, 95)),
        in_place_of: None,
    };
    assert!(world.submit(MAKER, &refused).is_err());
    world.shop("Quay", 8, 194);
    world.readings(1);
    assert_eq!([1, 2].map(|trigger| is_met(&world, trigger)), [false, true]);
    let (_, _, text) = world.said().pop().unwrap();
    assert!(text.contains("95"), "{text}");
    world.shop("Quay", 8, 294);
    world.readings(1);
    assert_eq!([1, 2].map(|trigger| is_met(&world, trigger)), [false; 2]);
}

#[test]
fn what_has_no_week_before_it_is_not_judged_by_one() {
    let world = world();
    let twice = Is::Over(Than::WeekBefore(2 * MILLION));
    world.sets(Terms {
        when: vec![part(WAITING, Span::Hour, twice)],
        readings: 1,
        ..world.terms()
    });
    world.shop("Quay", 1_000, 100);
    world.readings(3);
    let trigger = world.trigger(1);
    assert_eq!((trigger.open, trigger.stuck), (None, None));
    assert!(trigger.judged > trigger.set.time);
}

#[test]
fn twice_a_week_before_is_met_by_what_doubled() {
    let world = world();
    let twice = Is::Over(Than::WeekBefore(2 * MILLION));
    world.sets(Terms {
        when: vec![part(WAITING, Span::Hour, twice)],
        readings: 1,
        ..world.terms()
    });
    let hours = |hours: u64| world.readings(hours * 12);
    hours(2);
    world.at_the_time(world.now() + 7 * DAY - 120 * MINUTE);
    hours(1);
    assert!(!is_met(&world, 1), "as many wait as did then");
    world.shop("Quay", 9, 100);
    hours(1);
    assert_eq!(world.crossed(1, 1), [("Quay".into(), false)]);
}

#[test]
fn a_thing_left_out_or_not_named_is_not_judged() {
    let world = world();
    world.sets(Terms {
        except: vec!["Quay".into()],
        readings: 1,
        ..world.terms()
    });
    world.sets(Terms {
        things: vec!["Mill".into()],
        readings: 1,
        ..world.terms()
    });
    world.shop("Quay", 23, 100);
    world.readings(2);
    assert!(!is_met(&world, 1));
    assert!(!is_met(&world, 2));
    world.shop("Pier", 23, 100);
    world.readings(2);
    assert_eq!(
        world.crossed(1, 1),
        [("Pier".into(), false)],
        "one that came since"
    );
    assert!(!is_met(&world, 2));
}

#[test]
fn a_thing_with_no_value_is_named_and_judged_once_it_has_one() {
    let world = world();
    let was_set = world.sets(Terms {
        things: vec!["Harbor".into(), "Quay".into()],
        readings: 1,
        ..world.terms()
    });
    assert_eq!(was_set.absent, ["Harbor"]);
    world.shop("Harbor", 23, 100);
    world.puts(&Put::Gone("Quay".into()));
    world.readings(1);
    assert_eq!(world.crossed(1, 1), [("Harbor".into(), false)]);
    assert_eq!(world.trigger(1).absent, ["Quay"]);
}

#[test]
fn where_there_is_nothing_it_is_judged_all_the_same() {
    let world = world();
    world.sets(world.terms());
    for shop in ["Dock", "Mill", "Quay"] {
        world.puts(&Put::Gone(shop.into()));
    }
    world.readings(2);
    let before = world.trigger(1).judged;
    world.readings(1);
    assert_eq!(world.trigger(1).judged - before, metrics_contract::EVERY);
}

#[test]
fn a_thing_that_is_gone_is_back() {
    let world = world();
    world.sets(Terms {
        readings: 1,
        ..world.terms()
    });
    world.shop("Quay", 23, 100);
    world.readings(1);
    assert!(is_met(&world, 1));
    world.puts(&Put::Gone("Quay".into()));
    world.readings(1);
    let firing = world.firing(1, 1).unwrap();
    assert!(matches!(firing.over, Some(Over::Back { .. })));
}

#[test]
fn a_thing_of_which_nothing_came_for_a_day_is_back_though_metrics_lists_it() {
    let world = world();
    let slowest = at_percentile(&packing(&world), 95);
    let later = |by: u64| {
        world.at_the_time(world.now() + by);
        world.readings(1);
    };
    later(DAY);
    world.sets(over_five_seconds(&world, &slowest));
    world.shop("Quay", 8, 100);
    world.readings(1);
    assert!(is_met(&world, 1));
    later(2 * metrics_contract::HOUR);
    assert!(is_met(&world, 1), "it was slow within the day");
    later(DAY);
    let asked = metrics_contract::Query::Standings {
        figure: slowest,
        things: Vec::new(),
        page: PageRequest::every(),
    };
    let listed = world.chain.query(FIGURES, &asked).unwrap();
    let metrics_contract::Reply::Standings(listed) = listed else {
        panic!("Standings answers each thing: {listed:?}");
    };
    assert_eq!(listed.items.len(), 1);
    let firing = world.firing(1, 1).unwrap();
    assert!(matches!(firing.over, Some(Over::Back { .. })));
    world.shop("Quay", 16, 100);
    world.readings(1);
    assert!(is_met(&world, 1), "it is judged again once something comes");
}

#[test]
fn a_quiet_day_does_not_begin_the_count_of_the_slow_ones_anew() {
    let world = world();
    let slowest = at_percentile(&packing(&world), 95);
    world.sets(Terms {
        readings: 3,
        ..over_five_seconds(&world, &slowest)
    });
    for slow in 1..=3 {
        assert!(!is_met(&world, 1), "{slow}");
        world.at_the_time(world.now() + 2 * DAY);
        world.shop("Quay", 2 + slow, 100);
        world.readings(1);
    }
    assert!(is_met(&world, 1));
}

#[test]
fn one_that_cannot_be_judged_says_why_and_holds_up_no_other() {
    let world = world();
    let share = Than::ShareOf {
        figure: TAKEN.into(),
        millionths: 200_000,
    };
    world.sets(Terms {
        when: vec![part(WAITING, Span::Reading, Is::Over(share))],
        readings: 1,
        ..world.terms()
    });
    world.sets(Terms {
        readings: 1,
        ..world.terms()
    });
    world.figures(&Figures::End {
        figure: TAKEN.into(),
    });
    world.shop("Quay", 23, 100);
    world.readings(2);
    let stuck = world.trigger(1).stuck.expect("its other figure is gone");
    assert!(stuck.contains(TAKEN), "{stuck:?}");
    let ended = Silent::Ended {
        figure: TAKEN.into(),
    };
    assert_eq!(world.silent(1), Some(ended));
    assert_eq!(world.silent(2), None);
    assert!(is("stuck")(world.stands_as("1")));
    assert!(is_met(&world, 2), "the one after it is judged");
    let anew = world.defines("Orders taken", "taken");
    world.readings(1);
    assert!(
        world.trigger(1).stuck.is_some(),
        "another figure of the same title is not the one it was set on"
    );
    assert_ne!(anew, TAKEN);
}

#[test]
fn a_judging_nobody_booked_changes_nothing() {
    let world = world();
    world.sets(world.terms());
    world.shop("Quay", 23, 100);
    world.readings(1);
    let judge = Op::Judge {
        figure: WAITING.into(),
    };
    for _ in 0..3 {
        world.submit(OTHER, &judge).unwrap();
        world.settles();
    }
    assert!(
        !is_met(&world, 1),
        "one reading looked at four times is one"
    );
}

#[test]
fn one_whose_own_figure_ended_or_is_not_read_says_so_though_nothing_judges_it() {
    let world = world();
    world.sets(world.terms());
    let taken = Part {
        figure: TAKEN.into(),
        ..over(20)
    };
    world.sets(Terms {
        when: vec![taken],
        ..world.terms()
    });
    world.readings(1);
    assert!(is("watching")(world.stands_as("1")));
    world.figures(&Figures::End {
        figure: WAITING.into(),
    });
    world.readings(1);
    assert_eq!(world.trigger(1).stuck, None, "it was never judged again");
    let ended = Silent::Ended {
        figure: WAITING.into(),
    };
    assert_eq!(world.silent(1), Some(ended));
    assert!(is("stuck")(world.stands_as("1")));
    for shop in 0..101 {
        world.shop(&format!("Stall {shop}"), 0, 100);
    }
    world.readings(1);
    let silent = world.silent(2);
    let is_unread = matches!(&silent, Some(Silent::Unread { figure, .. }) if figure == TAKEN);
    assert!(is_unread, "its answer goes on past its page: {silent:?}");
    assert!(is("stuck")(world.stands_as("2")));
    world.submit(MAKER, &Op::End { trigger: 1 }).unwrap();
    assert_eq!(world.silent(1), None, "one that ended has nothing to watch");
}

/// What metrics reads as the figure this program says of itself, in microseconds.
fn unjudged_for(world: &World) -> Vec<u64> {
    let own = <Triggers as figures_trait::Figures>::figures().remove(0);
    let asked = metrics_contract::Query::Try {
        program: PROGRAM.into(),
        figure: own.figure,
    };
    let answered = world.chain.query(FIGURES, &asked).unwrap();
    let metrics_contract::Reply::Tried(tried) = answered else {
        panic!("Try answers what it would read: {answered:?}");
    };
    let tried = tried.read().unwrap();
    assert_eq!(tried.trouble, None);
    tried
        .values
        .into_iter()
        .map(|(_, value, _)| value)
        .collect()
}

#[test]
fn how_long_the_longest_was_not_judged_is_a_figure_whatever_their_number() {
    const A_MINUTE: u64 = 60_000_000;
    let world = world();
    assert!(unjudged_for(&world).is_empty(), "none stands");
    assert_eq!(world.longest_unjudged(), None);
    let taken = Part {
        figure: TAKEN.into(),
        ..over(20)
    };
    world.sets(Terms {
        when: vec![taken],
        ..world.terms()
    });
    for _ in 0..101 {
        let set = Op::Set {
            terms: world.terms(),
            in_place_of: None,
        };
        world.submit(MAKER, &set).unwrap();
    }
    let every_one_is_judged = || {
        world.readings(1);
        for _ in 0..10 {
            world.settles();
        }
    };
    every_one_is_judged();
    world.at_the_time(world.now() + MINUTE);
    assert_eq!(unjudged_for(&world), [A_MINUTE]);
    world.figures(&Figures::End {
        figure: TAKEN.into(),
    });
    let judged = world.trigger(1).judged;
    every_one_is_judged();
    assert_eq!(world.longest_unjudged(), Some(1));
    let ended = Silent::Ended {
        figure: TAKEN.into(),
    };
    assert_eq!(world.silent(1), Some(ended));
    assert_eq!(unjudged_for(&world), [(world.now() - judged) * 1_000]);
    world.submit(MAKER, &Op::End { trigger: 1 }).unwrap();
    assert_eq!(world.longest_unjudged(), Some(2));
    assert_eq!(world.silent(2), None);
}

#[test]
fn a_trigger_stands_on_what_a_programs_code_says_before_metrics_has_come_to_it() {
    let world = world();
    let own = metrics_contract::own_figure(PROGRAM, "unjudged-for");
    let on = |figure: &str| Terms {
        when: vec![Part {
            figure: figure.to_owned(),
            ..over(20)
        }],
        ..world.terms()
    };
    let asked = metrics_contract::Query::Figure {
        figure: own.clone(),
    };
    let known = world.chain.query(FIGURES, &asked).unwrap();
    let is_unknown = matches!(known, metrics_contract::Reply::Figure(None));
    assert!(is_unknown, "{known:?}");
    let of_the_dock = Terms {
        things: vec!["Dock".into()],
        ..on(&own)
    };
    assert_eq!(world.sets(of_the_dock).absent, ["Dock"]);
    let every = Query::Triggers {
        page: PageRequest::every(),
    };
    let Reply::Triggers(listed) = world.ask(&every) else {
        panic!("Triggers answers those that stand");
    };
    assert_eq!(listed.items[0].read().unwrap().silent, None);
    assert!(is("watching")(world.stands_as("1")));
    for nobodys in ["unjudged", "unjudged-for-long"] {
        let set = Op::Set {
            terms: on(&metrics_contract::own_figure(PROGRAM, nobodys)),
            in_place_of: None,
        };
        let refused = world.submit(MAKER, &set).unwrap_err();
        assert_eq!(refused.code, code::NOT_FOUND, "{refused:?}");
    }
}
