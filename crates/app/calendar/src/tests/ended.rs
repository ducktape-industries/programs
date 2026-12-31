//! What is told once a time of an event is over: whoever listens there, and whoever would wait for it; and
//! what an event is after its rule was changed, it was called off as a whole and brought back.
use store::Item as One;
use store::ends::{LinkEnds, WaitEnd};
use subscriber_trait::{Announcement, Subscriber};

use super::agents::mondays;
use super::*;

const HEARD: One<Vec<(String, String)>> = One::new("heard");

/// A program that listens where it is told to, and keeps what it hears.
pub(super) struct Ear;

impl Program for Ear {
    const NAME: &'static str = "acme/ear";
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Ear: subscriber_trait));
    type Op = String;
    type Query = ();
    type Reply = ();

    fn execute(ctx: &ExecCtx, address: String) -> Result<(), Error> {
        subscriptions_trait::subscribe(ctx, address, subscriptions_trait::Hears::All).map(drop)
    }

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

impl Subscriber for Ear {
    fn heard(ctx: &ExecCtx, activity: Announcement) -> Result<(), Error> {
        let mut heard = HEARD.get(ctx)?.unwrap_or_default();
        heard.push((activity.kind, activity.text));
        HEARD.put(ctx, &heard);
        Ok(())
    }
}

impl World {
    /// Has somebody hear what happens at an event or at one time of it, or in the whole calendar.
    fn listens(&self, tail: &str) {
        let address = format!("@{PROGRAM}{tail}");
        self.chain
            .submit(signed(MINA), Ear::NAME, &address)
            .unwrap();
    }

    /// What was heard, by the kind of each and what it says, once all that was sent has come.
    fn heard(&self) -> Vec<(String, String)> {
        self.at(self.now());
        let host = self.chain.host(Ear::NAME);
        let ctx = host.query(MockHost::env(Ear::NAME));
        HEARD.get(&ctx).unwrap().unwrap_or_default()
    }

    /// What ends a wait at each of these links.
    fn ends(&self, tail: &[&str]) -> Option<WaitEnd> {
        let asked = Query::LinkEnds(LinkEnds {
            paths: vec![tail.iter().map(|step| (*step).to_owned()).collect()],
            page: PageRequest::first(10),
        });
        self.asks(asked, |reply| match reply {
            Reply::LinkEnds(ends) => {
                let end = ends.items.into_iter().next()?.1;
                Some(end.map(|end| end.read().unwrap()))
            }
            _ => None,
        })
    }
}

fn hears(kind: &str, text: &str) -> (String, String) {
    (kind.to_owned(), text.to_owned())
}

fn over(title: &str) -> (String, String) {
    hears(announced::OVER, &format!("Over: {title}"))
}

fn thursdays(world: &World, repeats: &'static str) -> EventId {
    world.makes(Make {
        repeats: Some(repeats),
        people: vec![world.mina, world.jun],
        ..meeting("Weekly", "2027-02-04 15:00", "2027-02-04 16:00")
    })
}

/// Every day from the third Thursday on, for two days.
fn daily_from_the_third(event: EventId) -> Op {
    Op::SetWhen {
        event,
        from: time(1, 3),
        when: When {
            starts: "2027-02-18 09:00".into(),
            ends: Some("2027-02-18 09:30".into()),
            zone: Some(SEOUL.into()),
            repeats: Some("FREQ=DAILY;COUNT=2".into()),
        },
    }
}

#[test]
fn a_meeting_is_over_with_its_end_for_who_listens_at_it_or_at_its_event() {
    for tail in ["/1/1/1", "/1"] {
        let world = world();
        let event = world.makes(Make {
            people: vec![world.jun],
            ..meeting("Tasting", "2027-02-01 10:00", "2027-02-01 11:00")
        });
        assert_eq!(event, 1);
        world.at(world.now());
        world.listens(tail);
        world.at(START + 2 * HOUR - MINUTE);
        assert_eq!(world.heard(), []);
        assert_eq!(world.ends(&["1"]), Some(WaitEnd::Comes));
        world.at(START + 2 * HOUR);
        assert_eq!(world.heard(), [over("Tasting")], "{tail}");
        world.at(START + 2 * DAY);
        assert_eq!(world.heard().len(), 1, "{tail}");
        let ended = world.ends(&["1", "1", "1"]);
        assert!(matches!(ended, Some(WaitEnd::Came { text }) if text.contains("is over")));
    }
}

