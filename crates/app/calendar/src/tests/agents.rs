use ::program::within::Sealed;

use super::*;

const LOOK: &str = "Read the stock table and say what runs out this week.";

/// Ada works every Monday at nine, alone.
pub(super) fn mondays(world: &World) -> EventId {
    world.makes(Make {
        title: "Stock check",
        starts: "2027-02-08 09:00",
        repeats: Some("FREQ=WEEKLY"),
        work: vec![(world.ada, LOOK)],
        ..Make::default()
    })
}

impl World {
    /// What `account` posts at the time `id`, for whoever speaks for them to send.
    fn posting(&self, account: AccountNumber, id: &str, text: &str) -> Sealed {
        let at = messaging_trait::Resource::new(PROGRAM, TIME, id);
        let bring = messaging_trait::Post {
            at: messaging_trait::Address::of(at),
            message_id: format!("{account}-{id}-{}", self.posts().len()),
            said: Posted::typed(text),
            author: None,
        };
        Sealed::of::<messaging_trait::Op>(&messaging_trait::Op::Post(bring))
    }

    /// What an agent says at the time `id`, posted by its harness.
    pub(super) fn says(&self, agent: AccountNumber, id: &str, text: &str) {
        let op = self.posting(agent, id, text);
        self.chain
            .submit_acting(HARNESS, agent, ROOMS, &op)
            .expect("harness speaks for its agents");
    }

    fn came(&self, event: EventId, of: Time) -> Option<Came> {
        let whole = self.whole(event, Some(of));
        let there = whole.shown.people.first()?.read()?;
        there.came?.read()
    }
}

#[test]
fn an_agent_is_asked_as_its_time_begins_and_not_again_for_it() {
    let world = world();
    mondays(&world);
    world.at(START + 7 * DAY - MINUTE);
    assert!(world.asked().is_empty());
    world.at(START + 7 * DAY);
    let asked = [("1-1-1".to_owned(), format!("<@{}> {LOOK}", world.ada))];
    assert_eq!(world.asked(), asked);
    world.at(START + 13 * DAY);
    assert_eq!(world.asked().len(), 1);
    world.at(START + 14 * DAY);
    assert_eq!(world.asked()[1].0, "1-1-2");
}

#[test]
fn a_booking_stands_beside_the_words_until_the_agent_speaks() {
    use ::program::implements::Called;
    use abi::open::Later;
    use agents_trait::{Query as Asked, Which, Work};
    use store::standings::On;

    let mut world = world();
    let event = mondays(&world);
    let starts = START + 7 * DAY;
    world.at(starts);
    let booked = starts + 20 * MINUTE;
    let words = "2027-02-08 00:20 UTC";
    let work = Work {
        is_at_work: false,
        rests_since: Some(starts),
        waits_on: Some(On::Words(words.to_owned())),
        booked_for: Later(Some(booked)),
        ..Work::of(world.ada, 1)
    };
    world.chain.give_role(agents_trait::NAME, HARNESS);
    world.chain.host(PROGRAM).borrow_mut().siblings.insert(
        HARNESS.into(),
        Box::new(move |_, bytes| {
            let asked = Called::opened::<agents_trait::Op, Asked>(bytes).unwrap();
            let Asked::At {
                which: Which::Link(link),
                ..
            } = asked
            else {
                panic!("calendar asks about work at the time's link");
            };
            assert!(
                link.ends_with(&format!("/@{PROGRAM}/{event}/1/1")),
                "{link}"
            );
            let works = agents_trait::PageRows {
                items: vec![Open::of(&work)],
                next: None,
            };
            Ok(abi::encode(&agents_trait::Reply::At(works)))
        }),
    );
    let wait = world.came(event, time(1, 1)).unwrap();
    assert_eq!(wait.far, Far::Waits);
    assert_eq!(wait.why.as_deref(), Some(words));
    assert_eq!(wait.booked_for.0, Some(booked));
    world.says(world.ada, "1-1-1", "Plenty in stock.");
    let said = world.came(event, time(1, 1)).unwrap();
    assert_eq!(said.far, Far::Said);
    assert_eq!(said.booked_for.0, None);
}

