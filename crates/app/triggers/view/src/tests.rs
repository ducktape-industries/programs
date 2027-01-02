//! The triggers view against a fake host: each trigger says how it stands and who has the time it is
//! met, its limits and what crossed them read in the figures' own names and units, a time it was met
//! says what it was, and whoever may end one is asked twice.
use std::cell::RefCell;
use std::rc::Rc;

use abi::open::Later;
use metrics_contract::{Figure, From as ComesFrom, Kind, Of, Takes, Tongue, Unit};
use triggers_contract::{
    Asks, Contract, Crossing, Ended, Found, Is, Layer, MILLION, Op, Over, PageResponse, Part,
    Query, Question, Reply, Silent, Span, Stamp, Stood, Terms, Than, Trigger,
};
use view::methods::{ChainHeads, Head, HostNavigate, HostRoute, HostSession, Navigation, Session};
use view::prelude::{Query as Asked, Submit};
use view::sentence::Speech;
use view::testing::{TestAppContext, applied};

use super::*;

const MINUTE: u64 = 60_000;
const HOUR: u64 = 60 * MINUTE;
/// Friday 25 December 2026, 12:00.
const NOW: u64 = 1_798_200_000_000;
const OWNER: u64 = 18;
const ADA: u64 = 21;
const BO: u64 = 17;
const CY: u64 = 30;

const TALKS: &str = "acme/talks";
const WORDS: &str = "Orders wait and nobody takes them";
const WAITING: &str = "17";
const TAKEN: &str = "18";

struct World {
    triggers: Vec<Card>,
    firings: Vec<Firing>,
    crossings: Vec<Crossing>,
}

type Shared = Rc<RefCell<World>>;

fn stamp(by: u64, time: u64) -> Stamp {
    Stamp {
        by,
        height: 1,
        time,
    }
}

fn part(is: Is) -> Part {
    Part {
        figure: WAITING.into(),
        span: Span::Hour,
        is,
    }
}

fn watching(id: u64, words: &str) -> Card {
    let trigger = Trigger {
        id,
        terms: Terms {
            words: words.into(),
            why: "On an ordinary day no more than 6 wait.".into(),
            when: vec![
                part(Is::Over(Than::Number(20))),
                part(Is::Over(Than::ShareOf {
                    figure: TAKEN.into(),
                    millionths: MILLION / 2,
                })),
            ],
            things: Vec::new(),
            except: vec!["test-shop".into()],
            readings: 2,
            wake: vec![ADA, BO],
        },
        set: stamp(ADA, NOW - 5 * HOUR),
        in_place_of: None,
        ended: None,
        judged: NOW - 5 * MINUTE,
        stuck: None,
        absent: Vec::new(),
        firings: 0,
        open: None,
    };
    Card {
        trigger,
        last: None,
        silent: None,
        question: Later(None),
    }
}

fn asking(mut card: Card, layer: Layer, asks: Asks) -> Card {
    card.question = Later(Some(Question { layer, asks }));
    card
}

fn firing(n: u64, over: Option<Over>, found: Option<&str>) -> Firing {
    Firing {
        trigger: 7,
        n,
        since: NOW - 3 * HOUR,
        crossed: 2,
        still: u64::from(over.is_none()),
        holder: ADA,
        over,
        found: found.map(|what| Found {
            what: what.into(),
            at: stamp(ADA, NOW - HOUR),
        }),
        said: 1,
    }
}

fn met() -> Card {
    let mut card = watching(7, WORDS);
    (card.trigger.firings, card.trigger.open) = (2, Some(2));
    card.last = Some(firing(2, None, None));
    card
}

fn stood(value: u64, limit: u64) -> Stood {
    Stood { value, limit }
}

fn a_world(triggers: Vec<Card>) -> World {
    let back = Over::Back {
        time: NOW - 2 * HOUR,
    };
    let crossing = |thing: &str, back: Option<u64>| Crossing {
        thing: thing.into(),
        since: NOW - 3 * HOUR,
        stood: vec![stood(1_041, 20), stood(1_041, 45)],
        back,
    };
    World {
        triggers,
        firings: vec![
            firing(2, None, None),
            firing(1, Some(back), Some("The kiosk had lost its login")),
        ],
        crossings: vec![
            crossing("north-pier", Some(NOW - 2 * HOUR)),
            crossing("harbour-cafe", None),
        ],
    }
}

