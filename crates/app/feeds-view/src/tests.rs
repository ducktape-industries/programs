//! The feeds view against a fake host: each feed says how it is read and why it is not, a path above
//! several lists them, an entry shows what it says, how it stands and where it was published, a feed is
//! followed, changed and ended by whoever may, and anyone says of one that was described that it reads right.
//! A thing outside says how it stands, which places link it and what people say of it.
use std::cell::RefCell;
use std::rc::Rc;

use abi::open::Later;
use feeds_contract::{
    Contract, Entry, Found, HandedIn, Headline, How, LinkedAt, Op, PageResponse, Query as Asks,
    REMOVED, Reply, Said, Stands, Thing, Trouble, When, Why,
};
use view::methods::{ChainHeads, Head, HostNavigate, HostRoute, HostSession, LinkVisit};
use view::methods::{Framing, FramingGiven, Navigation, Session};
use view::prelude::{Query as Asked, Submit};
use view::testing::{TestAppContext, applied};

use super::*;

const MINUTE: u64 = 60_000;
const HOUR: u64 = 60 * MINUTE;
/// Friday 25 December 2026, 12:00.
const NOW: u64 = 1_798_200_000_000;
const OWNER: u64 = 18;
const ADA: u64 = 21;
const CY: u64 = 30;

const RUST: &str = "library-holes/rust";
const KIT: &str = "library-releases/shop-kit";
const PRICES: &str = "supplier-prices";
const ORDERS: &str = "shop-orders";
const PAGE_OF_RUST: &str = "https://example.org/holes.atom";

/// The path of the link of a thing outside, and the address that opens it.
const ISSUE: &str = "https:/github.com/acme/shop/issues/7";
const ISSUE_OPENS: &str = "https://github.com/acme/shop/issues/7#issuecomment-2";
const TASK: &str = "tasks/12";
const TALKS: &str = "ducktape-industries/conversations";

struct World {
    feeds: Vec<Feed>,
    entries: Vec<Entry>,
    thing: Option<Thing>,
    linked: Vec<LinkedAt>,
}

type Shared = Rc<RefCell<World>>;

fn a_feed(name: &str, every: u32, read: Option<u64>) -> Feed {
    Feed {
        name: name.into(),
        url: PAGE_OF_RUST.into(),
        how: How::Standard,
        every,
        by: ADA,
        followed: NOW - 5 * HOUR,
        came: 2,
        newest: Some(2),
        read,
        next: Some(NOW + MINUTE),
        behind: 0,
        trouble: None,
        overflowed: None,
        moved: Later(0),
        found: Later(None),
        sample: Later(false),
        handed_in: Later(None),
    }
}

fn described() -> Feed {
    Feed {
        how: How::List(Box::default()),
        next: None,
        sample: Later(true),
        ..a_feed(ORDERS, 60, None)
    }
}

fn rust() -> Feed {
    a_feed(RUST, 10, Some(NOW - 5 * MINUTE))
}

fn given_up() -> Feed {
    Feed {
        next: None,
        behind: 3,
        trouble: Some(Trouble {
            since: NOW - 12 * HOUR,
            why: Why::Status { status: 404 },
        }),
        ..a_feed(PRICES, 240, Some(NOW - 3 * HOUR))
    }
}

fn an_entry(n: u64, title: &str, link: &str) -> Entry {
    Entry {
        head: Headline {
            n,
            title: title.into(),
            author: "mira".into(),
            link: link.into(),
            written: Some(NOW - 2 * HOUR),
            came: NOW - HOUR,
            stands: Later(None),
        },
        id: n.to_string(),
        text: "Reading a message reads past its end.\nFixed in 5.14.1.".into(),
    }
}

fn standing(entry: Entry, stands: Stands) -> Entry {
    let head = Headline {
        stands: Later(Some(stands)),
        ..entry.head
    };
    Entry { head, ..entry }
}

fn at(clock: &str, zone: &str) -> When {
    When {
        clock: clock.into(),
        zone: zone.into(),
        ..When::default()
    }
}

