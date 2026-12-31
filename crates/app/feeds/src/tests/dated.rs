//! What a calendar is told of the entries with a date, and what comes of an address pasted into one.
use abi::open::Open;
use dated_trait::{Dated, Days, HasDates, List};
use jiff::ToSpan as _;
use pasted_trait::{Taken, TakesPasted};

use super::*;

const MEETINGS: &str = "webcal://example.org/ics/meetings.ics";

const CALENDAR: &str = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nX-WR-CALNAME:Team meetings\r\n\
BEGIN:VEVENT\r\nUID:weekly\r\nSUMMARY:Plan the week\r\n\
DTSTART;TZID=Pacific/Auckland:20270201T100000\r\nDTEND;TZID=Pacific/Auckland:20270201T113000\r\n\
RRULE:FREQ=WEEKLY;BYDAY=MO\r\nEXDATE;TZID=Pacific/Auckland:20270208T100000\r\nEND:VEVENT\r\n\
BEGIN:VEVENT\r\nUID:weekly\r\nRECURRENCE-ID;TZID=Pacific/Auckland:20270215T100000\r\n\
SUMMARY:Plan the week\r\nDTSTART;TZID=Pacific/Auckland:20270216T140000\r\nDURATION:PT45M\r\nEND:VEVENT\r\n\
BEGIN:VEVENT\r\nUID:camp\r\nSUMMARY:Camp\r\nDTSTART;VALUE=DATE:20270220\r\nDTEND;VALUE=DATE:20270223\r\nEND:VEVENT\r\n\
BEGIN:VEVENT\r\nUID:off\r\nSUMMARY:Called off\r\nSTATUS:CANCELLED\r\nDTSTART;VALUE=DATE:20270221\r\nEND:VEVENT\r\n\
END:VCALENDAR\r\n";

fn read(url: &str, name: &str, page: Oldest) -> World {
    let world = world();
    let follow = Op::Follow {
        name: name.into(),
        url: url.into(),
        every: 10,
        how: None,
    };
    world.submit(MINA, &follow).unwrap();
    world.web(page);
    world
}

impl World {
    fn lists_with_dates(&self) -> Vec<List> {
        let lists = Feeds::lists(&self.rows(), None, first_page()).unwrap();
        lists.items.iter().filter_map(Open::read).collect()
    }

    fn dated(&self, name: &str, from: &str, to: &str) -> Vec<Dated> {
        let days = Days {
            from: from.into(),
            to: to.into(),
        };
        let list = name.split('/').map(str::to_owned).collect();
        let page = Feeds::between(&self.rows(), list, days, Vec::new(), None, first_page());
        page.unwrap().items.iter().filter_map(Open::read).collect()
    }

    fn pasted(&self, words: &str) -> Taken {
        Feeds::takes(&self.rows(), words.into(), 1).unwrap()
    }
}

#[test]
fn each_event_of_a_calendar_is_told_as_its_source_writes_it() {
    let world = read(MEETINGS, KIT, answer(200, &[], CALENDAR));
    let lists = world.lists_with_dates();
    assert_eq!(
        (lists[0].name.as_str(), lists[0].path.join("/")),
        ("Team meetings", KIT.to_owned())
    );
    let told = world.dated(KIT, "2027-02-01", "2027-02-28");
    let at = |one: &Dated| {
        let ends = one.ends.clone().unwrap_or_default();
        format!("{} {} – {ends}", one.title, one.starts)
    };
    let mut said: Vec<String> = told.iter().map(at).collect();
    said.sort();
    assert_eq!(
        said,
        [
            "Camp 2027-02-20 – 2027-02-22",
            "Plan the week 2027-02-01 10:00 – 2027-02-01 11:30",
            "Plan the week 2027-02-16 14:00 – 2027-02-16 14:45",
        ],
        "what is called off isn't there"
    );
    let weekly = told.iter().find(|one| one.repeats.is_some()).unwrap();
    assert_eq!(weekly.zone.as_deref(), Some("Pacific/Auckland"));
    assert_eq!(
        weekly.left_out,
        ["2027-02-08 10:00", "2027-02-15 10:00"],
        "the date that was moved stands once, where it went"
    );
    let later = world.dated(KIT, "2027-03-01", "2027-03-07");
    assert_eq!(later.len(), 1, "only what repeats goes on");
}