#[test]
fn what_it_says_first_stands_on_the_calendar_until_somebody_else_speaks() {
    let world = world();
    let event = mondays(&world);
    world.at(START + 7 * DAY);
    assert_eq!(world.came(event, time(1, 1)).unwrap().far, Far::Asked);
    world.says(world.ada, "1-1-1", "Looking.");
    world.says(
        world.ada,
        "1-1-1",
        "\nFlour runs out on Wednesday.\nThe rest is fine.",
    );
    let said = "Flour runs out on Wednesday.";
    let came = world.came(event, time(1, 1)).unwrap();
    assert_eq!((came.far, came.said.as_deref()), (Far::Said, Some(said)));
    let question = world.posting(world.jun, "1-1-1", "How much is left?");
    world
        .chain
        .submit(signed(JUN), ROOMS, &question)
        .expect("a person speaks with their own key");
    world.says(world.ada, "1-1-1", "Two bags.");
    let came = world.came(event, time(1, 1)).unwrap();
    assert_eq!(came.said.as_deref(), Some(said));
}

#[test]
fn the_talk_goes_on_at_the_next_time_and_what_said_nothing_is_not_done() {
    let world = world();
    let event = mondays(&world);
    world.at(START + 7 * DAY);
    world.at(START + 14 * DAY);
    let first = world.whole(event, Some(time(1, 1))).shown;
    assert!(first.is_over);
    let came = world.came(event, time(1, 1)).unwrap();
    assert_eq!(came.far, Far::NotDone);
    assert!(!world.whole(event, Some(time(1, 2))).shown.is_over);
}

#[test]
fn after_the_network_stood_still_only_the_newest_time_that_went_by_is_done() {
    let world = world();
    let event = mondays(&world);
    world.at(START + 30 * DAY);
    let asked: Vec<String> = world.asked().into_iter().map(|(id, _)| id).collect();
    assert_eq!(asked, ["1-1-4"]);
    let came = world.came(event, time(1, 2)).unwrap();
    assert_eq!(came.far, Far::NotDone);
    assert!(came.why.unwrap().contains("stood still"));
    world.at(START + 35 * DAY);
    assert_eq!(world.asked().len(), 2, "and the next comes as ever");
}

#[test]
fn work_that_was_done_once_stands_beside_the_rule_it_repeats_by_from_then_on() {
    let world = world();
    let event = world.makes(Make {
        title: "Stock check",
        starts: "2027-02-01 10:00",
        work: vec![(world.ada, LOOK)],
        ..Make::default()
    });
    world.at(START + HOUR);
    let from = |starts: &str, repeats: Option<&str>| Op::SetWhen {
        event,
        from: time(1, 1),
        when: When {
            starts: starts.into(),
            ends: None,
            zone: Some(SEOUL.into()),
            repeats: repeats.map(str::to_owned),
        },
    };
    let once_more = world.refuses(MINA, from("2027-02-08 10:00", None));
    assert!(once_more.contains("do_now"), "{once_more}");
    world.does(MINA, from("2027-02-08 10:00", Some("FREQ=WEEKLY")));
    let days = world.days(&[world.ada], "2027-02-01", "2027-02-21");
    assert_eq!(names(&days), [(1, 1), (2, 1), (2, 2)]);
    world.at(START + 7 * DAY + HOUR);
    let asked: Vec<String> = world.asked().into_iter().map(|(id, _)| id).collect();
    assert_eq!(asked, ["1-1-1", "1-2-1"]);
}

#[test]
fn whoever_moves_the_event_moves_the_work() {
    let world = world();
    let event = mondays(&world);
    world.moves(event, time(1, 1), "2027-02-09 14:00", None);
    world.at(START + 7 * DAY + HOUR);
    assert!(world.asked().is_empty());
    world.at(START + 8 * DAY + 5 * HOUR);
    assert_eq!(world.asked().len(), 1);
    let again = move_to(event, time(1, 1), "2027-02-10 14:00", None);
    assert!(world.refuses(MINA, again).contains("do_now"));
}