fn a_world(feeds: Vec<Feed>) -> World {
    World {
        feeds,
        entries: vec![
            an_entry(
                2,
                "A hole in shop-kit",
                "https://example.org/holes/2?of=kit",
            ),
            an_entry(1, "A hole in till", "duck://elsewhere-00000000/till"),
        ],
        thing: None,
        linked: Vec::new(),
    }
}

/// What a link of an issue came to, which its service said is open.
fn an_issue() -> Thing {
    let stands = Stands {
        state: "open".into(),
        at: Some(at("2027-01-07", "")),
        ..Stands::default()
    };
    Thing {
        link: "@ducktape-industries/feeds/https%3A/github.com/acme/shop/issues/7".into(),
        opens: ISSUE_OPENS.into(),
        site: "GitHub".into(),
        title: "The till counts twice".into(),
        stands: Some(stands.clone()),
        by: ADA,
        since: NOW - 3 * HOUR,
        talk: "3f9a".into(),
        read: Some(Said {
            title: "The till counts twice".into(),
            stands: Some(stands),
            by: None,
            at: NOW - HOUR,
        }),
        called: None,
        shown: None,
        next: Some(NOW + HOUR),
        trouble: None,
    }
}

fn in_a_task() -> LinkedAt {
    LinkedAt {
        place: TASK.into(),
        title: "Mend the till".into(),
        at: TASK.into(),
        by: CY,
        when: NOW - 2 * HOUR,
    }
}

fn with(thing: Thing, linked: Vec<LinkedAt>) -> World {
    World {
        thing: Some(thing),
        linked,
        ..a_world(vec![rust()])
    }
}

fn is_the_issue(address: &str) -> bool {
    address.ends_with("/https%3A/github.com/acme/shop/issues/7")
}

fn called(account: u64) -> String {
    let name = match account {
        OWNER => "eve",
        ADA => "ada",
        CY => "cy",
        other => panic!("nobody here is account {other}"),
    };
    name.into()
}

fn page<T>(items: Vec<T>) -> PageResponse<T> {
    PageResponse {
        height: 1,
        items,
        next: None,
    }
}

fn answer(world: &World, asked: Asks) -> Reply {
    let is_at = |feed: &Feed, under: &Option<String>| {
        under.as_ref().is_none_or(|under| {
            let below = feed.name.strip_prefix(under.as_str());
            below.is_some_and(|below| below.is_empty() || below.starts_with('/'))
        })
    };
    match asked {
        Asks::Feeds { under, .. } => {
            let feeds = world.feeds.iter().filter(|feed| is_at(feed, &under));
            Reply::Feeds(page(feeds.cloned().collect()).map(From::from))
        }
        Asks::Latest { .. } => {
            let heads = world.entries.iter().map(|entry| entry.head.clone());
            Reply::Headlines(page(heads.collect()).map(From::from))
        }
        Asks::Ahead { .. } => {
            let heads = world.entries.iter().map(|entry| entry.head.clone());
            let is_ahead = |head: &Headline| {
                let stands = head.stands.0.as_ref();
                stands.is_some_and(|stands| !stands.over && stands.at.is_some())
            };
            Reply::Headlines(page(heads.filter(is_ahead).collect()).map(From::from))
        }
        Asks::Entry { n, .. } => {
            let mut entries = world.entries.iter();
            let entry = entries.find(|entry| entry.head.n == n).cloned();
            Reply::Entry(entry.map(From::from))
        }
        Asks::Thing { address } => {
            let thing = world.thing.clone().filter(|_| is_the_issue(&address));
            Reply::Thing(thing.map(From::from))
        }
        Asks::Linked { address, .. } => {
            let places = match is_the_issue(&address) {
                true => world.linked.clone(),
                false => Vec::new(),
            };
            Reply::Linked(page(places).map(From::from))
        }
        other => panic!("the view asks feeds {other:?}"),
    }
}