#[test]
fn an_issue_and_a_page_of_news_have_no_date() {
    let world = read("https://example.org/releases.atom", KIT, page([1, 2]));
    assert!(world.lists_with_dates().is_empty());
}

#[test]
fn a_pasted_address_is_followed_once_and_let_go_by_whoever_followed_it() {
    let world = world();
    assert_eq!(world.pasted("next Tuesday"), Taken::No);
    let Taken::ByOp(op) = world.pasted(MEETINGS) else {
        panic!("feeds reads such an address")
    };
    let op: Op = abi::decode(&op).unwrap();
    let Op::Follow { name, url, .. } = &op else {
        panic!("it follows it")
    };
    assert_eq!(
        (name.as_str(), url.as_str()),
        (
            "calendars/example.org/meetings",
            "https://example.org/ics/meetings.ics"
        )
    );
    world.submit(MINA, &op).unwrap();
    let Taken::Here { path, silent, .. } = world.pasted(MEETINGS) else {
        panic!("it is here")
    };
    assert_eq!(path.join("/"), "calendars/example.org/meetings");
    assert!(silent.is_some(), "nothing was read yet");
    world.web(answer(200, &[], CALENDAR));
    let Taken::Here { silent, .. } = world.pasted(MEETINGS) else {
        panic!("it is here")
    };
    assert_eq!(silent, None);
}

/// A match a day from 1 February 2027 on, more than are kept whole, but for those left out.
fn season(left_out: &[i64]) -> String {
    let first = jiff::civil::date(2027, 2, 1);
    let days = (0..600).filter(|n| !left_out.contains(n));
    let matches = days.map(|n| {
        let day = first.saturating_add(n.days()).strftime("%Y%m%d");
        format!(
            "BEGIN:VEVENT\r\nUID:match-{n}\r\nSUMMARY:Match {n}\r\nDTSTART;VALUE=DATE:{day}\r\nEND:VEVENT\r\n"
        )
    });
    let matches: String = matches.collect();
    format!("BEGIN:VCALENDAR\r\n{matches}END:VCALENDAR\r\n")
}

#[test]
fn a_calendar_of_more_events_than_are_kept_whole_stands_on_its_days_whole() {
    let world = read(MEETINGS, KIT, answer(200, &[], season(&[])));
    let there = || -> Vec<String> {
        let there = world.dated(KIT, "2027-02-01", "2027-02-03");
        there.into_iter().map(|one| one.title).collect()
    };
    assert_eq!(world.entry(1), None, "the words of the first went");
    assert_eq!(there(), ["Match 0", "Match 1", "Match 2"]);
    world.hears(&format!("/{KIT}"));
    world.minutes_later(10);
    world.web(answer(200, &[], season(&[1])));
    assert_eq!(there(), ["Match 0", "Match 2"]);
    let (_, said) = world.last_heard();
    let told = format!("Match 1: {REMOVED}, was at 2027-02-02");
    assert!(said.contains(&told), "{said}");
    world.minutes_later(10);
    let undated = season(&[1]).replace("DTSTART;VALUE=DATE:20270203\r\n", "");
    world.web(answer(200, &[], undated));
    assert_eq!(there(), ["Match 0"]);
}

#[test]
fn what_was_kept_before_is_filed_under_its_days() {
    let world = read(MEETINGS, KIT, answer(200, &[], CALENDAR));
    let host = MockHost::default();
    let run = || host.exec(MockHost::env(PROGRAM));
    for (at, entry) in state::ENTRIES.all(&world.rows()).unwrap() {
        state::ENTRIES.put(&run(), &at, &entry);
    }
    for (at, stood) in state::STANDS.all(&world.rows()).unwrap() {
        state::STANDS.put(&run(), &at, &stood);
    }
    moves::walked(run, crate::upgrade::MOVES);
    let filed = |ctx: &ExecCtx| {
        let days = state::DAYS.all(ctx).unwrap();
        let mut filed: Vec<(u64, String)> = { days.into_iter() }
            .map(|((_, _, n), first)| (n, first))
            .collect();
        filed.sort();
        filed
    };
    assert_eq!(filed(&run()).len(), 4);
    assert_eq!(filed(&run()), filed(&world.rows()));
    assert_eq!(state::DATED.all(&run()).unwrap().len(), 1);
}
