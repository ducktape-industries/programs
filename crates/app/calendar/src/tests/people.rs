use store::standings::On;

use super::*;

fn seats(world: &World, event: EventId) -> Vec<(AccountNumber, Option<Answer>)> {
    let people = world.event(event).people.into_iter();
    let people = people.filter_map(|seat| seat.read());
    people.map(|seat| (seat.account, seat.answer)).collect()
}

fn says(event: EventId, time: Option<Time>, answer: Answer) -> Op {
    Op::Answer {
        event,
        time,
        answer,
    }
}

#[test]
fn whoever_is_asked_in_answers_for_all_times_or_for_one() {
    let world = world();
    let event = world.makes(Make {
        repeats: Some("FREQ=WEEKLY"),
        people: vec![world.mina, world.jun],
        ..meeting("Weekly", "2027-02-04 15:00", "2027-02-04 16:00")
    });
    let made_it = (world.mina, Some(Answer::Yes));
    assert_eq!(seats(&world, event), [made_it, (world.jun, None)]);
    world.does(JUN, says(event, None, Answer::Yes));
    world.does(JUN, says(event, Some(time(1, 2)), Answer::No));
    assert_eq!(seats(&world, event)[1], (world.jun, Some(Answer::Yes)));
    let there = world.whole(event, Some(time(1, 2))).shown.people[1].read();
    assert_eq!(there.unwrap().answer, Some(Answer::No));
    let isnt_in_it = says(event, None, Answer::Yes);
    assert!(world.refuses(SORA, isnt_in_it).contains("aren't in"));
}

#[test]
fn whoever_goes_out_keeps_what_was_and_has_nothing_to_come() {
    let world = world();
    let event = world.makes(Make {
        repeats: Some("FREQ=WEEKLY"),
        people: vec![world.mina, world.jun],
        ..meeting("Weekly", "2027-02-04 15:00", "2027-02-04 16:00")
    });
    world.at(START + 7 * DAY);
    let account = world.jun;
    world.does(MINA, Op::TakeOut { event, account });
    let was = world.days(&[world.jun], "2027-02-01", "2027-02-28");
    assert_eq!(names(&was), [(1, 1)]);
    let people = vec![world.sora];
    world.does(MINA, Op::AddPeople { event, people });
    let comes = world.days(&[world.sora], "2027-02-01", "2027-02-20");
    assert_eq!(names(&comes), [(1, 2), (1, 3)]);
}

#[test]
fn people_are_free_but_for_what_they_come_to() {
    let world = world();
    world.makes(Make {
        people: vec![world.mina],
        ..meeting("Dentist", "2027-02-02 09:00", "2027-02-02 11:00")
    });
    let refused = world.makes(Make {
        people: vec![world.jun],
        ..meeting("Fair", "2027-02-02 13:00", "2027-02-02 18:00")
    });
    world.does(JUN, says(refused, None, Answer::No));
    world.makes(Make {
        people: vec![world.jun],
        ..meeting("Call", "2027-02-02 11:30", "2027-02-02 12:00")
    });
    let free = Query::Free {
        people: vec![world.mina, world.jun],
        minutes: 45,
        from: "2027-02-02".into(),
        to: "2027-02-02".into(),
        zone: SEOUL.into(),
        open: "09:00".into(),
        close: "18:00".into(),
        weekends: false,
        page: PageRequest::first(10),
    };
    let slots = world.asks(free, |reply| match reply {
        Reply::Free(page) => {
            let slots = page.items.iter().filter_map(Open::read);
            Some(
                slots
                    .map(|slot| (slot.starts, slot.ends))
                    .collect::<Vec<_>>(),
            )
        }
        _ => None,
    });
    // the half hour between eleven and the call is too short
    assert_eq!(
        slots,
        [("2027-02-02 12:00".to_owned(), "2027-02-02 18:00".to_owned())]
    );
}

