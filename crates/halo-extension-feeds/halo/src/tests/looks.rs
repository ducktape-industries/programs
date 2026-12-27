use abi::open::Open;
use abi::role::halo::http::{Head, Response};
use abi::role::halo::{Event, HTTP, LAND, QUERY, QueryAsk, Row, Rows, Seeding};
use feeds::state::HANDED;
use feeds::{
    FeedId, Got, Handed, Held, Holes, Look, LookFor, Op, PageResponse, Part, Parts, Query, REMOVED,
    Reached, Recipe, Reply, Thing, Why, known, recipe,
};
use halo_queue::FOLLOWED;
use program::awaiting::{Step, resume, start};
use program::{Env, MockHost};
use serde_json::{Value, json};

use super::calendars::a_calendar;
use super::{NOW, OPEN_DAY};
use crate::FeedsHalo;

const OURS: [u8; 32] = [7; 32];
const FEED: FeedId = 3;

fn handed(address: &str, recipe: Option<Recipe>, is_for: LookFor) -> Handed {
    let holes = recipe.as_ref().and_then(|recipe| recipe.takes(address));
    let whole: Holes = vec![(recipe::ADDRESS.to_owned(), address.to_owned())];
    Handed {
        look: Look {
            n: 9,
            node: OURS.to_vec(),
            since: NOW,
            is_for,
        },
        address: address.to_owned(),
        recipe,
        holes: holes.unwrap_or(whole),
        always: Vec::new(),
        newest: None,
        tag: None,
    }
}

/// What a service answers at an address, and what the chain says a feed has.
struct World<'a> {
    answers: &'a dyn Fn(&str) -> Response,
    has: Vec<Thing>,
}

fn env() -> Env {
    MockHost::env(feeds::PROGRAM)
}

fn row_of(feed: FeedId) -> Vec<u8> {
    HANDED.key(&(OURS.to_vec(), feed))
}

/// Our node, with these looks in hand.
fn holds(looks: &[(FeedId, Handed)]) -> MockHost {
    let chain = MockHost::default();
    for (feed, handed) in looks {
        HANDED.put(&chain.exec(env()), &(OURS.to_vec(), *feed), handed);
    }
    let rows: program::Sibling = Box::new(move |_, request| {
        let scan: abi::Scan = abi::decode(request).map_err(program::kernel::error_from)?;
        let held = chain.borrow();
        let admitted = held.state.iter().filter(|(key, _)| scan.admits(key));
        let row = |(key, value): (&Vec<u8>, &Vec<u8>)| Row {
            key: key.clone(),
            value: value.clone(),
        };
        let rows = admitted.map(row).collect();
        Ok(abi::encode(&Rows { rows, next: None }))
    });
    let host = MockHost::placed();
    let mut siblings = host.borrow_mut();
    siblings.siblings.insert(feeds::PROGRAM.to_owned(), rows);
    drop(siblings);
    host
}

fn held(n: usize, thing: &Thing) -> Held {
    Held {
        n: n as u64,
        step: n as u64,
        time: NOW,
        thing: thing.clone(),
        was: None,
        was_there: true,
    }
}

fn said_by_the_chain(world: &World, asked: &[u8]) -> Vec<u8> {
    let asked: QueryAsk = abi::decode(asked).unwrap();
    let reply = match abi::decode(&asked.query).unwrap() {
        Query::Known { ids, .. } => {
            let known = ids
                .iter()
                .map(|id| world.has.iter().find(|thing| thing.id == *id).map(Open::of));
            Reply::Known(known.collect())
        }
        Query::Ahead { from, .. } => {
            let ahead = world.has.iter().enumerate().filter(|(_, thing)| {
                let at = thing.at.as_ref().and_then(feeds::When::stands_at);
                !thing.over && at.is_some_and(|at| at >= from)
            });
            Reply::Things(PageResponse {
                height: 1,
                items: ahead.map(|(n, thing)| Open::from(held(n, thing))).collect(),
                next: None,
            })
        }
        other => panic!("the reader asks {other:?}"),
    };
    abi::encode(&reply)
}

/// What was landed, each under its feed and its look's number.
type Landed = Vec<(FeedId, u64, Got)>;

