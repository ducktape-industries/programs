//! What a service holds beside news: issues that close, events that move, and the way from the address
//! people know to the page that is read.
use super::*;

const ISSUES: &str = "https://github.com/acme/shop-kit/issues";
const CALENDAR: &str = "webcal://example.org/meetings.ics";

fn followed(url: &str) -> World {
    let world = world();
    world.hears("/library-releases");
    let follow = Op::Follow {
        name: KIT.into(),
        url: url.into(),
        every: 10,
        how: None,
    };
    world.submit(MINA, &follow).unwrap();
    world
}

fn issue(n: u64, title: &str, state: &str, made: &str) -> String {
    format!(
        r#"{{"number": {n}, "title": "{title}", "html_url": "https://github.com/acme/shop-kit/issues/{n}",
            "user": {{"login": "mina"}}, "body": null, "created_at": "{made}", "state": "{state}"}}"#
    )
}

fn issues(issues: &[String]) -> Oldest {
    let pull = r#"{"number": 90, "title": "Mend it", "state": "open", "pull_request": {}}"#;
    let issues = issues.iter().map(String::as_str).chain([pull]);
    let issues = issues.collect::<Vec<_>>().join(",");
    answer(200, &[], format!("[{issues}]"))
}

fn event(uid: &str, lines: &str) -> String {
    format!("BEGIN:VEVENT\r\nUID:{uid}\r\nDTSTAMP:20270101T000000Z\r\n{lines}\r\nEND:VEVENT\r\n")
}

fn calendar(events: &[String]) -> Oldest {
    let events = events.concat();
    let calendar = format!("BEGIN:VCALENDAR\r\nVERSION:2.0\r\n{events}END:VCALENDAR\r\n");
    answer(200, &[], calendar)
}

impl World {
    /// A page of what is still to come, each by its title, and where the next goes on.
    fn ahead(&self, page: PageRequest) -> (Vec<String>, Option<Vec<u8>>) {
        let name = KIT.into();
        let Reply::Headlines(page) = self.ask(&Query::Ahead { name, page }) else {
            panic!("Ahead answers headlines");
        };
        let heads = page
            .items
            .into_iter()
            .map(|head| head.read().unwrap().title);
        (heads.collect(), page.next)
    }

    fn latest(&self) -> Vec<u64> {
        let latest = Query::Latest {
            name: KIT.into(),
            page: first_page(),
        };
        let latest = self.headlines(&latest).into_iter();
        latest.map(|(n, _)| n).collect()
    }
}

#[test]
fn a_repositorys_issues_are_read_by_the_address_people_know() {
    let world = followed(ISSUES);
    let target = &world.asked()[0].target;
    assert!(
        target.starts_with("https://api.github.com/repos/acme/shop-kit/issues?"),
        "{target}"
    );
    let (old, new) = ("2026-01-05T00:00:00Z", "2027-01-15T07:55:00Z");
    let crash = |state: &str| issue(7, "It crashes", state, old);
    world.web(issues(&[crash("open")]));
    let kit = world.kit();
    assert_eq!(
        (kit.url.as_str(), kit.newest, kit.sample.0),
        (ISSUES, Some(1), false)
    );
    assert_eq!(kit.found.0.unwrap().at, *target);
    assert_eq!(world.stands(1).state, "open");
    assert_eq!(world.ends_at(1), Some(WaitEnd::Comes));

    world.minutes_later(10);
    world.web(issues(&[
        issue(8, "It is slow", "open", new),
        crash("closed"),
        issue(3, "An old one somebody wrote below", "open", old),
    ]));
    let told = [
        (CAME.to_owned(), format!("New at {KIT}: It is slow")),
        (
            MOVED.to_owned(),
            format!("Moved at {KIT}: It crashes: closed, was open"),
        ),
    ];
    assert_eq!(
        world.heard(),
        told,
        "the pull request and the old issue are no news"
    );
    let kit = world.kit();
    assert_eq!((kit.came, kit.moved.0, kit.newest), (1, 1, Some(3)));
    let stands = world.stands(1);
    assert_eq!((stands.over, stands.moved), (true, Some(world.now())));
    let text = "It crashes".to_owned();
    assert_eq!(world.ends_at(1), Some(WaitEnd::Came { text }));
    assert_eq!(world.latest(), [3, 2, 1]);

    world.minutes_later(10);
    world.web(issues(&[
        crash("open"),
        issue(8, "It is slow", "open", new),
    ]));
    assert_eq!(world.latest(), [1, 3, 2], "what moved last is first");
    assert_eq!(world.entries()[0].0, 3, "a number stays with its entry");
    assert_eq!(
        world.last_heard().1,
        format!("Moved at {KIT}: It crashes: open, was closed")
    );
}

