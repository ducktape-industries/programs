use super::*;

impl World {
    fn due_of(&self, event: EventId) -> Due {
        let shown = self.whole(event, None).shown;
        shown.due.unwrap().read().unwrap()
    }

    /// What the screens of these things show beside each.
    fn on(&self, things: &[String]) -> Vec<calendar_trait::Days> {
        let on = calendar_trait::Query::On {
            things: things.to_vec(),
            reader: None,
        };
        let bytes = ::program::within::Sealed::of::<calendar_trait::Op>(&on).bytes();
        let said = self.chain.query_bytes(PROGRAM, &bytes).unwrap();
        let calendar_trait::Reply::On(on) = abi::decode(&said).unwrap();
        on.iter().map(|on| on.read().unwrap()).collect()
    }

    fn days_of(&self, things: &[String]) -> Vec<Vec<calendar_trait::Day>> {
        let on = self.on(things).into_iter();
        on.map(|on| on.days.iter().filter_map(Open::read).collect())
            .collect()
    }

    fn word_of(&self, event: EventId) -> Option<String> {
        match self.due_of(event).stands.read()? {
            Stage::Over { word, .. } => Some(word),
            _ => None,
        }
    }
}

fn once(event: EventId, starts: &str) -> Moved {
    Moved {
        event,
        time: time(1, 1),
        starts: starts.to_owned(),
        ends: None,
        zone: None,
    }
}

fn shifted(world: &World, to: Moved) -> Shifted {
    world.asks(Query::Shifts { to }, |reply| match reply {
        Reply::Shifts(shifted) => Some(shifted),
        _ => None,
    })
}

#[test]
fn what_an_event_holds_counts_the_room_once() {
    let world = world();
    world.job(7, "Print the menus", None);
    for (place, count) in [(link_to(8), 3), (link_to(7), 2), ("The shop".to_owned(), 2)] {
        let mut op = Make {
            with: Some(link_to(7)),
            links: vec!["https://example.org".into()],
            ..due("Menus", "2027-02-05")
        }
        .op();
        let Op::Create { place: here, .. } = &mut op else {
            unreachable!()
        };
        *here = Some(place);
        let event = abi::decode(&world.does(MINA, op)).unwrap();
        assert_eq!(world.whole(event, None).shown.holds, count);
    }
}

#[test]
fn what_is_due_is_over_with_its_thing_in_that_things_own_word() {
    let world = world();
    world.job(7, "Print the menus", None);
    let event = world.makes(Make {
        with: Some(link_to(7)),
        ..due("Menus", "2027-02-05")
    });
    let before = world.due_of(event);
    assert!(before.by_the_thing);
    assert_eq!(before.stands.read(), Some(Stage::UnderWay));
    let finish = Op::Finish {
        event,
        time: None,
        done: true,
    };
    assert!(world.refuses(MINA, finish).contains("end that one"));
    world.job(7, "Print the menus", Some("Cancelled"));
    assert_eq!(world.word_of(event).as_deref(), Some("Cancelled"));
}

#[test]
fn a_thing_of_another_network_is_linked_and_never_taken_for_the_one_here() {
    let world = world();
    world.job(7, "Print the menus", Some("Cancelled"));
    let with = Make {
        with: Some(link_across(7)),
        ..due("Menus", "2027-02-05")
    };
    assert!(world.refuses(MINA, with.op()).contains("put it in links"));
    world.makes(Make {
        links: vec![link_across(7)],
        ..due("Menus", "2027-02-05")
    });
    assert!(world.days_of(&[link_to(7)])[0].is_empty());
}

/// The screen of a thing opens the form at this address, and a link holds no step with a slash in it.
#[test]
fn a_things_screen_opens_the_form_with_that_thing_in_it() {
    let world = world();
    world.job(7, "Print the menus", None);
    let begin = world.on(&[link_to(7)]).remove(0).begin;
    let (program, path) = ducklink::parts(&begin).expect("an address");
    assert_eq!(program, PROGRAM);
    let about_it = crate::Address::New(Some(format!("@{SHOP}/7")));
    assert_eq!(crate::Address::read(&path), Some(about_it));

    let begin = world.on(&[link_across(7)]).remove(0).begin;
    let (_, path) = ducklink::parts(&begin).expect("an address");
    let empty = crate::Address::New(None);
    assert_eq!(crate::Address::read(&path), Some(empty));
}

#[test]
fn what_ends_with_no_thing_is_marked_by_hand() {
    let world = world();
    let event = world.makes(due("Send the order", "2027-02-05"));
    assert_eq!(world.word_of(event), None);
    let finish = |done: bool| Op::Finish {
        event,
        time: None,
        done,
    };
    world.does(JUN, finish(true));
    assert_eq!(world.due_of(event).marked.unwrap().by, world.jun);
    assert_eq!(world.word_of(event).as_deref(), Some("Done"));
    world.does(JUN, finish(false));
    assert_eq!(world.word_of(event), None);
    let with_an_end = Make {
        ends: Some("2027-02-06"),
        ..due("Order", "2027-02-05")
    };
    assert!(world.refuses(MINA, with_an_end.op()).contains("no end"));
}