/// What a run lands, and the addresses it read with the headers it sent.
fn runs(host: &MockHost, event: &Event, world: &World) -> (Landed, Vec<Head>) {
    let (mut landed, mut read) = (Vec::new(), Vec::new());
    let mut step = start::<FeedsHalo>(host.exec(env()), &abi::encode(event));
    loop {
        let parked = match step {
            Step::Done(ended) => {
                ended.unwrap();
                return (landed, read);
            }
            Step::Parked(parked) => parked,
        };
        let called = host.take_calls().remove(0);
        let answer = match called.target.as_str() {
            HTTP => {
                let (head, _): (Head, Vec<u8>) = abi::decode(&called.payload).unwrap();
                let answer = (world.answers)(&head.target);
                read.push(head);
                abi::encode(&answer)
            }
            QUERY => said_by_the_chain(world, &called.payload),
            LAND => {
                let (program, op): (String, Vec<u8>) = abi::decode(&called.payload).unwrap();
                assert_eq!(program, feeds::PROGRAM);
                let Op::Read { feed, look, got } = abi::decode(&op).unwrap() else {
                    panic!("a computer lands what it read and nothing else");
                };
                landed.push((feed, look, got));
                Vec::new()
            }
            other => panic!("the reader calls {other}"),
        };
        step = resume(parked, env(), called.ticket, Ok(answer));
    }
}

/// What one look lands, and what it read.
fn looked(handed: &Handed, world: &World) -> (Vec<Got>, Vec<Head>) {
    let seeded = Event::Seeded {
        id: FOLLOWED,
        since: 1,
        height: 1,
        entries: vec![(row_of(FEED), Vec::new())],
        after: Seeding::Load,
    };
    let (landed, read) = runs(&holds(&[(FEED, handed.clone())]), &seeded, world);
    let got = landed.into_iter().map(|(feed, look, got)| {
        assert_eq!((feed, look), (FEED, handed.look.n));
        got
    });
    (got.collect(), read)
}

fn ok(body: impl Into<Vec<u8>>, headers: &[(&str, &str)]) -> Response {
    let headers = headers.iter();
    Response {
        status: 200,
        headers: headers
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect(),
        body: body.into(),
    }
}

const ISSUES: &str = "https://github.com/outline/outline/issues";

fn github() -> Recipe {
    let services = known::services();
    services
        .into_iter()
        .find(|one| one.takes(ISSUES).is_some())
        .unwrap()
}

fn issue(number: u64, state: &str, updated: &str) -> Value {
    json!({
        "number": number,
        "title": format!("Crash {number}"),
        "body": "<!-- template -->It <b>crashes</b>",
        "user": {"login": "ada"},
        "created_at": "2026-12-01T00:00:00Z",
        "updated_at": updated,
        "state": state,
        "html_url": format!("{ISSUES}/{number}")
    })
}

fn pull(number: u64, updated: &str) -> Value {
    let mut pull = issue(number, "open", updated);
    pull["pull_request"] = json!({"url": "https://x.org"});
    pull
}

fn issues(all: &[Value], headers: &[(&str, &str)]) -> Response {
    ok(serde_json::to_vec(all).unwrap(), headers)
}

fn only(mut landed: Vec<Got>) -> Got {
    assert_eq!(landed.len(), 1, "{landed:?}");
    landed.remove(0)
}

fn things_of(got: Got) -> (Vec<Thing>, Reached) {
    match got {
        Got::Things {
            things,
            end: Some(reached),
        } => (things, reached),
        other => panic!("a whole look, not {other:?}"),
    }
}

#[test]
fn a_sample_shows_real_things_and_every_field_they_came_with() {
    let all = [
        pull(8, "2026-12-25T00:00:00Z"),
        issue(7, "open", "2026-12-24T00:00:00Z"),
    ];
    let world = World {
        answers: &|_| issues(&all, &[]),
        has: Vec::new(),
    };
    let (landed, read) = looked(&handed(ISSUES, Some(github()), LookFor::ASample), &world);
    assert!(
        read[0]
            .target
            .starts_with("https://api.github.com/repos/outline/outline/issues?")
    );
    let sent = |name: &str| read[0].headers.iter().any(|(sent, _)| sent == name);
    assert!(sent("user-agent") && sent("accept") && !sent("if-none-match"));
    let Got::Sample { recipe, sample } = only(landed) else {
        panic!("a sample");
    };
    assert_eq!(*recipe, github());
    assert_eq!((sample.host.as_str(), sample.came), ("api.github.com", 1));
    let shown = &sample.things[0];
    assert_eq!(
        (shown.thing.id.as_str(), shown.thing.words.as_str()),
        ("7", "It crashes")
    );
    let first: Vec<&str> = shown.fields.iter().map(|field| field.at.as_str()).collect();
    assert!(first.contains(&"user.login") && first.contains(&"created_at"));
    let updated = shown
        .fields
        .iter()
        .find(|field| field.at == "updated_at")
        .unwrap();
    assert!(updated.when.is_some());
}