#[test]
fn a_page_in_which_a_part_stands_nowhere_any_more_is_not_read() {
    let world = followed(ISSUES);
    world.web(issues(&[issue(
        7,
        "It crashes",
        "open",
        "2026-01-05T00:00:00Z",
    )]));
    world.minutes_later(10);
    let without = r#"[{"number": 7, "title": "It crashes", "created_at": "2026-01-05T00:00:00Z"}]"#;
    world.web(answer(200, &[], without));
    let said = "no item has its state at `{/state}`".to_owned();
    assert_eq!(world.kit().trouble.unwrap().why, Why::NoFeed { said });
    assert_eq!(world.stands(1).state, "open");
    world.minutes_later(10);
    world.web(answer(200, &[], "[]"));
    assert_eq!(world.kit().trouble, None, "an empty list lacks nothing");
}

#[test]
fn one_issue_alone_is_a_list_of_one() {
    let world = followed("https://github.com/acme/shop-kit/issues/7");
    let target = "https://api.github.com/repos/acme/shop-kit/issues/7";
    assert_eq!(world.asked()[0].target, target);
    let old = "2026-01-05T00:00:00Z";
    world.web(answer(200, &[], issue(7, "It crashes", "open", old)));
    world.minutes_later(10);
    world.web(answer(
        200,
        &[],
        issue(7, "It crashes at once", "closed", old),
    ));
    let said = "It crashes at once: it was called It crashes, closed, was open";
    assert_eq!(world.last_heard().1, format!("Moved at {KIT}: {said}"));
    assert_eq!(world.kit().overflowed, None);
}

#[test]
fn an_issue_outlasts_the_many_that_came_after_it_until_it_closes() {
    let world = followed(ISSUES);
    let (old, new) = ("2026-01-05T00:00:00Z", "2027-01-15T07:55:00Z");
    world.web(issues(&[issue(7, "It crashes", "open", old)]));
    let came = world.entry(1).unwrap().head.came;
    let many = |from: u64| {
        let many = (from..from + 300).map(|n| issue(n, "Another", "open", new));
        issues(&many.collect::<Vec<_>>())
    };
    for from in [1_000, 2_000] {
        world.minutes_later(10);
        world.web(many(from));
    }
    let kept = state::ENTRIES.all(&world.rows()).unwrap().len() as u64;
    assert_eq!((kept, world.entry(1)), (ENTRIES_KEPT, None));

    world.minutes_later(10);
    world.web(issues(&[issue(7, "It crashes", "closed", old)]));
    let told = format!("Moved at {KIT}: It crashes: closed, was open");
    assert_eq!(world.last_heard().1, told);
    let head = world.entry(1).unwrap().head;
    assert_eq!((head.came, world.latest()[0]), (came, 1));
    let kept = state::ENTRIES.all(&world.rows()).unwrap().len() as u64;
    assert_eq!(kept, ENTRIES_KEPT);
}

#[test]
fn what_waits_at_an_issue_hears_that_it_is_over_or_heard_of_no_more() {
    let world = followed(ISSUES);
    let old = "2026-01-05T00:00:00Z";
    let page = |first: &str, state: &str| {
        let two = [issue(8, "Slow", "open", old), issue(7, first, state, old)];
        world.web(issues(&two));
    };
    page("It crashes", "open");
    let last = || -> (String, bool) {
        let heard: Vec<Announcement> = world.chain.query(ROOM, &()).unwrap();
        let last = heard.last().unwrap();
        assert_eq!(last.settles, last.closed);
        (last.text.clone(), last.settles)
    };
    for (title, state, ends) in [("It hangs", "open", false), ("It hangs", "closed", true)] {
        world.minutes_later(10);
        page(title, state);
        assert_eq!(last().1, ends, "{title}, {state}");
    }
    let no_more = |n: u64| {
        (
            ENDED.to_owned(),
            format!("Nothing more is heard of entry {n} of {KIT}"),
        )
    };
    let elsewhere = Op::Change {
        name: KIT.into(),
        url: Some("https://github.com/acme/shop/issues".into()),
        every: None,
        how: None,
    };
    for n in [1, 2] {
        world.hears(&format!("/{KIT}/{n}"));
    }
    world.submit(MINA, &elsewhere).unwrap();
    world.settles();
    assert_eq!(world.last_heard(), no_more(2), "the first was over before");
    assert_eq!(world.entry(2), None);
    page("It crashes", "open");
    assert_eq!(world.latest(), [4, 3]);
    assert_eq!(
        world.last_heard(),
        no_more(2),
        "what stands there is no news"
    );

    let heard = world.heard().len();
    world.submit(MINA, &unfollow(KIT)).unwrap();
    world.settles();
    let ended = (ENDED.to_owned(), format!("{KIT} is followed no more"));
    assert_eq!(world.heard()[heard..], [ended], "nobody waits at 3 or 4");
}