fn called(account: u64) -> String {
    let name = match account {
        OWNER => "eve",
        ADA => "ada",
        BO => "bo",
        CY => "cy",
        other => panic!("nobody here is account {other}"),
    };
    name.into()
}

fn a_figure(id: &str) -> Option<Figure> {
    let (title, korean) = match id {
        WAITING => ("Orders waiting", "기다리는 주문"),
        TAKEN => ("Orders taken", "받은 주문"),
        _ => return None,
    };
    Some(Figure {
        figure: id.into(),
        title: title.into(),
        meaning: String::new(),
        also: vec![Tongue {
            tag: "ko".into(),
            title: korean.into(),
            meaning: String::new(),
        }],
        unit: Unit::Count,
        of: Of::Things(Kind {
            name: "shops".into(),
            title: "Shops".into(),
            also: Vec::new(),
        }),
        takes: Takes::Standing,
        from: ComesFrom::Computers,
        trouble: None,
        changed: None,
    })
}

fn page<T>(items: Vec<T>) -> PageResponse<T> {
    PageResponse {
        height: 1,
        items,
        next: None,
    }
}

fn answer(world: &World, asked: Query) -> Reply {
    match asked {
        Query::Triggers { .. } => Reply::Triggers(page(world.triggers.clone()).map(From::from)),
        Query::Trigger { trigger } => {
            let mut triggers = world.triggers.iter();
            let card = triggers.find(|card| card.trigger.id == trigger).cloned();
            Reply::Trigger(card.map(From::from))
        }
        Query::Firings { trigger, .. } => {
            let firings = world.firings.iter();
            let firings = firings.filter(|firing| Some(firing.trigger) == trigger);
            Reply::Firings(page(firings.cloned().collect()).map(From::from))
        }
        Query::Firing { firing, .. } => {
            let mut firings = world.firings.iter();
            Reply::Firing(firings.find(|one| one.n == firing).cloned().map(From::from))
        }
        Query::Crossings { .. } => Reply::Crossings(page(world.crossings.clone()).map(From::from)),
        other => panic!("the view asks triggers {other:?}"),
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
    host.handle::<Asked<metrics_contract::Contract>>(|asked| match asked {
        metrics_contract::Query::Figure { figure } => {
            let figure = a_figure(&figure).map(From::from);
            Ok(metrics_contract::Reply::Figure(figure))
        }
        other => panic!("the view asks metrics {other:?}"),
    });
    host.handle::<Asked<identity_role::Contract>>(|asked| {
        let answer = identity_role::mock::people(called, &asked);
        Ok(answer.unwrap_or_else(|| panic!("the view asks identity {asked:?}")))
    });
    host.handle::<Submit<Contract>>(|_| Ok(applied(Vec::new())));
    host.fills(messaging_trait::NAME, Some(TALKS));
    cx.open::<Triggers>();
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

fn opened_by(account: u64, world: World, route: &str) -> TestAppContext {
    let (mut cx, _) = seated(Some(account), world);
    cx.host().stream::<HostRoute>().send(route.into());
    cx.run_until_parked();
    cx
}

fn press(cx: &mut TestAppContext, name: &str) {
    cx.simulate_click(name);
    cx.run_until_parked();
}

#[track_caller]
fn says(cx: &TestAppContext, text: &str) {
    assert!(cx.has_text(text), "{text:?} is not among {:?}", cx.texts());
}

#[test]
fn a_route_names_the_page_it_opens() {
    for route in [
        Route::List,
        Route::Trigger(7),
        Route::Firing((7, 2)),
        Route::Talk((7, 2)),
    ] {
        assert_eq!(route_of(&route.path()), Some(route));
    }
    for nothing in ["07", "7-", "7/talk", "7-2/other"] {
        assert_eq!(route_of(nothing), None, "{nothing}");
    }
}

#[test]
fn the_list_says_how_each_stands_and_who_has_one_that_is_met() {
    let mut refused = watching(5, "A disk is nearly full");
    refused.trigger.judged = NOW - HOUR;
    refused.silent = Some(Silent::Refused {
        why: "it took too long".into(),
    });
    let mut fresh = watching(4, "A computer tells nothing");
    (fresh.trigger.set.time, fresh.trigger.judged) = (NOW - MINUTE, NOW - MINUTE);
    let mut unread = watching(3, "Nothing is sent any more");
    unread.trigger.judged = NOW - 2 * HOUR;
    unread.silent = Some(Silent::Unread {
        figure: WAITING.into(),
        why: "no program acme/orders runs here".into(),
    });
    let quiet = watching(8, "Answers cost twice what they did");
    let triggers = vec![quiet, met(), refused, fresh, unread];
    let cx = opened_by(CY, a_world(triggers), "");
    says(&cx, "Since 9:00 AM · Sent to ada");
    says(&cx, "Not judged since 11:00 AM");
    says(&cx, "Not judged since 10:00 AM");
    says(&cx, say!(judged_from_the_next_reading));
    let texts = cx.texts();
    let at = |said: &str| texts.iter().position(|text| text.contains(said));
    assert!(
        at(WORDS) < at("Answers cost"),
        "one that is met is not first: {texts:?}"
    );
}

#[test]
fn each_question_stands_over_what_answers_it_and_one_nobody_asks_says_so() {
    const DISK: &str = "A disk is nearly full";
    const OLD: &str = "Set before there were questions";
    let disk = asking(watching(8, DISK), Layer::Node, Asks::Room);
    let waits = asking(met(), Layer::Program, Asks::InTime);
    let cx = opened_by(CY, a_world(vec![watching(4, OLD), disk, waits]), "");
    let texts = cx.texts();
    let at = |said: &str| {
        let at = texts.iter().position(|text| text == said);
        at.unwrap_or_else(|| panic!("{said:?} is not among {texts:?}"))
    };
    let in_order = [
        say!(met_now),
        WORDS,
        say!(the_programs),
        say!(it_is_met_above),
        say!(the_app),
        say!(a_devices_room_stays_on_it),
        say!(the_computers),
        DISK,
        say!(the_workspace),
        say!(other_triggers),
        OLD,
    ];
    let places = in_order.map(at);
    assert!(places.is_sorted(), "{places:?} of {texts:?}");
    let asked_by_nobody = say!(no_trigger_watches_this);
    let gaps = texts.iter().filter(|text| *text == asked_by_nobody);
    assert_eq!(gaps.count(), 16 - 3, "{texts:?}");
}

#[test]
fn a_trigger_says_its_limits_in_its_figures_words() {
    let mut card = asking(met(), Layer::Program, Asks::InTime);
    card.trigger.absent = vec!["harbour-kiosk".into()];
    let cx = opened_by(CY, a_world(vec![card]), "7");
    says(&cx, "Programs · Is it in time?");
    says(&cx, "There is no value for harbour-kiosk now.");
    says(&cx, "Orders waiting, over an hour");
    says(&cx, "over 20");
    says(&cx, "over 50% of Orders taken");
    says(&cx, "For 2 readings in a row, five minutes apart.");
    says(&cx, "Each one there is, by itself, but not test-shop");
    says(&cx, "ada, or else bo");
    says(&cx, "The kiosk had lost its login");
    says(&cx, "9:00 AM to 10:00 AM");
}

#[test]
fn what_is_told_of_each_computer_apart_is_said_with_the_short_of_its_key() {
    let computer = "ab".repeat(32);
    let thing = words::thing(None, &format!("acme/orders http.open {computer}"), |_| {
        panic!("it is no account")
    });
    let short = view::design::short_hex(&computer);
    assert_eq!(thing, format!("acme/orders http.open, {short}"));
}

#[test]
fn one_whose_figure_ended_says_that_it_watches_nothing() {
    let mut card = watching(9, "A disk is nearly full");
    card.trigger.terms.when[0].figure = "19".into();
    card.trigger.judged = NOW - 3 * HOUR;
    card.silent = Some(Silent::Ended {
        figure: "19".into(),
    });
    let cx = opened_by(CY, a_world(vec![card]), "9");
    says(&cx, "Not judged since 9:00 AM");
    says(&cx, &say!(its_figure_ended, figure = "Figure 19"));
}

#[test]
fn one_that_is_met_says_as_well_why_it_is_judged_no_more() {
    let mut card = met();
    card.silent = Some(Silent::Unread {
        figure: TAKEN.into(),
        why: "no program acme/orders runs here.".into(),
    });
    let cx = opened_by(CY, a_world(vec![card]), "7");
    says(&cx, "Since 9:00 AM · Sent to ada");
    says(
        &cx,
        "Orders taken is not read now, so nothing is judged by it: no program acme/orders runs here.",
    );
    says(&cx, "Judged last 11:55 AM");
}

#[test]
fn what_crossed_reads_against_the_limit_of_then() {
    let mut cx = opened_by(CY, a_world(vec![met()]), "7");
    press(&mut cx, "time-2");
    says(&cx, "Since 9:00 AM · Sent to ada");
    says(&cx, "harbour-cafe");
    says(
        &cx,
        "Orders waiting, over an hour: 1,041, over 20, over 50% of Orders taken (45)",
    );
    says(&cx, "Back since 10:00 AM");
    says(&cx, "ada writes it down once it is known.");
}

#[test]
fn a_figure_is_called_in_its_readers_language() {
    let figure = a_figure(WAITING).expect("it is a figure");
    assert_eq!(words::title(&figure), "Orders waiting");
    let korean = Speech::brought("ko").saying(|| words::title(&figure).to_owned());
    assert_eq!(korean, "기다리는 주문");
}

#[test]
fn a_time_that_is_over_says_what_it_was() {
    let mut cx = opened_by(CY, a_world(vec![met()]), "7-1");
    says(&cx, "9:00 AM to 10:00 AM, everything is back");
    says(&cx, "The kiosk had lost its login");
    says(&cx, "Written by ada, 11:00 AM");
    press(&mut cx, "trigger-talk-about");
    assert!(cx.find("trigger-talk").is_some());
}

#[test]
fn whoever_set_it_whom_it_wakes_and_an_owner_may_end_it() {
    for account in [ADA, BO, OWNER] {
        let mut cx = opened_by(account, a_world(vec![met()]), "7");
        press(&mut cx, "trigger-end");
        assert!(cx.host().requests::<Submit<Contract>>().is_empty());
        press(&mut cx, "trigger-end-yes");
        let sent = cx.host().requests::<Submit<Contract>>();
        assert_eq!(sent, [Op::End { trigger: 7 }], "account {account}");
    }
    let cx = opened_by(CY, a_world(vec![met()]), "7");
    assert!(cx.find("trigger-end").is_none());
}

#[test]
fn one_that_ended_says_who_ended_it_and_leads_to_the_one_in_its_place() {
    let mut old = watching(7, WORDS);
    old.trigger.ended = Some(Ended {
        at: stamp(OWNER, NOW - HOUR),
        replaced_by: Some(9),
    });
    let new = watching(9, "Orders wait for an hour");
    let mut cx = opened_by(ADA, a_world(vec![new, old]), "7");
    says(&cx, "Ended by eve, 11:00 AM");
    assert!(cx.find("trigger-end").is_none());
    press(&mut cx, "trigger-other");
    let steps = cx.host().requests::<HostNavigate>();
    assert!(
        matches!(steps.last(), Some(Navigation::Visit(place)) if place == b"9"),
        "{steps:?}"
    );
}

#[test]
fn back_on_a_phone_goes_from_the_time_to_the_trigger_and_to_the_list() {
    let (mut cx, _) = seated(Some(ADA), a_world(vec![met()]));
    cx.simulate_touch(true);
    cx.run_until_parked();
    press(&mut cx, "7");
    press(&mut cx, "time-2");
    says(&cx, WORDS);
    for place in ["7", ""] {
        cx.simulate_back();
        cx.run_until_parked();
        let steps = cx.host().requests::<HostNavigate>();
        let to = Navigation::Replace(place.into());
        assert_eq!(steps.last(), Some(&to));
    }
}

#[test]
fn a_link_to_nothing_here_says_so_until_another_is_opened() {
    for touch in [false, true] {
        let (mut cx, _) = seated(Some(ADA), a_world(vec![met()]));
        cx.simulate_touch(touch);
        cx.simulate_link_to_nothing("nowhere");
        press(&mut cx, "7");
        assert!(cx.find(design::OPENS_NOTHING).is_none(), "touch {touch}");
    }
}

#[test]
fn with_none_it_says_how_one_comes_to_be() {
    let cx = opened_by(ADA, a_world(Vec::new()), "");
    says(&cx, say!(nothing_is_watched_yet));
    says(&cx, say!(tell_an_agent_to_notice));
}