#[test]
fn an_address_nobody_taught_reads_by_the_calendar_its_page_names() {
    let page = r#"<html><head><link rel="alternate" type="text/calendar" href="/events.ics"></head></html>"#;
    let event = "UID:a\nDTSTART;TZID=Pacific/Auckland:20270107T180000\nSUMMARY:Open Day";
    let gone_by = "UID:b\nDTSTART;TZID=Pacific/Auckland:20261203T180000\nSUMMARY:Last one";
    let world = World {
        answers: &|address| match address {
            "https://x.org/events" => ok(page, &[("content-type", "text/html")]),
            "https://x.org/events.ics" => ok(a_calendar(&[gone_by, event]), &[]),
            other => panic!("{other} is read"),
        },
        has: Vec::new(),
    };
    let (landed, _) = looked(
        &handed("https://x.org/events", None, LookFor::ASample),
        &world,
    );
    let Got::Sample { recipe, sample } = only(landed) else {
        panic!("a sample");
    };
    assert_eq!(recipe.read, "https://x.org/events.ics");
    let titles = sample.things.iter().map(|shown| shown.thing.title.as_str());
    assert_eq!(titles.collect::<Vec<_>>(), ["Open Day", "Last one"]);
    assert_eq!(
        sample.things[0].thing.at.as_ref().unwrap().ms,
        Some(OPEN_DAY)
    );

    let unknown = World {
        answers: &|_| ok("<html><body>Hi</body></html>", &[]),
        has: Vec::new(),
    };
    let (landed, _) = looked(&handed("https://x.org/", None, LookFor::ASample), &unknown);
    let host = "x.org".to_owned();
    assert_eq!(only(landed), Got::Failed(Why::Unknown { host }));
}

fn following(newest: &str, always: &[Part]) -> Handed {
    Handed {
        newest: Some(newest.to_owned()),
        always: always.to_vec(),
        tag: Some("\"t1\"".to_owned()),
        ..handed(ISSUES, Some(github()), LookFor::WhatMoved)
    }
}

/// The things a feed that begins on these issues has.
fn begun_on(all: &[Value]) -> Vec<Thing> {
    let world = World {
        answers: &|_| issues(all, &[("etag", "\"t1\"")]),
        has: Vec::new(),
    };
    let beginning = handed(ISSUES, Some(github()), LookFor::ItsBeginning);
    let (things, reached) = things_of(only(looked(&beginning, &world).0));
    assert_eq!(reached.tag.as_deref(), Some("\"t1\""));
    assert!(reached.always.contains(&Part::State) && !reached.always.contains(&Part::At));
    things
}

#[test]
fn a_look_brings_only_what_the_feed_has_not_or_has_otherwise() {
    let last = "2026-12-24T00:00:00Z";
    let has = begun_on(&[
        issue(7, "open", last),
        issue(6, "open", "2026-12-20T00:00:00Z"),
    ]);
    let since = "2026-12-26T10:00:00Z";
    let now = [
        issue(9, "open", since),
        issue(6, "closed", "2026-12-25T00:00:00Z"),
        issue(7, "open", last),
    ];
    let world = World {
        answers: &|_| issues(&now, &[("etag", "\"t2\"")]),
        has,
    };
    let (landed, read) = looked(&following(last, &[Part::Id, Part::State]), &world);
    assert!(read[0].target.ends_with("&since=2026-12-24T00%3A00%3A00Z"));
    let asked_with = |name: &str| read[0].headers.iter().find(|(sent, _)| sent == name);
    assert_eq!(asked_with("if-none-match").unwrap().1, "\"t1\"");
    let (things, reached) = things_of(only(landed));
    let brought: Vec<(&str, bool)> = things
        .iter()
        .map(|one| (one.id.as_str(), one.over))
        .collect();
    assert_eq!(brought, [("6", true), ("9", false)]);
    assert_eq!(reached.newest.as_deref(), Some(since));
    assert_eq!(reached.tag.as_deref(), Some("\"t2\""));
}