#[test]
fn an_event_is_told_as_it_moves_and_as_it_is_taken_away() {
    let world = followed(CALENDAR);
    assert_eq!(world.asked()[0].target, "https://example.org/meetings.ics");
    let talk = |begins: &str| {
        event(
            "talk",
            &format!(
                "SUMMARY:Talk\\, then tea\r\nLOCATION:Hall 2\r\nDTSTART;TZID=\"Pacific/Auckland\":{begins}"
            ),
        )
    };
    let weekly = |left_out: &str| {
        let rule = "SUMMARY:Stand-up\r\nDTSTART:20260105T210000Z\r\nRRULE:FREQ=WEEKLY";
        event("weekly", &format!("{rule}{left_out}"))
    };
    let past = event("past", "SUMMARY:Last year\r\nDTSTART;VALUE=DATE:20260301");
    let dinner = event("dinner", "SUMMARY:Dinner\r\nDTSTART:20270201T060000Z");
    let all = [talk("20270204T180000"), weekly(""), past, dinner];
    world.web(calendar(&all));
    let titles: Vec<String> = world
        .entries()
        .into_iter()
        .map(|(_, title)| title)
        .collect();
    assert_eq!(
        titles,
        ["Stand-up", "Talk, then tea", "Dinner", "Last year"]
    );
    assert_eq!(world.entry(3).unwrap().text, "Hall 2");
    assert_eq!(world.stands(1).at.unwrap().to_string(), "2026-03-01");
    let text = "Talk, then tea".to_owned();
    let has_come = Some(WaitEnd::Came { text });
    assert_eq!(world.ends_at(3), has_come, "a date alone ends no wait");
    let (first, next) = world.ahead(PageRequest::first(1));
    let (rest, _) = world.ahead(PageRequest::resume(next, 9));
    assert_eq!(first, ["Dinner"]);
    assert_eq!(rest, ["Talk, then tea", "Stand-up"], "what repeats is last");

    world.minutes_later(10);
    let skips = "\r\nEXDATE:20270118T210000Z";
    world.web(calendar(&[talk("20270205T180000"), weekly(skips)]));
    let mut heard: Vec<String> = world.heard().into_iter().map(|(_, text)| text).collect();
    let moved = "2027-02-05 18:00 Pacific/Auckland, was at 2027-02-04 18:00 Pacific/Auckland";
    let mut told = [
        format!("Moved at {KIT}: Talk, then tea: at {moved}"),
        format!("Moved at {KIT}: Stand-up: not on 2027-01-18 21:00"),
        format!("Moved at {KIT}: Dinner: removed, was at 2027-02-01 06:00 UTC"),
    ];
    heard.sort();
    told.sort();
    assert_eq!(heard, told, "what is over leaves a calendar unsaid");
    assert_eq!((world.stands(2).over, world.stands(1).over), (true, false));
    let (ahead, _) = world.ahead(first_page());
    assert_eq!(ahead, ["Talk, then tea", "Stand-up"]);

    world.minutes_later(10);
    world.web(answer(
        200,
        &[],
        "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:talk",
    ));
    let said = "a calendar that breaks off before its end".to_owned();
    assert_eq!(world.kit().trouble.unwrap().why, Why::NoFeed { said });
}

#[test]
fn an_event_whose_date_is_over_leaves_unsaid_but_to_whoever_waits_at_it() {
    let world = followed(CALENDAR);
    let three_times = "SUMMARY:Course\r\nDTSTART:20261201T090000Z\r\nRRULE:FREQ=DAILY;COUNT=3";
    let maybe = "SUMMARY:Dinner\r\nDTSTART:20270101T060000Z\r\nSTATUS:TENTATIVE";
    world.web(calendar(&[
        event("course", three_times),
        event("dinner", maybe),
    ]));
    world.hears(&format!("/{KIT}/2"));
    assert_eq!(world.ends_at(2), Some(WaitEnd::Comes));
    for _ in 0..2 {
        world.minutes_later(10);
        world.web(calendar(&[]));
    }
    let no_more = format!("Nothing more is heard of entry 2 of {KIT}");
    assert_eq!(world.heard(), [(ENDED.to_owned(), no_more)]);
    let text = "Dinner".to_owned();
    assert_eq!(world.ends_at(2), Some(WaitEnd::Came { text }));
}