fn seated(account: Option<u64>, world: World) -> (TestAppContext, Shared) {
    let mut cx = TestAppContext::new();
    let world = Rc::new(RefCell::new(world));
    let host = cx.host();
    let of = world.clone();
    host.handle::<Asked<Contract>>(move |asked| Ok(answer(&of.borrow(), asked)));
    host.handle::<Asked<ownership_role::Contract>>(|asked| {
        Ok(ownership_role::mock::Owns::network_of([OWNER]).answer(&asked))
    });
    host.handle::<Asked<identity_role::Contract>>(|asked| {
        let answer = identity_role::mock::people(called, &asked);
        Ok(answer.unwrap_or_else(|| panic!("the view asks identity {asked:?}")))
    });
    host.handle::<Submit<Contract>>(|_| Ok(applied(Vec::new())));
    host.fills(messaging_trait::NAME, Some(TALKS));
    host.runs(&[]);
    cx.open::<Feeds>();
    cx.host().stream::<HostSession>().send(Session {
        account,
        chain_id: "example#0a1b2c3d".into(),
        ..Session::default()
    });
    cx.host().stream::<ChainHeads>().send(Head {
        time: NOW,
        ..Head::default()
    });
    cx.run_until_parked();
    (cx, world)
}

fn opened_by(account: u64, feeds: Vec<Feed>, route: &str) -> TestAppContext {
    let (mut cx, _) = seated(Some(account), a_world(feeds));
    cx.host().stream::<HostRoute>().send(route.into());
    cx.run_until_parked();
    cx
}

fn press(cx: &mut TestAppContext, name: &str) {
    cx.simulate_click(name);
    cx.run_until_parked();
}

fn sent(cx: &TestAppContext) -> Vec<Op> {
    cx.host().requests::<Submit<Contract>>()
}

#[track_caller]
fn is_at(cx: &TestAppContext, place: &str) {
    let steps = cx.host().requests::<HostNavigate>();
    let last = steps.last();
    assert!(
        matches!(last, Some(Navigation::Visit(at) | Navigation::Replace(at)) if at == place.as_bytes()),
        "{place} is not where {steps:?} leads"
    );
}

fn shows(cx: &TestAppContext, said: &str) -> bool {
    cx.texts().iter().any(|text| text.contains(said))
}

#[track_caller]
fn says(cx: &TestAppContext, said: &str) {
    assert!(shows(cx, said), "{said:?} is not among {:?}", cx.texts());
}

#[test]
fn a_route_names_the_page_it_opens() {
    let kit = "사서함/shop kit".to_owned();
    for route in [
        Route::List,
        Route::Feed(RUST.into()),
        Route::Feed(kit.clone()),
        Route::Entry(kit, 14),
        Route::Thing(ISSUE.into()),
    ] {
        assert_eq!(route_of(&route.path()), Some(route));
    }
    assert_eq!(route_of("14"), None);
}

#[test]
fn the_list_says_how_each_is_read_and_begins_with_those_that_are_not() {
    let late = a_feed(KIT, 60, Some(NOW - 2 * HOUR));
    let unread = a_feed("workshop-news", 240, None);
    let feeds = vec![rust(), late, given_up(), unread, described()];
    let cx = opened_by(CY, feeds, "");
    says(&cx, "Every 10 minutes, read 11:55 AM");
    says(&cx, "Not read since 10:00 AM");
    says(&cx, "Stopped, last read 9:00 AM");
    says(&cx, say!(being_read_first_time));
    says(&cx, say!(waits_to_be_checked));
    let texts = cx.texts();
    let at = |said: &str| texts.iter().position(|text| text.contains(said));
    for needs_somebody in [PRICES, ORDERS] {
        assert!(
            at(needs_somebody) < at(RUST),
            "{needs_somebody} is not first: {texts:?}"
        );
    }
}

#[test]
fn a_feed_says_why_it_is_not_read_and_whether_that_ends_by_itself() {
    let cx = opened_by(CY, vec![given_up()], PRICES);
    says(&cx, "The server answered 404.");
    says(&cx, say!(looked_at_no_more));
    let waiting = Feed {
        trouble: Some(Trouble {
            since: NOW - HOUR,
            why: Why::AskedToWait { until: NOW + HOUR },
        }),
        overflowed: Some(NOW - HOUR),
        ..rust()
    };
    let cx = opened_by(CY, vec![waiting], RUST);
    says(&cx, "The server asked to be left alone until 1:00 PM.");
    assert!(!shows(&cx, say!(looked_at_no_more)));
    says(&cx, "At 11:00 AM more may have come than its page held.");
    says(&cx, "Followed by ada, 7:00 AM");
}