#[test]
fn an_event_is_found_by_the_words_of_its_title() {
    let world = world();
    let event = world.makes(meeting(
        "Spring menu tasting",
        "2027-02-04 15:00",
        "2027-02-04 16:00",
    ));
    world.makes(meeting(
        "Spring cleaning",
        "2027-02-05 15:00",
        "2027-02-05 16:00",
    ));
    let found = |text: &str| {
        let ask = store::found::LinksFound {
            text: text.into(),
            page: PageRequest::first(10),
        };
        world.asks(Query::LinksFound(ask), |reply| match reply {
            Reply::LinksFound(page) => {
                let links = page.items.iter().filter_map(Open::read);
                Some(links.map(|link| link.address).collect::<Vec<_>>())
            }
            _ => None,
        })
    };
    assert_eq!(found("spring tast"), [format!("@{PROGRAM}/{event}")]);
    assert_eq!(found("spring").len(), 2);
    assert!(found("autumn").is_empty());
}

#[test]
fn a_meeting_that_is_over_is_found_by_its_name_at_its_last_time() {
    let world = world();
    let event = world.makes(meeting(
        "Spring menu tasting",
        "2027-02-04 15:00",
        "2027-02-04 16:00",
    ));
    world.at(START + 90 * DAY);
    let found = |text: &str| {
        let ask = Query::Find {
            text: text.to_owned(),
            zone: "Asia/Seoul".into(),
            page: PageRequest::first(10),
        };
        world.asks(ask, |reply| match reply {
            Reply::Found(page) => {
                Some(page.items.iter().filter_map(Open::read).collect::<Vec<_>>())
            }
            _ => None,
        })
    };
    for no_word in ["", "?", "( - )"] {
        assert_eq!(found(no_word), [], "{no_word:?}");
    }
    let found = found("tasting spr");
    let [shown] = &found[..] else {
        panic!("one event is called so: {found:?}");
    };
    assert_eq!(
        (shown.event, shown.starts.as_str()),
        (event, "2027-02-04 15:00")
    );
}

#[test]
fn a_meeting_stands_as_to_come_as_under_way_and_as_over() {
    let world = world();
    let event = world.makes(Make {
        people: vec![world.mina],
        ..meeting("Weekly", "2027-02-01 15:00", "2027-02-01 16:00")
    });
    let stands = || {
        let ask = store::standings::LinkStandings {
            paths: vec![vec![event.to_string()]],
            page: PageRequest::first(1),
        };
        world.asks(Query::LinkStandings(ask), |reply| match reply {
            Reply::LinkStandings(standings) => standings.items.into_iter().next()?.1,
            _ => None,
        })
    };
    assert!(matches!(stands().stage, Stage::Unstarted { .. }));
    world.at(START + 6 * HOUR);
    assert_eq!(stands().stage, Stage::UnderWay);
    world.at(START + 8 * HOUR);
    assert!(stands().stage.is_over());
}

/// A link that proposes another time for the one meeting of the world.
fn proposed(tail: &[&str]) -> Vec<String> {
    let steps = ["1", "1", "1", "to"].iter().chain(tail);
    steps.map(|step| (*step).to_owned()).collect()
}

impl World {
    fn offered(&self, path: &[String], reader: AccountNumber) -> Vec<Op> {
        let asked = Query::LinkActions {
            path: path.to_vec(),
            reader,
        };
        let actions = self.asks(asked, |reply| match reply {
            Reply::LinkActions(actions) => Some(actions),
            _ => None,
        });
        let sends = actions.into_iter().flat_map(|action| action.sends);
        sends.map(|send| abi::decode(&send.op).unwrap()).collect()
    }

    fn stage(&self, path: &[String]) -> Stage {
        let ask = store::standings::LinkStandings {
            paths: vec![path.to_vec()],
            page: PageRequest::first(1),
        };
        let standing = self.asks(Query::LinkStandings(ask), |reply| match reply {
            Reply::LinkStandings(standings) => standings.items.into_iter().next()?.1,
            _ => None,
        });
        standing.stage
    }

    fn called(&self, path: &[String]) -> String {
        let ask = store::labels::LinkPreviews {
            paths: vec![path.to_vec()],
            page: PageRequest::first(1),
        };
        self.asks(Query::LinkPreviews(ask), |reply| match reply {
            Reply::LinkPreviews(labels) => labels.items.into_iter().next()?.1,
            _ => None,
        })
    }
}

