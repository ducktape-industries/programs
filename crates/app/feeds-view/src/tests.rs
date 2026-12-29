//! The feeds view against a fake host: an address pasted is read, said to be right part by part and
//! followed, what came of it is read and opened at its service, and a feed that cannot be read says
//! why and offers only what helps.
use std::cell::RefCell;
use std::rc::Rc;

use abi::open::Open;
use chat_contract::{PageRows, RoomName};
use feeds_contract::{
    Address, Card, Clock, Confirmed, Contract, Feed, Field, Form, Held, Kept, Op, PageResponse,
    Parts, Query as Asks, Recipe, Reply, Sample, Sampled, Source, State, Thing, When, Why,
};
use view::methods::{
    ChainHeads, Head, HostNavigate, HostRandom, HostRoute, HostSession, LinkPlace, Navigation,
    Session,
};
use view::prelude::{Query as Asked, Submit};
use view::testing::{TestAppContext, applied, refused};

use super::*;

type Chat = chat_contract::Contract;
type Quickchat = quickchat_contract::Contract;

const MINUTE: u64 = 60_000;
const HOUR: u64 = 60 * MINUTE;
/// Friday 25 December 2026, 12:00.
const NOW: u64 = 1_798_200_000_000;
const MEETUP: &str = "https://www.meetup.com/hackland-makerspace";
const PAGE_AT_MEETUP: &str = "https://www.meetup.com/hackland-makerspace/events/317870357/";

#[derive(Default)]
struct World {
    feeds: Vec<Card>,
    sample: Option<Sample>,
    things: Vec<Held>,
    tells: Vec<RoomName>,
}

type Shared = Rc<RefCell<World>>;

fn in_auckland(day: u8, hour: u8) -> When {
    When {
        clock: Some(Clock {
            year: 2027,
            month: 1,
            day,
            time: Some((hour, 0)),
        }),
        zone: "Pacific/Auckland".into(),
        ..When::default()
    }
}

fn meetup() -> Recipe {
    Recipe {
        name: "Meetup group".into(),
        addresses: vec!["https://www.meetup.com/{group}".into()],
        read: "https://www.meetup.com/{group}/events/ical/".into(),
        headers: Vec::new(),
        form: Form::Calendar,
        parts: Parts {
            id: "UID".into(),
            title: "SUMMARY".into(),
            words: "DESCRIPTION".into(),
            at: "DTSTART".into(),
            state: "STATUS".into(),
            link: "URL".into(),
            ..Parts::default()
        },
        over: None,
        skip: None,
        since: None,
        next: None,
    }
}

fn read_from(recipe: Option<Recipe>) -> Address {
    Address {
        address: MEETUP.into(),
        by: 18,
        recipe,
        taught_by: None,
        holes: vec![
            ("group".into(), "hackland-makerspace".into()),
            ("address".into(), MEETUP.into()),
        ],
        every: 15,
        confirmed: None,
        always: Vec::new(),
        newest: None,
        tag: None,
        read: None,
        next: None,
    }
}

fn a_feed(id: u64, name: &str, address: Address, state: State) -> Card {
    let feed = Feed {
        id,
        name: name.into(),
        by: 18,
        source: Source::Read(Box::new(address)),
        state,
        things: 0,
        steps: 0,
    };
    Card { feed, look: None }
}

fn followed(id: u64, name: &str, state: State) -> Card {
    let address = Address {
        confirmed: Some(Confirmed { by: 18, time: 1 }),
        read: Some(NOW - 3 * MINUTE),
        ..read_from(Some(meetup()))
    };
    a_feed(id, name, address, state)
}

fn stopped(why: Why) -> State {
    State::Stopped(Kept {
        since: NOW - 26 * HOUR,
        why,
    })
}

fn open_day(day: u8, hour: u8) -> Thing {
    Thing {
        id: format!("event_{day}@meetup.com"),
        title: "Open Day - Makers Night".into(),
        words: "Every Thursday night".into(),
        at: Some(in_auckland(day, hour)),
        state: "CONFIRMED".into(),
        link: PAGE_AT_MEETUP.into(),
        ..Thing::default()
    }
}