#[test]
fn how_an_entry_stands_is_kept_no_longer_than_somebody_reads() {
    let world = followed(CALENDAR);
    let long = "x".repeat(50_000);
    let dates = (0..300).rev().map(|minute| {
        let (hour, minute) = (minute / 60, minute % 60);
        format!("20270101T{hour:02}{minute:02}00Z")
    });
    let dates = dates.collect::<Vec<_>>().join(",");
    let begins = format!("SUMMARY:Talk\r\nSTATUS:{long}\r\nDTSTART;TZID={long}:20270204T180000");
    let repeats = format!("RRULE:FREQ=WEEKLY;BYDAY={long}\r\nEXDATE:{dates}");
    world.web(calendar(&[event(
        "talk",
        &format!("{begins}\r\n{repeats}"),
    )]));
    let stands = world.stands(1);
    let at = stands.at.unwrap();
    let letters = [&stands.state, &at.zone, &at.repeats].map(|said| said.chars().count());
    assert_eq!(letters, [101, 101, 1_501]);
    let (first, last) = (at.left_out.first(), at.left_out.last());
    assert_eq!(at.left_out.len(), 100);
    assert_eq!(first.unwrap(), "2027-01-01 03:20");
    assert_eq!(last.unwrap(), "2027-01-01 04:59");
}

#[test]
fn a_web_page_that_comes_in_place_of_a_calendar_leads_nowhere() {
    let world = followed(CALENDAR);
    let dinner = |state: &str| {
        let dinner = format!("SUMMARY:Dinner\r\nDTSTART:20270201T060000Z\r\nSTATUS:{state}");
        calendar(&[event("dinner", &dinner)])
    };
    world.web(dinner("TENTATIVE"));
    world.minutes_later(10);
    let home = "<html><link rel=alternate type=application/rss+xml href=/blog.rss></html>";
    world.web(answer(200, &[], home));
    assert_eq!(world.asked(), []);
    let said = "a web page. The feed it names is at /blog.rss: where that is the one meant, change takes its address".to_owned();
    assert_eq!(world.kit().trouble.unwrap().why, Why::NoFeed { said });
    world.minutes_later(10);
    assert_eq!(world.asked()[0].target, "https://example.org/meetings.ics");
    world.web(dinner("CANCELLED"));
    let told = format!("Moved at {KIT}: Dinner: cancelled, was tentative");
    assert_eq!(world.last_heard().1, told);
}

#[test]
fn many_that_move_at_once_are_told_at_once_but_one_that_is_heard_for_itself() {
    let world = followed(CALENDAR);
    let all = |hour: u64| {
        let one = |n| {
            event(
                &format!("{n}"),
                &format!("SUMMARY:{n}\r\nDTSTART:202702{n:02}T{hour:02}0000Z"),
            )
        };
        calendar(&(10..17).map(one).collect::<Vec<_>>())
    };
    world.web(all(5));
    world.minutes_later(10);
    world.web(all(6));
    let heard = world.heard();
    assert_eq!(heard.len(), 1, "{heard:?}");
    let all_of_them = format!("7 moved at {KIT}: ");
    assert!(heard[0].1.starts_with(&all_of_them), "{heard:?}");

    world.minutes_later(10);
    world.hears(&format!("/{KIT}/1"));
    world.web(all(7));
    let entries = world.entries();
    let (_, title) = entries.iter().find(|(n, _)| *n == 1).unwrap();
    let heard = world.heard();
    let begins = |with: String| {
        let told = heard.iter().skip(1);
        told.filter(|(_, text)| text.starts_with(&with)).count()
    };
    let own = begins(format!("Moved at {KIT}: {title}: "));
    let rest = begins(format!("6 moved at {KIT}: "));
    assert_eq!((heard.len(), own, rest), (3, 1, 1), "{heard:?}");
    assert_eq!(world.kit().moved.0, 14);
}