#[test]
fn an_answer_that_nothing_changed_ends_the_look() {
    let world = World {
        answers: &|_| Response {
            status: 304,
            ..ok("", &[])
        },
        has: Vec::new(),
    };
    let (landed, _) = looked(&following("2026-12-24T00:00:00Z", &[]), &world);
    let (things, reached) = things_of(only(landed));
    assert!(things.is_empty());
    assert_eq!(
        (reached.newest, reached.tag.as_deref()),
        (None, Some("\"t1\""))
    );
}

#[test]
fn a_look_goes_on_while_pages_bring_something_and_leaves_what_is_only_further_back() {
    let last = "2026-12-24T00:00:00Z";
    let next = "<https://api.github.com/a?page=2>; rel=\"next\", <https://api.github.com/a?page=9>; rel=\"last\"";
    let first = [issue(9, "open", "2026-12-26T00:00:00Z")];
    let second = [
        issue(5, "open", "2026-12-25T00:00:00Z"),
        issue(2, "open", "2026-01-01T00:00:00Z"),
    ];
    let world = World {
        answers: &|address| match address.contains("page=2") {
            true => issues(&second, &[]),
            false => issues(&first, &[("link", next)]),
        },
        has: Vec::new(),
    };
    let (landed, read) = looked(&following(last, &[]), &world);
    assert_eq!(read.len(), 2);
    let (things, reached) = things_of(only(landed));
    let brought: Vec<&str> = things.iter().map(|one| one.id.as_str()).collect();
    assert_eq!(brought, ["5", "9"]);
    assert_eq!(reached.newest.as_deref(), Some("2026-12-26T00:00:00Z"));
}

#[test]
fn a_list_that_begins_with_only_what_is_left_out_is_read_on() {
    let next = "<https://api.github.com/a?page=2>; rel=\"next\"";
    let newest = "2026-12-26T00:00:00Z";
    let pulls = [pull(12, newest), pull(11, "2026-12-25T00:00:00Z")];
    let behind_the_pulls = |issues_then: &[Value], address: &str| match address.contains("page=2") {
        true => issues(issues_then, &[("etag", "\"t2\"")]),
        false => issues(&pulls, &[("link", next), ("etag", "\"t1\"")]),
    };
    let old = issue(7, "open", "2026-12-24T00:00:00Z");
    let before = [old.clone()];
    let world = World {
        answers: &|address| behind_the_pulls(&before, address),
        has: Vec::new(),
    };
    let look = |is_for| looked(&handed(ISSUES, Some(github()), is_for), &world).0;
    let Got::Sample { sample, .. } = only(look(LookFor::ASample)) else {
        panic!("a sample");
    };
    assert_eq!((sample.things[0].thing.id.as_str(), sample.came), ("7", 1));
    let (has, reached) = things_of(only(look(LookFor::ItsBeginning)));
    assert_eq!(has.len(), 1);
    assert!(reached.always.contains(&Part::State));
    assert_eq!(reached.newest.as_deref(), Some(newest));
    assert_eq!(reached.tag.as_deref(), Some("\"t1\""));

    // Where a service says no time, a new one is told from an old one by the page it stands on alone.
    let of_no_time = Recipe {
        since: None,
        parts: Parts {
            created: String::new(),
            changed: String::new(),
            ..github().parts
        },
        ..github()
    };
    let has = has.into_iter().map(|one| Thing {
        created: None,
        changed: None,
        ..one
    });
    let after = [issue(13, "open", newest), old];
    let world = World {
        answers: &|address| behind_the_pulls(&after, address),
        has: has.collect(),
    };
    let next = Handed {
        always: vec![Part::Id, Part::State],
        ..handed(ISSUES, Some(of_no_time), LookFor::WhatMoved)
    };
    let (things, _) = things_of(only(looked(&next, &world).0));
    let brought: Vec<&str> = things.iter().map(|one| one.id.as_str()).collect();
    assert_eq!(brought, ["13"]);
}