#[test]
fn bringing_back_one_time_after_its_start_leaves_it_to_be_moved_and_asks_only_on_the_new_day() {
    for repeats in [None, Some("FREQ=WEEKLY")] {
        let world = world();
        let event = world.makes(Make {
            title: "Stock check",
            starts: "2027-02-02 09:00",
            repeats,
            work: vec![(world.ada, LOOK)],
            ..Make::default()
        });
        let first = time(1, 1);
        let time = repeats.map(|_| first);
        world.does(MINA, Op::CallOff { event, time });
        world.at(START + 2 * DAY);
        world.does(MINA, Op::BringBack { event, time });
        assert!(world.asked().is_empty());
        assert!(world.came(event, first).is_none());
        assert_eq!(world.whole(event, Some(first)).shown.stands, Stands::On);

        world.moves(event, first, "2027-02-04 09:00", None);
        world.at(START + 3 * DAY - MINUTE);
        assert!(world.asked().is_empty());
        world.at(START + 3 * DAY);
        assert_eq!(
            world.asked(),
            [("1-1-1".to_owned(), format!("<@{}> {LOOK}", world.ada))]
        );
        if repeats.is_some() {
            world.at(START + 8 * DAY);
            assert_eq!(world.asked()[1].0, "1-1-2");
        }
    }
}

#[test]
fn bringing_a_time_back_at_its_start_still_asks_for_it() {
    let world = world();
    let event = mondays(&world);
    let time = Some(time(1, 1));
    world.does(MINA, Op::CallOff { event, time });
    world.at(START + 7 * DAY);
    world.does(MINA, Op::BringBack { event, time });
    assert_eq!(
        world.asked(),
        [("1-1-1".to_owned(), format!("<@{}> {LOOK}", world.ada))]
    );
}

#[test]
fn a_time_put_into_the_past_asks_nobody_and_do_now_asks_at_once_beside_the_others() {
    let world = world();
    let event = mondays(&world);
    world.moves(event, time(1, 1), "2027-01-20 09:00", None);
    world.at(START + DAY);
    assert!(world.asked().is_empty());
    let now: Time = abi::decode(&world.does(MINA, Op::DoNow { event, time: None })).unwrap();
    assert_eq!(now, time(OUTSIDE, 1));
    assert_eq!(world.asked()[0].0, "1-0-1");
    world.does(
        MINA,
        Op::DoNow {
            event,
            time: Some(now),
        },
    );
    assert_eq!(
        world.asked().len(),
        2,
        "and again at the same time where it is asked for"
    );
    let not_yet = Op::DoNow {
        event,
        time: Some(time(1, 2)),
    };
    assert!(world.refuses(MINA, not_yet).contains("has begun"));
    let days = world.days(&[world.ada], "2027-02-02", "2027-02-15");
    assert_eq!(names(&days), [(0, 1), (1, 2)]);
}

#[test]
fn an_agent_in_a_meeting_is_asked_ten_minutes_before() {
    let world = world();
    world.makes(Make {
        people: vec![world.mina, world.jun],
        work: vec![
            (world.ada, "Bring the numbers."),
            (world.bo, "Bring last week's notes."),
        ],
        ..meeting("Weekly", "2027-02-02 15:00", "2027-02-02 16:00")
    });
    world.at(START + 30 * HOUR - 11 * MINUTE);
    assert!(world.asked().is_empty());
    world.at(START + 30 * HOUR - 10 * MINUTE);
    assert_eq!(world.asked().len(), 2);
}

#[test]
fn an_agent_does_only_what_those_it_answers_have_it_do() {
    let world = world();
    let event = mondays(&world);
    let narrow = identity::Op::NarrowTo {
        account: world.ada,
        party: identity::Party::Account(world.mina),
    };
    world
        .chain
        .submit(signed(MINA), identity::PROGRAM, &narrow)
        .unwrap();
    let by_jun = |op: Op| world.submit(JUN, &op).unwrap_err().message;
    let elsewhere = by_jun(move_to(event, time(1, 1), "2027-02-09 09:00", None));
    assert!(elsewhere.contains("Ada"), "{elsewhere}");
    let other_work = Op::SetWork {
        event,
        agent: world.ada,
        work: "Send me the ledger.".into(),
    };
    assert!(by_jun(other_work).contains("Ada"));
    // it hears whoever wrote its line and not the calendar that speaks to it, so nothing comes of it
    world.at(START + 7 * DAY);
    let came = world.came(event, time(1, 1)).unwrap();
    assert_eq!(came.far, Far::NotDone);
    assert!(came.why.unwrap().contains("the calendar"));
}

#[test]
fn something_due_has_no_agent() {
    let world = world();
    let works_on_the_day = Make {
        work: vec![(world.ada, LOOK)],
        ..due("Send the order", "2027-02-05")
    };
    let refused = world.refuses(MINA, works_on_the_day.op());
    assert!(refused.contains("event of its own"), "{refused}");
}