#[test]
fn a_web_page_leads_to_the_feed_it_names_once() {
    let world = followed("https://example.org/blog/");
    let page_of = |at: &str| {
        let feed = format!("<link rel=\"alternate\" type=\"application/atom+xml\" href=\"{at}\">");
        let end = " ".repeat(PAGE_AT_MOST);
        answer(
            200,
            &[("etag", "\"of the web page\"")],
            format!("<!DOCTYPE html><html>{feed}{end}"),
        )
    };
    world.web(page_of("feed.atom"));
    let asked = world.asked().remove(0);
    assert_eq!(asked.target, "https://example.org/blog/feed.atom");
    assert!(
        !asked
            .headers
            .iter()
            .any(|(name, _)| name == "if-none-match")
    );
    world.web(page([1]));
    let kit = world.kit();
    assert_eq!((kit.newest, kit.trouble), (Some(1), None));
    world.minutes_later(10);
    assert_eq!(
        world.asked()[0].target,
        asked.target,
        "the web page is asked for once"
    );

    world.web(answer(410, &[], ""));
    world.submit(MINA, &look_again(KIT)).unwrap();
    assert_eq!(world.asked()[0].target, "https://example.org/blog/");
    world.web(page_of("/new.atom"));
    world.web(page([2, 1]));
    assert_eq!(
        world.kit().found.0.unwrap().at,
        "https://example.org/new.atom"
    );
}

#[test]
fn a_status_page_leads_to_its_incidents() {
    let world = followed("https://status.example.org");
    let named = "<html><link rel=alternate type=application/atom+xml href=/history.atom>";
    world.web(answer(200, &[], named));
    let incidents = "https://status.example.org/api/v2/incidents.json";
    assert_eq!(world.asked()[0].target, incidents);
    let incident = |state: &str| {
        let incident = format!(
            r#"{{"incidents": [{{"id": "a1", "name": "Slow", "status": "{state}", "created_at": "2027-01-15T07:00:00Z", "incident_updates": []}}]}}"#
        );
        answer(200, &[], incident)
    };
    world.web(incident("monitoring"));
    world.minutes_later(10);
    world.web(incident("resolved"));
    assert_eq!(
        world.last_heard().1,
        format!("Moved at {KIT}: Slow: resolved, was monitoring")
    );
    assert!(world.stands(1).over);
}

#[test]
fn a_status_page_without_a_list_of_incidents_is_read_as_the_feed_it_has() {
    let history = "https://status.example.org/history.atom";
    let web_page = "<!DOCTYPE html><html><body>Not here</body></html>";
    for lacks_it in [answer(404, &[], ""), answer(200, &[], web_page)] {
        let world = followed(history);
        let incidents = "https://status.example.org/api/v2/incidents.json";
        assert_eq!(world.asked()[0].target, incidents);
        world.web(lacks_it);
        assert_eq!(world.asked()[0].target, history);
        world.web(page([1]));
        let kit = world.kit();
        assert_eq!((kit.newest, kit.trouble), (Some(1), None));
        world.minutes_later(10);
        assert_eq!(world.asked()[0].target, history);
    }
}

#[test]
fn a_repository_whose_releases_are_too_long_for_its_feed_is_read_a_few_at_a_time() {
    let world = followed("https://github.com/acme/shop-kit");
    let feed = "https://github.com/acme/shop-kit/releases.atom";
    let too_long = || answer(200, &[], format!("<feed>{}", " ".repeat(PAGE_AT_MOST)));
    assert_eq!(world.asked()[0].target, feed);
    world.web(page([1]));
    world.minutes_later(10);
    world.web(too_long());
    assert_eq!(world.kit().trouble.unwrap().why, Why::TooLong);
    assert_eq!(world.kit().next, None);

    world.submit(MINA, &look_again(KIT)).unwrap();
    assert_eq!(world.asked()[0].target, feed);
    world.web(too_long());
    let few = "https://api.github.com/repos/acme/shop-kit/releases?per_page=5";
    assert_eq!(world.asked()[0].target, few);
    let release = r#"[{"id": 9, "name": "", "tag_name": "v2", "body": "Faster", "author": {"login": "mina"},
        "html_url": "https://github.com/acme/shop-kit/releases/v2", "published_at": "2027-01-15T07:00:00Z"}]"#;
    world.web(answer(200, &[], release));
    assert_eq!(world.entries()[0], (2, "v2".to_owned()));
    assert_eq!(world.kit().found.0.unwrap().at, few);
}

#[test]
fn an_address_that_is_a_key_is_never_written_down() {
    let world = world();
    let follow = Op::Follow {
        name: KIT.into(),
        url: "https://mina:word@example.org/feed".into(),
        every: 10,
        how: None,
    };
    let refused = world.submit(MINA, &follow).unwrap_err();
    assert!(
        refused.message.contains("everybody here reads"),
        "{refused:?}"
    );
    assert!(!refused.message.contains("word@"));
}