#[test]
fn a_part_is_gone_only_where_the_whole_list_lacks_it() {
    let last = "2026-12-24T00:00:00Z";
    let mut without = issue(9, "open", last);
    without.as_object_mut().unwrap().remove("state");
    let few = [without.clone()];
    let whole = [without.clone(), issue(7, "open", last)];
    let still_there = World {
        answers: &|address| match address.contains("since=") {
            true => issues(&few, &[]),
            false => issues(&whole, &[]),
        },
        has: Vec::new(),
    };
    let look = following(last, &[Part::Id, Part::State]);
    let (landed, read) = looked(&look, &still_there);
    assert_eq!(read.len(), 2);
    assert_eq!(things_of(only(landed)).0.len(), 2);
    let gone = World {
        answers: &|_| issues(&few, &[]),
        has: Vec::new(),
    };
    let why = Why::PartGone {
        host: "api.github.com".into(),
        part: Part::State,
    };
    assert_eq!(only(looked(&look, &gone).0), Got::Failed(why));
}

#[test]
fn an_event_ahead_that_is_listed_no_more_is_over() {
    let event = |id: &str, day: &str| {
        format!("UID:{id}\nDTSTART;TZID=Pacific/Auckland:{day}T180000\nSUMMARY:Open Day {id}")
    };
    let (first, second, third) = (
        event("a", "20270107"),
        event("b", "20270114"),
        event("c", "20270121"),
    );
    let gone_by = event("z", "20261203");
    let calendar = |events: &[&str]| ok(a_calendar(events), &[]);
    let address = "https://x.org/events.ics";
    let whole = World {
        answers: &|_| calendar(&[&gone_by, &first, &second, &third]),
        has: Vec::new(),
    };
    let beginning = handed(address, Some(known::calendar()), LookFor::ItsBeginning);
    let (has, reached) = things_of(only(looked(&beginning, &whole).0));
    let ids: Vec<&str> = has.iter().map(|one| one.id.as_str()).collect();
    assert_eq!(ids, ["c", "b", "a"]);
    let without_the_second_and_last = World {
        answers: &|_| calendar(&[&first, &event("bb", "20270118")]),
        has,
    };
    let next = Handed {
        always: reached.always,
        tag: Some("\"t\"".into()),
        ..handed(address, Some(known::calendar()), LookFor::WhatMoved)
    };
    let (landed, read) = looked(&next, &without_the_second_and_last);
    assert!(
        read[0]
            .headers
            .iter()
            .all(|(name, _)| name != "if-none-match")
    );
    let things = things_of(only(landed)).0;
    let moved: Vec<(&str, &str)> = things
        .iter()
        .map(|one| (one.id.as_str(), one.state.as_str()))
        .collect();
    assert_eq!(moved, [("bb", ""), ("b", REMOVED)]);
}

#[test]
fn an_event_that_repeats_in_a_way_nobody_reads_is_not_taken_as_gone_by() {
    let begun = "DTSTART;TZID=Pacific/Auckland:20261203T180000\nSUMMARY:Open Day";
    let by_a_rule = format!("UID:a\n{begun}\nRRULE:FREQ=MONTHLY;BYDAY=MO,TU;BYSETPOS=1");
    let on_dates = format!("UID:b\n{begun}\nRDATE;TZID=Pacific/Auckland:20270203T180000");
    let ended = format!("UID:c\n{begun}\nRRULE:FREQ=WEEKLY;COUNT=2");
    let once = format!("UID:d\n{begun}");
    let world = World {
        answers: &|_| ok(a_calendar(&[&by_a_rule, &on_dates, &ended, &once]), &[]),
        has: Vec::new(),
    };
    for is_for in [LookFor::ItsBeginning, LookFor::WhatMoved] {
        let look = handed("https://x.org/events.ics", Some(known::calendar()), is_for);
        let (things, _) = things_of(only(looked(&look, &world).0));
        let brought: Vec<&str> = things.iter().map(|one| one.id.as_str()).collect();
        assert_eq!(brought, ["b", "a"]);
    }
}

/// What our node lands once a run broke off that was handed `then`, with `now` in its hand.
fn lands_after_a_break(then: &[(FeedId, Handed)], now: &[(FeedId, Handed)]) -> Landed {
    let writes = then.iter();
    let writes = writes.map(|(feed, handed)| (row_of(*feed), Some(abi::encode(handed))));
    let broke_off = Event::Unanswered {
        id: FOLLOWED,
        since: 1,
        height: 2,
        why: "the run trapped".to_owned(),
        writes: writes.collect(),
    };
    let nothing_more = World {
        answers: &|address| panic!("{address} is read"),
        has: Vec::new(),
    };
    runs(&holds(now), &broke_off, &nothing_more).0
}