#[test]
fn an_entry_shows_what_it_says_and_opens_where_it_was_published() {
    let mut cx = opened_by(CY, vec![rust()], RUST);
    says(&cx, "mira, 10:00 AM");
    press(&mut cx, "entry-2");
    is_at(&cx, "library-holes/rust/2");
    says(&cx, "Fixed in 5.14.1.");
    says(&cx, "Open on example.org");
    press(&mut cx, "entry-open");
    let opened = cx.host().requests::<LinkVisit>();
    assert_eq!(opened[0].link, "https://example.org/holes/2?of=kit");
}

#[test]
fn an_entry_says_how_it_stands_and_when_it_takes_place_in_the_readers_words() {
    let moved = Some(NOW - 30 * MINUTE);
    let weekly = When {
        repeats: "FREQ=WEEKLY;INTERVAL=2;UNTIL=20270330T000000Z".into(),
        left_out: vec!["2026-12-22 18:00".into(), "2027-01-05 18:00".into()],
        ..at("2026-12-08 18:00", "Pacific/Auckland")
    };
    let day = at("2027-01-07", "");
    let of = |n, title, state: &str, over, at, moved| {
        let stands = Stands {
            state: state.into(),
            over,
            at,
            moved,
        };
        standing(an_entry(n, title, ""), stands)
    };
    let (mut cx, world) = seated(Some(CY), a_world(vec![rust()]));
    world.borrow_mut().entries = vec![
        of(6, "Closed", "closed", true, None, moved),
        of(5, "Class", "", false, Some(weekly), None),
        of(
            4,
            "Call",
            "",
            false,
            Some(at("2026-12-25 15:30", "UTC")),
            None,
        ),
        of(3, "Gone", REMOVED, true, Some(day), moved),
        of(2, "Done", "true", true, None, None),
        of(1, "To do", "false", false, Some(at("soon", "")), None),
    ];
    cx.host().stream::<HostRoute>().send(RUST.into());
    cx.run_until_parked();
    let class = "8 Dec 2026 6:00 PM Pacific/Auckland, every 2 weeks until 30 Mar 2027";
    says(&cx, "closed, mira, 10:00 AM, changed 11:30 AM");
    says(&cx, class);
    says(&cx, "3:30 PM");
    says(&cx, "taken away, 7 Jan 2027, changed 11:30 AM");
    says(&cx, "over, mira, 10:00 AM");
    says(&cx, "soon");
    press(&mut cx, "entry-5");
    says(&cx, class);
    says(&cx, "mira, 10:00 AM");
    assert!(cx.texts().contains(&"Not on 5 Jan 2027".into()));
}

#[test]
fn what_is_still_to_come_stands_above_what_came() {
    let holiday = Stands {
        at: Some(at("2027-01-01", "")),
        ..Stands::default()
    };
    let (mut cx, world) = seated(Some(CY), a_world(vec![rust()]));
    let day = standing(an_entry(7, "New Year's Day", ""), holiday);
    world.borrow_mut().entries.push(day);
    cx.host().stream::<HostRoute>().send(RUST.into());
    cx.run_until_parked();
    let texts = cx.texts();
    let at = |said: &str| texts.iter().position(|text| text.contains(said));
    let (ahead, day) = (at(say!(coming_up)), at("New Year's Day"));
    assert!(ahead.is_some() && ahead < day, "{texts:?}");
    assert!(day < at(say!(what_came)), "{texts:?}");
    press(&mut cx, "ahead-7");
    is_at(&cx, "library-holes/rust/7");

    let cx = opened_by(CY, vec![rust()], RUST);
    assert!(!shows(&cx, say!(coming_up)), "nothing there has a date");
}