fn sampled(day: u8) -> Sampled {
    let field = |at: &str, said: &str, when: Option<When>| Field {
        at: at.into(),
        said: said.into(),
        when,
    };
    Sampled {
        thing: open_day(day, 18),
        fields: vec![
            field("SUMMARY", "Open Day - Makers Night", None),
            field("DTSTART", "20270107T180000", Some(in_auckland(day, 18))),
            field("DTEND", "20270107T190000", Some(in_auckland(day, 19))),
            field("DESCRIPTION", "Every Thursday night", None),
            field("STATUS", "CONFIRMED", None),
            field("URL", PAGE_AT_MEETUP, None),
        ],
    }
}

fn a_sample() -> Sample {
    Sample {
        host: "meetup.com".into(),
        things: vec![sampled(7), sampled(14)],
        came: 10,
    }
}

fn held(n: u64, thing: Thing, was: Option<Thing>) -> Held {
    Held {
        n,
        step: n,
        time: NOW,
        thing,
        was,
        was_there: false,
    }
}

fn room(id: &str, name: &str) -> RoomName {
    RoomName {
        id: id.into(),
        name: name.into(),
    }
}

fn page<T>(items: Vec<T>) -> PageResponse<T> {
    PageResponse {
        height: 1,
        items,
        next: None,
    }
}

fn answer(world: &World, asked: Asks) -> Reply {
    match asked {
        Asks::Feeds { .. } => Reply::Feeds(page(world.feeds.clone()).map(Open::from)),
        Asks::Feed { feed } => {
            let mut feeds = world.feeds.iter();
            Reply::Feed(feeds.find(|card| card.feed.id == feed).map(Open::of))
        }
        Asks::Sample { .. } => Reply::Sample(world.sample.as_ref().map(Open::of)),
        Asks::Things { .. } => Reply::Things(page(world.things.clone()).map(Open::from)),
        Asks::Thing { n, .. } => {
            let mut things = world.things.iter();
            Reply::Thing(things.find(|held| held.n == n).map(Open::of))
        }
        other => panic!("the view asks feeds {other:?}"),
    }
}

fn hosting(world: World) -> (TestAppContext, Shared) {
    let cx = TestAppContext::new();
    let world = Rc::new(RefCell::new(world));
    let host = cx.host();
    let of = world.clone();
    host.handle::<Asked<Contract>>(move |asked| Ok(answer(&of.borrow(), asked)));
    host.handle::<Submit<Contract>>(|op| {
        Ok(applied(match op {
            Op::Try { .. } => abi::encode(&3u64),
            _ => Vec::new(),
        }))
    });
    let of = world.clone();
    host.handle::<Asked<Chat>>(move |asked| {
        let rooms = match asked {
            chat_contract::Query::HeardIn { address, .. } => {
                assert_eq!(address, "@ducktape-industries/feeds/3");
                of.borrow().tells.clone()
            }
            chat_contract::Query::RoomsNamed { starts, .. } => {
                let rooms = [room("open-days", "open-days"), room("shop", "shop")];
                let found = rooms.into_iter();
                found
                    .filter(|room| room.name.starts_with(&starts))
                    .collect()
            }
            other => panic!("the view asks chat {other:?}"),
        };
        Ok(chat_contract::Reply::RoomNames(PageRows {
            items: rooms,
            next: None,
        }))
    });
    host.handle::<Submit<Chat>>(|_| Ok(applied(Vec::new())));
    host.handle::<HostRandom>(|len| Ok(vec![1; len as usize]));
    host.runs(&[chat_contract::PROGRAM, quickchat_contract::PROGRAM]);
    (cx, world)
}

fn opened_by(account: Option<u64>, world: World, route: &str) -> (TestAppContext, Shared) {
    let (mut cx, world) = seated(account, world);
    cx.host().stream::<HostRoute>().send(route.into());
    cx.run_until_parked();
    (cx, world)
}

