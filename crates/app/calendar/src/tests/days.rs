use super::*;

const THURSDAYS: Option<&str> = Some("FREQ=WEEKLY;BYDAY=TH");

fn weekly(world: &World) -> EventId {
    let make = Make {
        repeats: THURSDAYS,
        people: vec![world.mina, world.jun],
        ..meeting("Weekly", "2027-02-04 15:00", "2027-02-04 16:00")
    };
    world.makes(make)
}

#[test]
fn what_an_account_is_in_and_what_is_everyones_stand_on_its_days_in_order_a_page_at_a_time() {
    let world = world();
    weekly(&world);
    world.makes(Make {
        title: "Office closed",
        starts: "2027-02-10",
        ends: Some("2027-02-11"),
        ..Make::default()
    });
    world.makes(Make {
        people: vec![world.sora],
        ..meeting("Dentist", "2027-02-11 09:00", "2027-02-11 10:00")
    });
    let of_mina = world.lines(&[world.mina], "2027-02-01", "2027-02-18");
    assert_eq!(
        of_mina,
        [
            "Weekly 2027-02-04 15:00",
            "Office closed 2027-02-10",
            "Weekly 2027-02-11 15:00",
            "Weekly 2027-02-18 15:00",
        ]
    );
    let both = world.lines(&[world.mina, world.sora], "2027-02-11", "2027-02-11");
    let on_the_day = [
        "Office closed 2027-02-10",
        "Dentist 2027-02-11 09:00",
        "Weekly 2027-02-11 15:00",
    ];
    assert_eq!(both, on_the_day);
}

#[test]
fn whole_days_are_the_same_date_wherever_they_are_read() {
    let world = world();
    world.makes(Make {
        title: "Holiday",
        starts: "2027-02-10",
        ..Make::default()
    });
    for zone in ["Pacific/Auckland", "America/Los_Angeles", "UTC"] {
        for (day, stands) in [("2027-02-09", 0), ("2027-02-10", 1), ("2027-02-11", 0)] {
            let days = Query::Days {
                from: day.into(),
                to: day.into(),
                zone: zone.into(),
                of: Vec::new(),
                lists: Vec::new(),
                page: PageRequest::first(10),
            };
            let there = world.asks(days, |reply| match reply {
                Reply::Days(page) => Some(page.items.len()),
                _ => None,
            });
            assert_eq!(there, stands, "{day} in {zone}");
        }
    }
}

#[test]
fn a_time_that_moves_alone_leaves_the_others_and_keeps_its_name() {
    let world = world();
    let event = weekly(&world);
    world.moves(
        event,
        time(1, 2),
        "2027-02-12 10:00",
        Some("2027-02-12 11:00"),
    );
    let days = world.days(&[world.jun], "2027-02-01", "2027-02-19");
    assert_eq!(names(&days), [(1, 1), (1, 2), (1, 3)]);
    assert_eq!(days[1].starts, "2027-02-12 10:00");
    assert_eq!((days[1].is_moved, days[2].is_moved), (true, false));
    let changed = world.whole(event, Some(time(1, 2))).changed;
    assert_eq!(changed.map(|stamp| stamp.by), Some(world.mina));
}

#[test]
fn a_rule_changed_from_a_time_on_keeps_the_past_and_the_names_of_what_takes_place_as_often() {
    let world = world();
    let event = weekly(&world);
    let from_the_third_on = Op::SetWhen {
        event,
        from: time(1, 3),
        when: When {
            starts: "2027-02-16 15:00".into(),
            ends: Some("2027-02-16 16:00".into()),
            zone: None,
            repeats: Some("FREQ=WEEKLY;BYDAY=TU".into()),
        },
    };
    world.does(
        MINA,
        Op::SetZone {
            zone: Some(SEOUL.into()),
        },
    );
    let named: Time = abi::decode(&world.does(MINA, from_the_third_on)).unwrap();
    assert_eq!(named, time(1, 3));
    let days = world.days(&[world.jun], "2027-02-01", "2027-02-28");
    assert_eq!(names(&days), [(1, 1), (1, 2), (1, 3), (1, 4)]);
    assert_eq!(days[2].starts, "2027-02-16 15:00");

    let daily = Op::SetWhen {
        event,
        from: time(1, 4),
        when: When {
            starts: "2027-02-23 09:00".into(),
            ends: Some("2027-02-23 09:30".into()),
            zone: Some(SEOUL.into()),
            repeats: Some("FREQ=DAILY;COUNT=2".into()),
        },
    };
    let named: Time = abi::decode(&world.does(MINA, daily)).unwrap();
    assert_eq!(
        named,
        time(2, 1),
        "a time that takes place otherwise is a new one"
    );
    let days = world.days(&[world.jun], "2027-02-15", "2027-03-31");
    assert_eq!(names(&days), [(1, 3), (2, 1), (2, 2)]);
}