/// Whoever asked for a feed is often neither the agent that described it nor an owner.
#[test]
fn anyone_says_of_a_described_feed_that_it_reads_right() {
    let mut cx = opened_by(CY, vec![described()], ORDERS);
    says(&cx, say!(check_what_came));
    assert!(!shows(&cx, say!(what_stands_there_is_no_news)));
    assert!(cx.find("feed-change").is_none());
    press(&mut cx, "feed-confirm");
    let confirm = Op::Confirm {
        name: ORDERS.into(),
    };
    assert_eq!(sent(&cx), [confirm]);
    let unread = Feed {
        trouble: Some(Trouble {
            since: NOW,
            why: Why::Status { status: 500 },
        }),
        ..described()
    };
    let cx = opened_by(ADA, vec![unread], ORDERS);
    assert!(cx.find("feed-confirm").is_none(), "nothing came to check");
    assert!(cx.find("feed-again").is_some());
}

#[test]
fn a_feed_whose_page_is_handed_in_says_who_does_so_and_since_when_nobody_did() {
    let sample = |since: u64, last: Option<u64>| Feed {
        handed_in: Later(Some(HandedIn { since, last })),
        ..described()
    };
    let of_an_address_before = sample(NOW, None);
    let cx = opened_by(CY, vec![of_an_address_before], ORDERS);
    says(&cx, say!(waits_to_be_handed_in));
    says(&cx, "Read and handed in by ada, since");
    assert!(cx.find("feed-confirm").is_none(), "nothing came to check");
    let cx = opened_by(CY, vec![sample(NOW - 3 * HOUR, None)], ORDERS);
    says(&cx, "Nothing was handed in since");
    assert!(cx.find("feed-confirm").is_none(), "nothing came to check");

    let empty = Feed {
        newest: None,
        ..sample(NOW - 3 * HOUR, Some(NOW))
    };
    let cx = opened_by(CY, vec![empty], ORDERS);
    says(&cx, say!(waits_to_be_checked));
    assert!(cx.find("feed-confirm").is_some());
    let last = Some(NOW - 3 * HOUR);
    let cx = opened_by(CY, vec![sample(NOW - 3 * HOUR, last)], ORDERS);
    says(&cx, "Not read since");
    assert!(cx.find("feed-confirm").is_some());

    let handed_in_no_more = Feed {
        sample: Later(false),
        read: last,
        ..sample(NOW - 3 * HOUR, last)
    };
    let cx = opened_by(CY, vec![handed_in_no_more], ORDERS);
    says(&cx, "Not read since");
}

/// Its own address opens for whoever tries it, so what does not answer is another.
#[test]
fn a_feed_in_trouble_says_what_is_read_in_place_of_its_address() {
    let found = Found {
        at: "https://api.example.org/issues".into(),
        how: How::Standard,
    };
    let found_at = "Read at https://api.example.org/issues";
    let of = |feed: Feed| Feed {
        found: Later(Some(found.clone())),
        ..feed
    };
    let cx = opened_by(CY, vec![of(given_up())], PRICES);
    says(&cx, PAGE_OF_RUST);
    says(&cx, found_at);
    let cx = opened_by(CY, vec![of(rust())], RUST);
    assert!(!shows(&cx, found_at));
}

/// A page outside writes what it likes there, so only a site of the web is offered to be opened.
#[test]
fn a_link_that_leads_elsewhere_is_shown_and_not_offered() {
    let cx = opened_by(CY, vec![rust()], "library-holes/rust/1");
    says(&cx, "duck://elsewhere-00000000/till");
    assert!(cx.find("entry-open").is_none());
}

#[test]
fn the_site_a_button_names_is_the_one_a_browser_opens() {
    for link in [
        "https://elsewhere.example/@github.com",
        "https://github.com@elsewhere.example/holes",
        r"https://elsewhere.example\@github.com/holes",
    ] {
        assert_eq!(words::host_of(link), Some("elsewhere.example"), "{link}");
    }
}