#[test]
fn whoever_hears_the_whole_calendar_has_no_line_as_each_meeting_ends() {
    let world = world();
    world.listens("");
    world.makes(meeting("Tasting", "2027-02-01 10:00", "2027-02-01 11:00"));
    world.at(START + DAY);
    let kinds: Vec<String> = world.heard().into_iter().map(|(kind, _)| kind).collect();
    assert_eq!(kinds, [announced::MADE]);
}

#[test]
fn an_agents_work_is_over_once_it_said_something_or_as_its_next_time_comes() {
    let world = world();
    mondays(&world);
    world.listens("/1/1/1");
    world.listens("/1/1/2");
    world.at(START + 7 * DAY);
    assert_eq!(world.heard(), [], "it was only asked");
    assert_eq!(world.ends(&["1", "1", "1"]), Some(WaitEnd::Comes));
    world.says(world.ada, "1-1-1", "Flour runs out on Wednesday.");
    assert_eq!(world.heard(), [over("Stock check")]);
    world.at(START + 14 * DAY);
    assert_eq!(world.heard().len(), 1, "once for each time");
    world.at(START + 20 * DAY);
    assert_eq!(world.heard().len(), 1, "nothing came of the second yet");
    world.at(START + 21 * DAY);
    assert_eq!(world.heard(), [over("Stock check"), over("Stock check")]);
}

#[test]
fn whoever_listens_at_a_time_hears_that_it_takes_place_no_more() {
    let gone = hears(announced::OVER, "No longer takes place then: Weekly");
    for changes in [true, false] {
        let world = world();
        let event = thursdays(&world, "FREQ=WEEKLY");
        world.listens("/1/1/3");
        world.does(
            MINA,
            match changes {
                true => daily_from_the_third(event),
                false => Op::CallOff { event, time: None },
            },
        );
        assert_eq!(world.heard(), std::slice::from_ref(&gone), "{changes}");
        let ended = world.ends(&["1", "1", "3"]);
        assert!(matches!(ended, Some(WaitEnd::Came { text }) if text.contains("no more")));
    }
}

#[test]
fn something_due_is_over_as_its_thing_is() {
    let world = world();
    world.job(7, "Print the menus", None);
    world.makes(Make {
        with: Some(link_to(7)),
        ..due("Menus", "2027-02-05")
    });
    world.listens("/1/1/1");
    world.at(START + 6 * DAY);
    assert_eq!(world.heard(), [], "its day alone ends nothing");
    world.job(7, "Print the menus", Some("Printed"));
    assert_eq!(world.heard(), [over("Menus")]);
}

#[test]
fn what_goes_on_without_an_end_has_none_to_wait_for_and_each_time_of_it_has() {
    let world = world();
    thursdays(&world, "FREQ=WEEKLY");
    assert_eq!(world.ends(&["1"]), None);
    assert_eq!(world.ends(&["1", "1", "1"]), Some(WaitEnd::Comes));
    let proposed = ["1", "1", "1", "to", "2027-02-05T1500", "Asia", "Seoul"];
    assert_eq!(world.ends(&proposed), None);
    let event = world.makes(Make {
        repeats: Some("FREQ=MONTHLY;COUNT=2"),
        ..due("Pay the rent", "2027-02-05")
    });
    let finish = |n: u32| Op::Finish {
        event,
        time: Some(time(1, n)),
        done: true,
    };
    world.does(MINA, finish(1));
    assert_eq!(world.ends(&["2"]), Some(WaitEnd::Comes));
    world.does(MINA, finish(2));
    assert!(matches!(world.ends(&["2"]), Some(WaitEnd::Came { .. })));
}