fn seated(account: Option<u64>, world: World) -> (TestAppContext, Shared) {
    let (mut cx, world) = hosting(world);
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

fn opened(world: World, route: &str) -> (TestAppContext, Shared) {
    opened_by(Some(18), world, route)
}

fn press(cx: &mut TestAppContext, name: &str) {
    cx.simulate_click(name);
    cx.run_until_parked();
}

fn pick(cx: &mut TestAppContext, picker: &str, index: usize) {
    open_list(cx, picker);
    press(cx, &format!("{picker}-{index}"));
}

fn open_list(cx: &mut TestAppContext, picker: &str) {
    press(cx, picker);
    cx.simulate_bounds(&format!("{picker}-anchor"), (24., 120.), (420., 28.));
    cx.run_until_parked();
}

fn moved(cx: &mut TestAppContext, world: &Shared, moves: impl FnOnce(&mut World)) {
    moves(&mut world.borrow_mut());
    cx.host().landed();
    cx.run_until_parked();
}

fn sent(cx: &TestAppContext) -> Vec<Op> {
    cx.host().requests::<Submit<Contract>>()
}

#[track_caller]
fn says(cx: &TestAppContext, text: &str) {
    assert!(cx.has_text(text), "{text:?} is not among {:?}", cx.texts());
}

fn asked_of(sample: Sample) -> World {
    World {
        feeds: vec![a_feed(
            3,
            "meetup.com",
            read_from(Some(meetup())),
            State::Asked,
        )],
        sample: Some(sample),
        ..World::default()
    }
}

#[test]
fn a_route_names_the_page_it_opens() {
    for route in [
        Route::List,
        Route::New,
        Route::Feed(3),
        Route::Settings(3),
        Route::Thing(3, 7),
    ] {
        assert_eq!(route_of(&route.path()), Some(route));
    }
    assert_eq!(route_of("/3/7/"), Some(Route::Thing(3, 7)));
    assert_eq!(route_of("3/x"), None);
}

#[test]
fn a_pasted_address_is_read_and_waits_on_its_own_page() {
    let (mut cx, world) = opened(World::default(), "");
    says(&cx, say!(nothing_is_followed_yet));
    press(&mut cx, "feeds-new");
    assert!(cx.interactivity("feeds-read-it").on_click.is_none());
    cx.simulate_input("feeds-address", " meetup.com/hackland-makerspace ");
    world.borrow_mut().feeds = vec![a_feed(
        3,
        "meetup.com",
        read_from(Some(meetup())),
        State::Reading,
    )];
    press(&mut cx, "feeds-read-it");
    assert_eq!(
        sent(&cx),
        [Op::Try {
            address: "meetup.com/hackland-makerspace".into(),
            recipe: None,
        }]
    );
    says(&cx, "A computer of this network is reading meetup.com");
    says(&cx, "Known here as: Meetup group");
    moved(&mut cx, &world, |world| {
        world.feeds[0].feed.state = State::Asked;
        world.sample = Some(a_sample());
    });
    says(&cx, say!(is_each_part_right));
    says(&cx, "The first of 10 that came");
    says(&cx, "Thu 7 Jan 2027, 18:00");
}

#[test]
fn each_part_is_said_right_on_real_things_and_a_wrong_one_is_read_from_another_field() {
    let (mut cx, _) = opened(asked_of(a_sample()), "3");
    says(&cx, say!(it_has_none));
    press(&mut cx, "feeds-after");
    says(&cx, "The second of 10 that came");
    says(&cx, "Thu 14 Jan 2027, 18:00");
    open_list(&mut cx, "feeds-part-at");
    says(&cx, "DTSTART");
    assert!(!cx.has_text("SUMMARY"), "a title is no date");
    press(&mut cx, "feeds-part-at-1");
    says(&cx, "Thu 14 Jan 2027, 19:00");
    pick(&mut cx, "feeds-reads", 3);
    says(&cx, "Every hour");
    pick(&mut cx, "feeds-tells", 1);
    says(&cx, "#open-days");
    cx.simulate_input("feeds-name", "Hackland open days");
    press(&mut cx, "feeds-follow");
    let parts = Parts {
        at: "DTEND".into(),
        ..meetup().parts
    };
    assert_eq!(
        sent(&cx),
        [Op::Confirm {
            feed: 3,
            name: "Hackland open days".into(),
            parts,
            every: 60,
        }]
    );
    assert_eq!(
        cx.host().requests::<Submit<Chat>>(),
        [chat_contract::Op::Hear {
            channel_id: "open-days".into(),
            address: "@ducktape-industries/feeds/3".into(),
            on: true,
        }]
    );
}

#[test]
fn when_a_thing_was_made_is_asked_about_only_where_the_recipe_reads_it() {
    let asks = |created: &str| {
        let mut recipe = meetup();
        recipe.parts.created = created.into();
        let world = World {
            feeds: vec![a_feed(
                3,
                "meetup.com",
                read_from(Some(recipe)),
                State::Asked,
            )],
            ..asked_of(a_sample())
        };
        let (cx, _) = opened(world, "3");
        cx.has_text("Created")
    };
    assert!(!asks(""));
    assert!(asks("CREATED"));
}

#[test]
fn a_room_is_found_by_its_name_and_no_room_at_all_may_be_told() {
    let (mut cx, _) = opened(asked_of(a_sample()), "3");
    says(&cx, say!(no_room));
    open_list(&mut cx, "feeds-tells");
    cx.simulate_input("feeds-tells-search", "sh");
    cx.run_until_parked();
    says(&cx, "#shop");
    assert!(!cx.has_text("#open-days"), "{:?}", cx.texts());
    press(&mut cx, "feeds-tells-0");
    says(&cx, "#shop");
    pick(&mut cx, "feeds-tells", 0);
    press(&mut cx, "feeds-follow");
    assert!(cx.host().requests::<Submit<Chat>>().is_empty());
}

#[test]
fn a_feed_whose_room_may_not_be_told_is_followed_and_says_so() {
    let (mut cx, _) = opened(asked_of(a_sample()), "3");
    cx.host()
        .handle::<Submit<Chat>>(|_| Ok(refused("unauthorized", "only its owner renames it")));
    pick(&mut cx, "feeds-tells", 2);
    press(&mut cx, "feeds-follow");
    let told = cx.texts();
    let says_so = |said: &String| said.starts_with("It is followed, but #shop is not told of it");
    assert!(told.iter().any(says_so), "{told:?}");
}

#[test]
fn a_feed_never_followed_is_let_go_by_cancel() {
    let (mut cx, world) = opened(asked_of(a_sample()), "3");
    world.borrow_mut().feeds.clear();
    press(&mut cx, "feeds-cancel");
    assert_eq!(sent(&cx), [Op::Unfollow { feed: 3 }]);
    assert!(!cx.has_text(say!(is_each_part_right)), "{:?}", cx.texts());
}

#[test]
fn the_list_says_of_each_feed_when_it_was_read_or_what_keeps_it() {
    let host = || "api.github.com".to_owned();
    let failing = |why| {
        State::Failing(Kept {
            since: NOW - HOUR,
            why,
        })
    };
    let feeds = vec![
        followed(3, "Hackland open days", State::Following { trouble: None }),
        followed(
            4,
            "Outline issues",
            failing(Why::AskedToWait {
                host: host(),
                until: NOW + 3 * HOUR,
            }),
        ),
        followed(
            5,
            "Shop inventory",
            stopped(Why::Gone {
                host: "docs.google.com".into(),
                status: 404,
            }),
        ),
        followed(6, "Status", failing(Why::NoComputer)),
    ];
    let world = World {
        feeds,
        ..World::default()
    };
    let (cx, _) = opened(world, "");
    says(&cx, "Read 3 min ago");
    says(&cx, "Reads again at 15:00");
    says(&cx, "Stopped Thu 24 Dec");
    says(&cx, "Not read since 11:00");
}

#[test]
fn what_came_is_listed_with_what_moved_and_opens_at_its_service() {
    let world = World {
        feeds: vec![followed(
            3,
            "Hackland open days",
            State::Following { trouble: None },
        )],
        things: vec![
            held(9, open_day(14, 19), Some(open_day(14, 18))),
            held(7, open_day(7, 18), None),
        ],
        tells: vec![room("open-days", "open-days")],
        ..World::default()
    };
    let (mut cx, _) = opened(world, "3");
    says(&cx, "Meetup group, hackland-makerspace");
    says(&cx, "Read 3 min ago, every 15 minutes");
    says(&cx, "Tells #open-days");
    says(&cx, "Thu 14 Jan 2027, now 19:00. It was 18:00.");
    says(&cx, "Thu 7 Jan 2027, 18:00, Confirmed");
    press(&mut cx, "thing-9");
    says(&cx, "Every Thursday night");
    press(&mut cx, "Open on meetup.com");
    assert_eq!(cx.host().visited(LinkPlace::Here), [PAGE_AT_MEETUP]);
}

#[test]
fn a_stopped_feed_says_why_and_offers_what_helps() {
    let gone = Why::Gone {
        host: "docs.google.com".into(),
        status: 404,
    };
    let mut card = followed(3, "Shop inventory", stopped(gone));
    card.feed.things = 2;
    let world = World {
        feeds: vec![card],
        ..World::default()
    };
    let (mut cx, world) = opened(world, "3");
    says(&cx, "Stopped Thu 24 Dec, 10:00");
    says(
        &cx,
        "docs.google.com says there is nothing at this address any more. What came before is \
         still here.",
    );
    press(&mut cx, say!(read_now));
    assert_eq!(sent(&cx), [Op::Look { feed: 3 }]);
    moved(&mut cx, &world, |world| {
        world.feeds[0].feed.state = stopped(Why::PartGone {
            host: "docs.google.com".into(),
            part: feeds_contract::Part::At,
        });
    });
    assert!(cx.find("feed-read").is_none(), "{:?}", cx.texts());
    press(&mut cx, say!(check_parts));
    let again = Op::Again {
        feed: 3,
        address: None,
        recipe: None,
    };
    assert_eq!(sent(&cx).last(), Some(&again));
}

#[test]
fn a_feed_that_may_go_on_by_itself_offers_nothing_to_do() {
    let silent = State::Failing(Kept {
        since: NOW - HOUR,
        why: Why::ComputerSilent {
            node: vec![1; 32],
            since: NOW - HOUR,
        },
    });
    let world = World {
        feeds: vec![followed(3, "Outline issues", silent)],
        ..World::default()
    };
    let (cx, _) = opened(world, "3");
    says(&cx, "The computer that reads this has not answered.");
    for verb in ["feed-read", "feed-check", "feed-address"] {
        assert!(cx.find(verb).is_none(), "{verb}: {:?}", cx.texts());
    }
}

#[test]
fn one_look_that_did_not_read_shows_why_beside_when_it_last_did() {
    let trouble = Some(Why::NoAnswer {
        host: "meetup.com".into(),
        said: "it says 503, that it is in trouble itself".into(),
    });
    let world = World {
        feeds: vec![followed(3, "Open days", State::Following { trouble })],
        ..World::default()
    };
    let (cx, _) = opened(world, "3");
    says(&cx, "Read 3 min ago, every 15 minutes");
    let why = "meetup.com does not answer: it says 503, that it is in trouble itself.";
    says(&cx, why);
}

#[test]
fn an_unknown_service_is_shown_by_an_agent_that_is_asked() {
    let unknown = State::Unread(Why::Unknown {
        host: "tools.example.org".into(),
    });
    let world = World {
        feeds: vec![a_feed(3, "tools.example.org", read_from(None), unknown)],
        ..World::default()
    };
    let (mut cx, _) = opened(world, "3");
    cx.host().handle::<Asked<harness_contract::Contract>>(|_| {
        let helper = AskableAgent {
            agent: 21,
            name: "helper".into(),
        };
        Ok(harness_contract::Reply::Askable(page(vec![helper])))
    });
    cx.host()
        .handle::<Submit<Quickchat>>(|_| Ok(applied(abi::encode(&41u64))));
    says(
        &cx,
        "Nobody has shown this network how to read tools.example.org.",
    );
    pick(&mut cx, "feeds-ask-agent", 0);
    let asked = cx.host().requests::<Submit<Quickchat>>();
    let [quickchat_contract::Op::Ask { agent, blocks, .. }] = asked.as_slice() else {
        panic!("{asked:?}");
    };
    assert_eq!(*agent, 21);
    let said = format!("{blocks:?}");
    assert!(said.contains(MEETUP), "{said}");
    assert!(said.contains("feeds/3"), "{said}");
    says(&cx, say!(agent_was_asked_it_goes));
    assert!(cx.find("feeds-ask-agent").is_none(), "asked once");
    cx.host().runs(&[]);
    cx.run_until_parked();
    assert!(
        !cx.has_text(say!(agent_was_asked_it_goes)),
        "{:?}",
        cx.texts()
    );
}

#[test]
fn a_followed_feed_is_changed_and_stopped_from_its_settings() {
    let world = World {
        feeds: vec![followed(
            3,
            "Hackland open days",
            State::Following { trouble: None },
        )],
        tells: vec![room("open-days", "open-days")],
        ..World::default()
    };
    let (mut cx, world) = opened(world, "3");
    press(&mut cx, "feed-settings");
    assert!(cx.find("feed-rename").is_none(), "nothing was typed");
    cx.simulate_input("feed-name", "Open days");
    press(&mut cx, "feed-rename");
    let renamed = Op::Change {
        feed: 3,
        name: Some("Open days".into()),
        every: None,
    };
    pick(&mut cx, "feeds-reads", 5);
    let every_day = Op::Change {
        feed: 3,
        name: None,
        every: Some(1_440),
    };
    press(&mut cx, "Stop telling #open-days");
    let hears = cx.host().requests::<Submit<Chat>>();
    let is_told_no_more = matches!(
        hears.as_slice(),
        [chat_contract::Op::Hear { on: false, .. }]
    );
    assert!(is_told_no_more, "{hears:?}");
    press(&mut cx, "feed-stop");
    assert_eq!(sent(&cx), [renamed.clone(), every_day.clone()]);
    world.borrow_mut().feeds.clear();
    press(&mut cx, "feed-stop-yes");
    assert_eq!(sent(&cx), [renamed, every_day, Op::Unfollow { feed: 3 }]);
    assert!(cx.find("settings-title").is_none(), "{:?}", cx.texts());
}

#[test]
fn whoever_has_no_account_here_reads_and_changes_nothing() {
    let gone = Why::Gone {
        host: "docs.google.com".into(),
        status: 404,
    };
    let world = World {
        feeds: vec![followed(3, "Shop inventory", stopped(gone))],
        ..World::default()
    };
    let (cx, _) = opened_by(None, world, "3");
    says(&cx, "Stopped Thu 24 Dec, 10:00");
    for control in ["feeds-new", "feed-settings", "feed-address", "feed-read"] {
        assert!(cx.find(control).is_none(), "{control}: {:?}", cx.texts());
    }
}

#[test]
fn a_feed_picked_on_the_list_the_view_opened_on_is_a_visit_over_it() {
    let open_days = followed(3, "Hackland open days", State::Following { trouble: None });
    let world = World {
        feeds: vec![open_days],
        ..World::default()
    };
    let (mut cx, _) = seated(Some(18), world);
    press(&mut cx, "3");
    let steps = cx.host().requests::<HostNavigate>();
    assert_eq!(steps, [Navigation::Visit(b"3".to_vec())]);
}

#[test]
fn on_a_phone_one_page_stands_at_a_time_and_back_goes_to_the_one_under_it() {
    let world = World {
        feeds: vec![followed(
            3,
            "Hackland open days",
            State::Following { trouble: None },
        )],
        things: vec![held(7, open_day(7, 18), None)],
        ..World::default()
    };
    let (mut cx, _) = opened(world, "");
    cx.simulate_touch(true);
    cx.run_until_parked();
    press(&mut cx, "3");
    says(&cx, "Meetup group, hackland-makerspace");
    assert!(cx.find("feeds-rows").is_none(), "{:?}", cx.texts());
    press(&mut cx, "thing-7");
    says(&cx, "Every Thursday night");
    cx.simulate_back();
    cx.run_until_parked();
    says(&cx, "Meetup group, hackland-makerspace");
    press(&mut cx, "feeds-page-back");
    assert!(cx.find("feeds-rows").is_some(), "{:?}", cx.texts());
}

#[test]
fn a_link_that_names_no_feed_says_so_until_one_is_opened() {
    for touch in [false, true] {
        let open_days = followed(3, "Hackland open days", State::Following { trouble: None });
        let world = World {
            feeds: vec![open_days],
            ..World::default()
        };
        let (mut cx, _) = seated(Some(18), world);
        cx.simulate_touch(touch);
        cx.simulate_link_to_nothing("nowhere");
        press(&mut cx, "3");
        assert!(cx.find(design::OPENS_NOTHING).is_none(), "touch {touch}");
    }
}