#[test]
fn a_path_above_several_lists_those_below_it() {
    let npm = a_feed("library-holes/npm", 60, Some(NOW - MINUTE));
    let kit = a_feed(KIT, 240, Some(NOW - MINUTE));
    let mut cx = opened_by(CY, vec![npm, rust(), kit], "library-holes");
    assert!(cx.find("below-library-holes/npm").is_some());
    assert!(cx.find("below-library-releases/shop-kit").is_none());
    press(&mut cx, "below-library-holes/rust");
    is_at(&cx, RUST);
    says(&cx, "A hole in shop-kit");
}

#[test]
fn a_feed_is_followed_by_its_address_a_name_and_how_often() {
    let mut cx = opened_by(ADA, Vec::new(), "");
    says(&cx, say!(nothing_is_followed_yet));
    press(&mut cx, "feeds-new");
    cx.simulate_input("feed-url", &format!(" {PAGE_OF_RUST} "));
    assert!(cx.interactivity("feed-send").on_click.is_none());
    cx.simulate_input("feed-name", RUST);
    press(&mut cx, "feed-every-10");
    press(&mut cx, "feed-send");
    let follow = Op::Follow {
        name: RUST.into(),
        url: PAGE_OF_RUST.into(),
        every: 10,
        how: None,
    };
    assert_eq!(sent(&cx), [follow]);
    is_at(&cx, RUST);
}

#[test]
fn what_was_typed_stays_where_following_is_refused() {
    let mut cx = opened_by(ADA, Vec::new(), "");
    let why = "`rust` is followed already";
    cx.host().refuse::<Submit<Contract>>("wrong_state", why);
    press(&mut cx, "feeds-new");
    cx.simulate_input("feed-url", PAGE_OF_RUST);
    cx.simulate_input("feed-name", "rust");
    press(&mut cx, "feed-send");
    says(&cx, why);
    assert!(cx.interactivity("feed-send").on_click.is_some());
}

#[test]
fn whoever_followed_it_and_an_owner_may_change_it_look_again_and_end_it() {
    let address = "https://example.org/prices.xml";
    for account in [ADA, OWNER] {
        let mut cx = opened_by(account, vec![given_up()], PRICES);
        press(&mut cx, "feed-again");
        press(&mut cx, "feed-change");
        cx.simulate_input("feed-url", address);
        press(&mut cx, "feed-send");
        press(&mut cx, "feed-stop");
        assert_eq!(sent(&cx).len(), 2, "stopping is asked twice");
        press(&mut cx, "feed-stop-yes");
        let change = |url: Option<&str>, every| Op::Change {
            name: PRICES.into(),
            url: url.map(str::to_owned),
            every,
            how: None,
        };
        let stop = Op::Unfollow {
            name: PRICES.into(),
        };
        let asked = [change(None, None), change(Some(address), Some(240)), stop];
        assert_eq!(sent(&cx), asked, "account {account}");
        is_at(&cx, "");
    }
    let cx = opened_by(CY, vec![given_up()], PRICES);
    assert!(cx.find("feed-stop").is_none());
}

#[test]
fn back_on_a_phone_closes_the_form_and_then_goes_to_the_list() {
    let (mut cx, _) = seated(Some(ADA), a_world(vec![rust()]));
    cx.simulate_touch(true);
    cx.run_until_parked();
    press(&mut cx, RUST);
    press(&mut cx, "feed-change");
    cx.simulate_back();
    cx.run_until_parked();
    assert!(cx.find("feed-send").is_none());
    says(&cx, "A hole in shop-kit");
    cx.simulate_back();
    cx.run_until_parked();
    is_at(&cx, "");
}

#[test]
fn a_link_to_nothing_here_says_so_until_another_is_opened() {
    let (mut cx, _) = seated(Some(ADA), a_world(vec![rust()]));
    cx.simulate_link_to_nothing("14");
    press(&mut cx, RUST);
    assert!(cx.find(design::OPENS_NOTHING).is_none());
}

fn a_thing(world: World) -> TestAppContext {
    let (mut cx, _) = seated(Some(CY), world);
    cx.host().stream::<HostRoute>().send(ISSUE.into());
    cx.run_until_parked();
    cx
}