#[test]
fn what_took_place_once_and_repeats_from_now_on_keeps_its_first_time() {
    let world = world();
    let event = world.makes(Make {
        people: vec![world.mina],
        ..meeting("Review", "2027-02-03 10:00", "2027-02-03 11:00")
    });
    let weekly = Op::SetWhen {
        event,
        from: time(1, 1),
        when: When {
            starts: "2027-02-03 10:00".into(),
            ends: Some("2027-02-03 11:00".into()),
            zone: Some(SEOUL.into()),
            repeats: Some("FREQ=WEEKLY".into()),
        },
    };
    world.does(MINA, weekly);
    let days = world.days(&[world.mina], "2027-02-01", "2027-02-14");
    assert_eq!(names(&days), [(1, 1), (1, 2)]);
    assert_eq!(world.event(event).stretches.len(), 1);
}

#[test]
fn a_time_called_off_stands_as_that_and_all_of_it_ends_from_then_on() {
    let world = world();
    let event = weekly(&world);
    let off = |time: Option<Time>| Op::CallOff { event, time };
    world.does(JUN, off(Some(time(1, 1))));
    world.at(START + 6 * DAY);
    world.does(MINA, off(None));
    let days = world.days(&[world.mina], "2027-02-01", "2027-02-28");
    assert_eq!(
        names(&days),
        [(1, 1)],
        "what was before it was called off stays"
    );
    assert_eq!(days[0].stands, Stands::CalledOff);
    world.does(MINA, Op::BringBack { event, time: None });
    let days = world.days(&[world.mina], "2027-02-01", "2027-02-28");
    assert_eq!(names(&days), [(1, 1), (1, 2), (1, 3), (1, 4)]);
}

#[test]
fn an_events_times_are_read_back_from_now_and_ahead() {
    let world = world();
    let event = weekly(&world);
    world.at(START + 17 * DAY + 8 * HOUR);
    let times = |ahead: bool, after: Option<Vec<u8>>| {
        let asked = Query::Times {
            event,
            ahead,
            zone: SEOUL.into(),
            page: PageRequest::resume(after, 2),
        };
        world.asks(asked, |reply| match reply {
            Reply::Times(page) => {
                let shown: Vec<Shown> = page.items.iter().filter_map(Open::read).collect();
                Some((names(&shown), page.next))
            }
            _ => None,
        })
    };
    let (back, next) = times(false, None);
    assert_eq!(back, [(1, 4), (1, 3)]);
    assert_eq!(times(false, next).0, [(1, 2), (1, 1)]);
    assert_eq!(times(true, None).0, [(1, 4), (1, 5)]);
}

#[test]
fn a_rule_or_a_zone_that_cant_be_read_is_refused_with_the_part() {
    let world = world();
    let refused = |repeats: &'static str| {
        let make = Make {
            repeats: Some(repeats),
            ..meeting("Weekly", "2027-02-04 15:00", "2027-02-04 16:00")
        };
        world.refuses(MINA, make.op())
    };
    assert!(refused("FREQ=HOURLY").contains("HOURLY"));
    let backwards = meeting("Back", "2027-02-04 15:00", "2027-02-04 14:00");
    assert!(world.refuses(MINA, backwards.op()).contains("14:00"));
}

#[test]
fn a_time_goes_where_the_clock_of_whoever_moves_it_says_and_keeps_its_events_zone() {
    let world = world();
    let event = world.makes(Make {
        people: vec![world.jun],
        ..meeting("Tasting", "2027-02-08 10:00", "2027-02-08 11:00")
    });
    let on = |zone: Option<&str>| Op::Move {
        moves: vec![Moved {
            event,
            time: time(1, 1),
            starts: "2027-02-08 15:00".to_owned(),
            ends: Some("2027-02-08 16:00".to_owned()),
            zone: zone.map(str::to_owned),
        }],
    };
    world.does(MINA, on(Some("Pacific/Auckland")));
    let whole = world.whole(event, None);
    assert_eq!(whole.shown.starts, "2027-02-08 11:00");
    let kept = whole.event.stretches[0].read().unwrap().when;
    assert_eq!(kept.zone.as_deref(), Some(SEOUL));
    assert_eq!(kept.ends.as_deref(), Some("2027-02-08 12:00"));
    world.does(MINA, on(None));
    assert_eq!(world.whole(event, None).shown.starts, "2027-02-08 15:00");
}