#[test]
fn a_run_that_breaks_off_is_laid_to_the_only_look_left_and_to_none_of_several() {
    let numbered = |n| {
        let mut handed = handed(ISSUES, Some(github()), LookFor::WhatMoved);
        handed.look.n = n;
        handed
    };
    let both = [(3, numbered(9)), (4, numbered(10))];
    let given_back = [(3, 9, Got::GivenBack), (4, 10, Got::GivenBack)];
    assert_eq!(lands_after_a_break(&both, &both), given_back);

    let why = Why::BrokeOff {
        node: OURS.to_vec(),
        said: "the run trapped".to_owned(),
    };
    let the_other_was_answered = lands_after_a_break(&both, &both[1..]);
    assert_eq!(the_other_was_answered, [(4, 10, Got::Failed(why))]);

    let read_anew = lands_after_a_break(&both[..1], &[(3, numbered(11))]);
    assert!(read_anew.is_empty(), "{read_anew:?}");
}

#[test]
fn a_server_that_sends_on_is_followed_and_one_in_trouble_said_so() {
    let sent_on = World {
        answers: &|address| match address.contains("moved") {
            true => issues(&[issue(1, "open", "2026-12-24T00:00:00Z")], &[]),
            false => Response {
                status: 301,
                ..ok("", &[("location", "/moved")])
            },
        },
        has: Vec::new(),
    };
    let sample = handed(ISSUES, Some(github()), LookFor::ASample);
    let (landed, read) = looked(&sample, &sent_on);
    assert!(matches!(only(landed), Got::Sample { .. }));
    assert_eq!(read[1].target, "https://api.github.com/moved");
    let in_trouble = World {
        answers: &|_| Response {
            status: 503,
            ..ok("", &[])
        },
        has: Vec::new(),
    };
    let (landed, _) = looked(&sample, &in_trouble);
    assert!(matches!(only(landed), Got::Failed(Why::NoAnswer { .. })));
}

#[test]
fn what_a_look_brings_is_landed_some_at_a_time() {
    let many: Vec<Value> = (1..=120)
        .map(|number| issue(number, "open", "2026-12-24T00:00:00Z"))
        .collect();
    let world = World {
        answers: &|_| issues(&many, &[]),
        has: Vec::new(),
    };
    let beginning = handed(ISSUES, Some(github()), LookFor::ItsBeginning);
    let landed = looked(&beginning, &world).0;
    let ends: Vec<(usize, bool)> = landed
        .iter()
        .map(|got| match got {
            Got::Things { things, end } => (things.len(), end.is_some()),
            other => panic!("things, not {other:?}"),
        })
        .collect();
    assert_eq!(ends, [(50, false), (50, false), (20, true)]);
}

#[test]
fn what_a_list_starts_with_lands_last_and_a_calendar_starts_with_the_soonest() {
    let ids = |landed: Vec<Got>| -> Vec<String> {
        let things = things_of(only(landed)).0;
        things.into_iter().map(|thing| thing.id).collect()
    };
    let newest_first = [
        issue(9, "open", "2026-12-26T00:00:00Z"),
        issue(4, "open", "2026-12-25T00:00:00Z"),
        issue(6, "open", "2026-12-24T00:00:00Z"),
    ];
    let world = World {
        answers: &|_| issues(&newest_first, &[]),
        has: Vec::new(),
    };
    let beginning = handed(ISSUES, Some(github()), LookFor::ItsBeginning);
    assert_eq!(ids(looked(&beginning, &world).0), ["6", "4", "9"]);

    let events = [
        "UID:march\nDTSTART:20270311T050000Z",
        "UID:january\nDTSTART:20270107T050000Z",
        "UID:february\nDTSTART:20270204T050000Z",
    ];
    let world = World {
        answers: &|_| ok(a_calendar(&events), &[]),
        has: Vec::new(),
    };
    let address = "https://x.org/events.ics";
    let beginning = handed(address, Some(known::calendar()), LookFor::ItsBeginning);
    let landed = ids(looked(&beginning, &world).0);
    assert_eq!(landed, ["march", "february", "january"]);
}