#[test]
fn a_thing_outside_says_how_it_stands_and_opens_where_it_is_as_it_was_given() {
    let mut cx = a_thing(with(an_issue(), vec![in_a_task()]));
    for said in [
        "The till counts twice",
        "GitHub, ada added it 9:00 AM",
        "open",
        "Due 7 Jan 2027",
        "Mend the till",
        "By cy, 10:00 AM",
    ] {
        says(&cx, said);
    }
    assert!(!shows(&cx, RUST), "it is no feed, so none stand beside it");
    press(&mut cx, "thing-open");
    press(&mut cx, &format!("linked-{TASK}"));
    let opened = cx.host().requests::<LinkVisit>();
    assert_eq!(opened[0].link, ISSUE_OPENS);
    assert_eq!(opened[1].link, "duck://example-0a1b2c3d/tasks/12");
    press(&mut cx, "thing-again");
    let address = ISSUE_OPENS.to_owned();
    assert_eq!(sent(&cx), [Op::LookAgain { address }]);
}

/// Two may link one thing and mean to talk of it: they meet on its page.
#[test]
fn what_people_say_of_a_thing_stands_under_it() {
    let cx = a_thing(with(an_issue(), vec![in_a_task()]));
    let talk = cx.find("thing-talk");
    assert!(talk.is_some(), "{:?}", cx.texts());
}

#[test]
fn a_thing_says_in_whose_word_it_stands_and_what_keeps_its_service_from_saying_so() {
    let mut called = an_issue();
    called.called = called.read.take().map(|said| Said {
        by: Some(CY),
        ..said
    });
    called.next = None;
    let cx = a_thing(with(called.clone(), Vec::new()));
    says(&cx, "cy said so, 11:00 AM");
    says(&cx, say!(nothing_links_it_now));
    assert!(cx.find("thing-again").is_none(), "nothing reads it");

    let nobody_sees_it = Thing {
        called: None,
        stands: None,
        trouble: Some(Trouble {
            since: NOW - HOUR,
            why: Why::Status { status: 404 },
        }),
        ..called
    };
    let cx = a_thing(with(nobody_sees_it, Vec::new()));
    says(&cx, "GitHub says there is no such thing");
    assert!(cx.find("thing-again").is_some());
}

#[test]
fn a_thing_nothing_links_says_so() {
    let cx = a_thing(a_world(vec![rust()]));
    says(&cx, say!(nothing_here_links_it));
    says(&cx, say!(it_is_here_while_linked));
}

/// The card's own lines say what it is called and where it is, and its press opens the page.
#[test]
fn in_the_card_of_its_link_a_thing_shows_what_links_it_and_nothing_twice() {
    let of = |world: World| {
        let (mut cx, _) = seated(Some(CY), world);
        let given = view::Given {
            inline: true,
            titled: true,
            ..view::Given::default()
        };
        cx.host().stream::<HostRoute>().send(ISSUE.into());
        cx.host().stream::<FramingGiven>().send(Framing {
            given: given.to_bytes(),
            ..Framing::default()
        });
        cx.run_until_parked();
        cx
    };
    let cx = of(with(an_issue(), vec![in_a_task()]));
    says(&cx, "Mend the till");
    assert!(!shows(&cx, "The till counts twice"), "{:?}", cx.texts());
    for part in ["thing-open", "thing-talk", "thing-again", "feeds-new"] {
        assert!(cx.find(part).is_none(), "{part} is on the thing's page");
    }
    let cx = of(a_world(vec![rust()]));
    assert_eq!(cx.texts(), [say!(nothing_here_links_it)]);
}

#[test]
fn on_a_phone_a_thing_stands_under_no_list_of_feeds() {
    let (mut cx, _) = seated(Some(CY), with(an_issue(), Vec::new()));
    cx.simulate_touch(true);
    cx.host().stream::<HostRoute>().send(ISSUE.into());
    cx.run_until_parked();
    says(&cx, "The till counts twice");
    assert!(!shows(&cx, say!(feeds)), "{:?}", cx.texts());
}