#[test]
fn a_thing_names_the_days_it_is_due_on_and_talked_about() {
    let world = world();
    world.job(7, "Print the menus", None);
    let deadline = world.makes(Make {
        with: Some(link_to(7)),
        ..due("Menus", "2027-02-05")
    });
    world.makes(Make {
        links: vec![format!("{}/comment/3", link_to(7))],
        ..meeting("About the menus", "2027-02-03 10:00", "2027-02-03 11:00")
    });
    world.makes(Make {
        after: vec![deadline],
        ..meeting("Tasting", "2027-02-09 10:00", "2027-02-09 11:00")
    });
    let days = world.days_of(&[link_to(7), link_to(8)]);
    let titles: Vec<&str> = days[0].iter().map(|day| day.title.as_str()).collect();
    assert_eq!(titles, ["Menus", "About the menus", "Tasting"]);
    assert!(days[0][0].due.is_some() && days[0][2].comes_after);
    assert!(days[1].is_empty());
}

#[test]
fn what_begins_before_what_it_waits_for_is_over_is_early() {
    let world = world();
    let menus = world.makes(due("Menus", "2027-02-05"));
    let tasting = world.makes(Make {
        after: vec![menus],
        ..meeting("Tasting", "2027-02-05 10:00", "2027-02-05 11:00")
    });
    assert!(
        world.whole(tasting, None).shown.is_early,
        "the day isn't out"
    );
    world.moves(
        tasting,
        time(1, 1),
        "2027-02-06 10:00",
        Some("2027-02-06 11:00"),
    );
    let whole = world.whole(tasting, None);
    assert_eq!((whole.shown.is_early, whole.shown.over), (false, 0));
    assert_eq!(whole.before[0].read().unwrap().title, "Menus");
    world.moves(menus, time(1, 1), "2027-02-08", None);
    assert!(world.whole(tasting, None).shown.is_early);
    let done = Op::Finish {
        event: menus,
        time: None,
        done: true,
    };
    world.does(MINA, done);
    let shown = world.whole(tasting, None).shown;
    assert_eq!(
        (shown.is_early, shown.over),
        (false, 1),
        "done holds nothing back"
    );
}

#[test]
fn nothing_comes_after_itself_or_repeats_after_something() {
    let world = world();
    let one = world.makes(due("One", "2027-02-05"));
    let two = world.makes(Make {
        after: vec![one],
        ..due("Two", "2027-02-08")
    });
    let after = |event: EventId, after: EventId| Op::Edit {
        event,
        title: None,
        about: None,
        place: None,
        link: Vec::new(),
        unlink: Vec::new(),
        due: None,
        with: None,
        after: vec![after],
        not_after: Vec::new(),
    };
    assert!(world.refuses(MINA, after(one, two)).contains("already"));
    assert!(world.refuses(MINA, after(one, one)).contains("itself"));
    let repeats = Make {
        repeats: Some("FREQ=DAILY"),
        after: vec![one],
        ..meeting("Every day", "2027-02-08 09:00", "2027-02-08 10:00")
    };
    assert!(world.refuses(MINA, repeats.op()).contains("more than once"));
}

#[test]
fn a_day_that_moves_says_what_else_has_to_and_moves_all_of_it_or_none() {
    let world = world();
    // the menus are due on Friday the 5th, the tasting is on the Monday after and the opening on the Tuesday
    let menus = world.makes(due("Menus", "2027-02-05"));
    let tasting = world.makes(Make {
        people: vec![world.jun],
        after: vec![menus],
        ..meeting("Tasting", "2027-02-08 10:00", "2027-02-08 11:00")
    });
    let opening = world.makes(Make {
        after: vec![tasting],
        ..due("Opening", "2027-02-09")
    });
    world.makes(Make {
        people: vec![world.jun],
        ..meeting("Dentist", "2027-02-15 09:00", "2027-02-15 12:00")
    });
    assert!(shifted(&world, once(menus, "2027-02-06")).shifts.is_empty());

    let to_friday = once(menus, "2027-02-12");
    let Shifted { shifts, more } = shifted(&world, to_friday.clone());
    let shifts: Vec<Shift> = shifts.iter().filter_map(Open::read).collect();
    assert!(!more);
    let goes: Vec<(&str, &str)> = shifts
        .iter()
        .map(|shift| (shift.title.as_str(), shift.to.starts.as_str()))
        .collect();
    // over a weekend, since both were on days people work
    assert_eq!(
        goes,
        [("Opening", "2027-02-16"), ("Tasting", "2027-02-15 10:00")][..]
            .iter()
            .rev()
            .copied()
            .collect::<Vec<_>>()
    );
    assert_eq!(shifts[0].busy, [world.jun]);

    let moves = |mut moves: Vec<Moved>| {
        moves.push(to_friday.clone());
        Op::Move { moves }
    };
    let mut wrong = shifts[1].to.clone();
    wrong.starts = "2027-02-30".into();
    world.refuses(MINA, moves(vec![shifts[0].to.clone(), wrong]));
    assert_eq!(world.whole(tasting, None).shown.starts, "2027-02-08 10:00");
    world.does(
        MINA,
        moves(shifts.into_iter().map(|shift| shift.to).collect()),
    );
    assert_eq!(world.whole(opening, None).shown.starts, "2027-02-16");
    assert!(!world.whole(opening, None).shown.is_early);
}