#[test]
fn a_proposed_time_waits_on_whoever_asked_others_and_moves_the_meeting_at_their_word() {
    let world = world();
    let event = world.makes(Make {
        people: vec![world.mina, world.jun],
        ..meeting("Tasting", "2027-02-03 15:00", "2027-02-03 16:30")
    });
    assert_eq!(event, 1);
    let path = proposed(&["2027-02-04T0900", "Asia", "Taipei"]);
    assert_eq!(world.called(&path), "Tasting → Thu 4 Feb");
    let on = On::Accounts(vec![world.mina]);
    assert_eq!(world.stage(&path), Stage::Waiting { on });
    assert!(world.offered(&path, world.jun).is_empty());
    let offered = world.offered(&path, world.mina);
    assert_eq!(offered.len(), 1);
    world.does(MINA, offered[0].clone());
    let shown = world.whole(event, None).shown;
    assert_eq!(
        (shown.starts.as_str(), shown.ends.as_str()),
        ("2027-02-04 10:00", "2027-02-04 11:30")
    );
    assert!(world.stage(&path).is_over());
    assert_eq!(world.called(&path), "Tasting → Thu 4 Feb");
    assert!(world.offered(&path, world.mina).is_empty());
}

#[test]
fn a_proposal_is_called_by_the_hour_too_where_the_day_stays_on_its_own_clock() {
    let world = world();
    world.makes(Make {
        people: vec![world.mina, world.jun],
        ..meeting("Tasting", "2027-02-03 01:00", "2027-02-03 02:30")
    });
    let called = |tail: &[&str]| world.called(&proposed(tail));
    assert_eq!(
        called(&["2027-02-03T1700", "Asia", "Seoul"]),
        "Tasting → Wed 3 Feb, 17:00 (Asia/Seoul)"
    );
    assert_eq!(
        called(&["2027-02-02T1800", "Europe", "London"]),
        "Tasting → Tue 2 Feb, 18:00 (Europe/London)"
    );
    assert_eq!(
        called(&["2027-02-03T1700", "Europe", "London"]),
        "Tasting → Wed 3 Feb"
    );
}

#[test]
fn a_proposal_for_one_time_of_many_is_called_by_the_day_it_leaves_and_the_day_it_goes_to() {
    let world = world();
    world.makes(Make {
        repeats: Some("FREQ=WEEKLY"),
        people: vec![world.mina, world.jun],
        ..meeting("Weekly", "2027-02-04 15:00", "2027-02-04 16:00")
    });
    let path = proposed(&["2027-02-05T1500", "Asia", "Seoul"]);
    assert_eq!(world.called(&path), "Weekly · Thu 4 Feb → Fri 5 Feb");
    world.does(MINA, world.offered(&path, world.mina)[0].clone());
    assert_eq!(world.called(&path), "Weekly → Fri 5 Feb");
}

#[test]
fn a_proposal_that_fits_no_such_event_or_comes_too_late_offers_nothing() {
    let world = world();
    world.makes(Make {
        people: vec![world.mina, world.jun],
        ..meeting("Tasting", "2027-02-03 15:00", "2027-02-03 16:30")
    });
    let of_a_day = proposed(&["2027-02-05"]);
    let into_the_past = proposed(&["2027-01-04T0900", "Asia", "Seoul"]);
    let nowhere = proposed(&["2027-02-04T0900", "Asia", "Atlantis"]);
    for path in [&of_a_day, &into_the_past, &nowhere] {
        let moves = world.offered(path, world.mina);
        let is_a_move = |op: &Op| matches!(op, Op::Move { .. });
        assert!(!moves.iter().any(is_a_move), "{path:?}");
    }
    let later = proposed(&["2027-02-04T0900", "Asia", "Seoul"]);
    assert_eq!(world.offered(&later, world.mina).len(), 1);
    world.does(
        MINA,
        Op::CallOff {
            event: 1,
            time: None,
        },
    );
    assert!(world.offered(&later, world.mina).is_empty());
}

#[test]
fn whole_days_are_proposed_by_their_first_day() {
    let world = world();
    let event = world.makes(Make {
        people: vec![world.mina, world.jun],
        ..meeting("Fair", "2027-02-03", "2027-02-05")
    });
    let path = proposed(&["2027-02-10"]);
    assert_eq!(world.called(&path), "Fair → Wed 10 Feb");
    world.does(MINA, world.offered(&path, world.mina)[0].clone());
    let shown = world.whole(event, None).shown;
    assert_eq!(
        (shown.starts.as_str(), shown.ends.as_str()),
        ("2027-02-10", "2027-02-12")
    );
}
