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