#[test]
fn an_event_called_off_before_it_ever_began_opens_and_brought_back_asks_for_nothing_missed() {
    let world = world();
    let event = mondays(&world);
    world.at(START + DAY);
    world.does(MINA, Op::CallOff { event, time: None });
    let off = world.whole(event, None);
    assert!(off.event.off.is_some());
    assert_eq!(off.shown.stands, Stands::NoLonger);
    assert_eq!(
        world.lines(&[world.ada], "2027-02-01", "2027-02-28").len(),
        0
    );
    world.at(START + 10 * DAY);
    world.does(MINA, Op::BringBack { event, time: None });
    assert_eq!(world.whole(event, None).shown.stands, Stands::On);
    world.at(START + 14 * DAY);
    let asked: Vec<String> = world.asked().into_iter().map(|(id, _)| id).collect();
    assert_eq!(
        asked,
        ["1-1-2"],
        "nobody is asked for the Monday it was off"
    );
}

#[test]
fn a_time_that_a_changed_rule_no_longer_has_still_opens_by_its_name() {
    let world = world();
    let event = thursdays(&world, "FREQ=WEEKLY");
    world.does(MINA, daily_from_the_third(event));
    let gone = world.whole(event, Some(time(1, 3)));
    assert_eq!(gone.shown.stands, Stands::NoLonger);
    assert_eq!(gone.shown.starts, "2027-02-18 15:00");
    assert_eq!(gone.goes_on, None);
    let stands = |rule: u32, n: u32| world.whole(event, Some(time(rule, n))).goes_on;
    let repeats = |when: Option<When>| when.unwrap().repeats.unwrap();
    assert_eq!(repeats(stands(2, 2)), "FREQ=DAILY;COUNT=1");
    assert!(repeats(stands(1, 1)).starts_with("FREQ=WEEKLY"));
}

#[test]
fn setting_the_rule_again_returns_a_moved_time_to_it_and_leaves_the_rest_in_place() {
    let world = world();
    let event = thursdays(&world, "FREQ=WEEKLY;COUNT=4");
    let from = time(1, 3);
    let dates = || world.lines(&[world.jun], "2027-02-01", "2027-03-31");
    let before = dates();
    assert_eq!(before.len(), 4);
    world.moves(event, from, "2027-02-19 10:00", Some("2027-02-19 11:00"));
    assert_eq!(dates()[2], "Weekly 2027-02-19 10:00");
    let goes_on = world.whole(event, Some(from)).goes_on.unwrap();
    let by_its_rule = When {
        starts: "2027-02-18 15:00".into(),
        ends: Some("2027-02-18 16:00".into()),
        zone: Some(SEOUL.into()),
        repeats: Some("FREQ=WEEKLY;COUNT=2".into()),
    };
    assert_eq!(goes_on, by_its_rule);
    world.does(
        MINA,
        Op::SetWhen {
            event,
            from,
            when: goes_on,
        },
    );
    assert_eq!(dates(), before);
}

#[test]
fn an_answer_given_from_one_times_link_is_for_that_time_alone() {
    let world = world();
    let event = thursdays(&world, "FREQ=WEEKLY");
    let answers = |tail: &[&str]| {
        let asked = Query::LinkActions {
            path: tail.iter().map(|step| (*step).to_owned()).collect(),
            reader: world.jun,
        };
        let actions = world.asks(asked, |reply| match reply {
            Reply::LinkActions(actions) => Some(actions),
            _ => None,
        });
        abi::decode::<Op>(&actions[0].sends[0].op).unwrap()
    };
    let yes = |time: Option<Time>| Op::Answer {
        event,
        time,
        answer: Answer::Yes,
    };
    assert_eq!(answers(&["1", "1", "2"]), yes(Some(time(1, 2))));
    assert_eq!(answers(&["1"]), yes(None));
}
