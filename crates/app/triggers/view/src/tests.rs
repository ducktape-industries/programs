//! The triggers view against a fake host: each trigger says how it stands and who has the time it is
//! met, its limits and what crossed them read in the figures' own names and units, a time it was met
//! says what it was, and whoever may end one is asked twice.
use std::cell::RefCell;
use std::rc::Rc;

use abi::open::Later;
use metrics_contract::{Figure, From as ComesFrom, Kind, Of, Takes, Tongue, Unit};
use triggers_contract::{
    Asks, Card, Contract, Crossing, Ended, Filed, Found, Is, Layer, Line, MILLION, Met, Op, Over,
    PageRequest, PageResponse, PageRows, Part, Query, Question, Reply, Silent, Span, Stamp, Stood,
    Stopped, Terms, Than, Trigger,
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
const FINN: u64 = 31;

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
        filed: Later(None),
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
        FINN => "finn",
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

fn line(card: &Card) -> Line {
    let trigger = &card.trigger;
    Line {
        trigger: trigger.id,
        words: trigger.terms.words.clone(),
        group: card.filed.0.as_ref().and_then(|filed| filed.group.clone()),
        question: card.question.0,
        when: trigger.terms.when.clone(),
        wake: trigger.terms.wake.clone(),
        set: trigger.set.time,
        met: card
            .last
            .as_ref()
            .filter(|last| last.over.is_none())
            .map(|last| Met {
                n: last.n,
                since: last.since,
                holder: last.holder,
            }),
        stopped: card.silent.clone().map(|why| Stopped {
            why,
            judged: trigger.judged,
        }),
    }
}

fn answer(world: &World, asked: Query) -> Reply {
    match asked {
        Query::Listed { page } => {
            let scope = PageRequest::scope_of(&"listed");
            let after = page
                .open(&scope)
                .expect("listed cursor")
                .map(|cursor| u64::from_be_bytes(cursor.after.try_into().expect("trigger key")));
            let mut items: Vec<_> = world
                .triggers
                .iter()
                .filter(|card| card.trigger.ended.is_none())
                .filter(|card| after.is_none_or(|after| card.trigger.id < after))
                .collect();
            items.sort_unstable_by_key(|card| std::cmp::Reverse(card.trigger.id));
            let limit = usize::try_from(page.limit()).unwrap_or(usize::MAX);
            let end = limit.min(items.len());
            let next = (end < items.len()).then(|| {
                let after = items[end - 1].trigger.id.to_be_bytes().to_vec();
                abi::encode(&(0u64, scope, after))
            });
            let items = items
                .into_iter()
                .take(end)
                .map(|card| line(card).into())
                .collect();
            Reply::Listed(PageRows { items, next })
        }
        Query::Judged { triggers } => {
            let judged = triggers.into_iter().map(|id| {
                let trigger = world.triggers.iter().find(|card| card.trigger.id == id);
                let stands = trigger.filter(|card| card.trigger.ended.is_none());
                (id, stands.map(|card| card.trigger.judged))
            });
            Reply::Judged(judged.collect())
        }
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
fn all_pages_count_without_drawing_all_rows_or_reading_every_check() {
    let mut triggers = Vec::new();
    for id in 1..=200 {
        let mut card = watching(id, &format!("Freezer {id:03}"));
        card.filed = Later(Some(Filed {
            group: Some("North wing".into()),
            before: None,
            at: stamp(ADA, NOW),
        }));
        triggers.push(card);
    }
    let (mut cx, _) = seated(Some(CY), a_world(triggers));
    cx.simulate_resize(1064., 844.);
    cx.simulate_range("triggers-rows", 0..4);
    cx.run_until_parked();
    says(&cx, "200 triggers");
    assert!(cx.find("200").is_none());
    let asked = cx.host().requests::<Asked<Contract>>();
    assert_eq!(
        asked
            .iter()
            .filter(|query| matches!(query, Query::Listed { .. }))
            .count(),
        4
    );
    assert!(
        asked
            .iter()
            .any(|query| { matches!(query, Query::Judged { triggers } if triggers == &[1, 2, 3]) })
    );
    cx.simulate_range("triggers-rows", 198..201);
    cx.run_until_parked();
    says(&cx, "Freezer 200");
    let asked = cx.host().requests::<Asked<Contract>>();
    assert!(asked.iter().any(|query| {
        matches!(query, Query::Judged { triggers } if triggers == &[198, 199, 200])
    }));
    assert!(asked.iter().all(|query| match query {
        Query::Judged { triggers } => triggers.len() <= 32,
        _ => true,
    }));
    press(&mut cx, "200");
    says(&cx, "North wing / Trigger #200");
    assert!(!cx.has_text("Checked"));
    press(&mut cx, "triggers-close");
    says(&cx, "Checked");
    let checked_asks = |cx: &TestAppContext| {
        cx.host()
            .requests::<Asked<Contract>>()
            .iter()
            .filter(|query| matches!(query, Query::Judged { .. }))
            .count()
    };
    cx.simulate_resize(740., 844.);
    cx.run_until_parked();
    assert!(!cx.has_text("Checked"));
    let before = checked_asks(&cx);
    cx.simulate_range("triggers-rows", 1..4);
    cx.run_until_parked();
    assert_eq!(checked_asks(&cx), before);
    cx.simulate_resize(1064., 844.);
    cx.run_until_parked();
    says(&cx, "Checked");
    assert!(checked_asks(&cx) > before);
}

#[test]
fn a_folded_group_still_says_what_is_wrong_and_search_restores_its_fold() {
    let filed = Later(Some(Filed {
        group: Some("Cold storage".into()),
        before: None,
        at: stamp(ADA, NOW),
    }));
    let mut alert = met();
    alert.filed = filed.clone();
    // An alert with a stopped check belongs to the alert count only.
    alert.silent = Some(Silent::Refused {
        why: "No reading".into(),
    });
    let mut stopped = watching(9, "Unanswered checks");
    stopped.silent = alert.silent.clone();
    stopped.filed = filed;
    stopped.trigger.terms.wake = vec![ADA, FINN];
    let ungrouped = watching(8, "Temperature is rising");
    let (mut cx, _) = seated(Some(CY), a_world(vec![alert, stopped, ungrouped]));
    cx.simulate_resize(1064., 844.);
    press(&mut cx, "triggers-by-group");
    says(&cx, "Cold storage");
    says(&cx, "1 alert");
    says(&cx, "1 not checking");
    assert!(cx.find("7").is_none());
    assert!(cx.find("9").is_none());
    assert!(cx.find("8").is_some());
    cx.simulate_input("triggers-search", "cold storage #9 unanswered");
    cx.run_until_parked();
    assert!(cx.find("9").is_some());
    press(&mut cx, "triggers-group-Cold storage");
    assert!(cx.find("9").is_none());
    cx.simulate_input("triggers-search", "orders taken FINN");
    cx.run_until_parked();
    says(&cx, "1 of 3");
    says(&cx, "1 of 2");
    assert!(cx.find("9").is_some());
    assert!(cx.find("8").is_none());
    press(&mut cx, "triggers-clear");
    assert!(cx.find("9").is_none());
    assert!(cx.find("8").is_some());
    press(&mut cx, "triggers-by-status");
    assert!(cx.find("9").is_some());
}

#[test]
fn going_back_to_the_phone_list_keeps_the_search() {
    let mut cards = Vec::new();
    for id in 1..=40 {
        let title = if id % 2 == 0 { "Freezer" } else { "Battery" };
        cards.push(watching(id, &format!("{title} {id:02}")));
    }
    let (mut cx, _) = seated(Some(CY), a_world(cards));
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.simulate_input("triggers-search", "freezer");
    cx.run_until_parked();
    assert!(cx.find("triggers-page-heading").is_some());
    says(&cx, "20 of 40");
    cx.simulate_range("triggers-rows", 15..20);
    cx.run_until_parked();
    press(&mut cx, "30");
    says(&cx, "Freezer 30");
    cx.simulate_back();
    cx.run_until_parked();
    says(&cx, "20 of 40");
    assert!(cx.find("31").is_none());
    assert!(
        cx.host()
            .requests::<Asked<Contract>>()
            .iter()
            .all(|asked| { !matches!(asked, Query::Judged { .. }) })
    );
}

#[test]
fn another_grouping_or_search_is_read_from_the_top() {
    let cards = (1..=200)
        .map(|id| {
            let kind = if id % 2 == 0 { "Freezer" } else { "Battery" };
            watching(id, &format!("{kind} {id:03}"))
        })
        .collect();
    let (mut cx, _) = seated(Some(CY), a_world(cards));
    cx.simulate_resize(1064., 844.);
    // The pane's tab names the page, so the list carries no heading of its own under a pointer.
    assert!(cx.find("triggers-page-heading").is_none());
    // So far down that the rows at the top are no longer drawn.
    cx.simulate_range("triggers-rows", 150..155);
    cx.run_until_parked();
    assert!(cx.find("triggers-watching").is_none());
    press(&mut cx, "triggers-by-group");
    assert!(cx.find("triggers-ungrouped").is_some());
    cx.simulate_range("triggers-rows", 150..155);
    cx.run_until_parked();
    assert!(cx.find("triggers-ungrouped").is_none());
    // Half of them, so the search leaves a long list that the old place would still be inside.
    cx.simulate_input("triggers-search", "freezer");
    cx.run_until_parked();
    assert!(cx.find("triggers-ungrouped").is_some());
}

#[test]
fn a_trigger_says_its_limits_in_its_figures_words() {
    let mut card = asking(met(), Layer::Program, Asks::InTime);
    card.trigger.absent = vec!["harbour-kiosk".into()];
    let cx = opened_by(CY, a_world(vec![card]), "7");
    says(&cx, "Programs · Is it in time?");
    says(&cx, "There is no value for harbour-kiosk now.");
    says(&cx, "Orders waiting [1h]");
    says(&cx, "> 20");
    says(&cx, "> 50% of Orders taken");
    says(&cx, "2 readings in a row");
    says(&cx, "Every 5 minutes");
    says(&cx, "Shops, each by itself, but not test-shop");
    says(&cx, "ada → bo");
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
    says(&cx, "Not checking");
    says(&cx, "Last checked 9:00 AM");
    says(&cx, &say!(its_figure_ended, figure = "Figure 19"));
}

#[test]
fn a_trigger_that_never_checked_does_not_use_its_set_time_as_a_check() {
    let mut card = watching(9, "A disk is nearly full");
    card.trigger.judged = card.trigger.set.time;
    card.silent = Some(Silent::Refused {
        why: "No reading".into(),
    });
    let cx = opened_by(CY, a_world(vec![card]), "9");
    says(&cx, "Not checking");
    says(&cx, "Never checked");
    assert!(!cx.has_text("Last checked 7:00 AM"));
}

#[test]
fn one_that_is_met_says_as_well_why_it_is_judged_no_more() {
    let mut card = met();
    card.silent = Some(Silent::Unread {
        figure: TAKEN.into(),
        why: "no program acme/orders runs here.".into(),
    });
    let cx = opened_by(CY, a_world(vec![card]), "7");
    says(&cx, "Alert since 9:00 AM");
    says(&cx, "Last notified");
    says(
        &cx,
        "Orders taken is not read now, so nothing is judged by it: no program acme/orders runs here.",
    );
    says(&cx, "Last checked 11:55 AM");
}

#[test]
fn what_crossed_reads_against_the_limit_of_then() {
    let mut cx = opened_by(CY, a_world(vec![met()]), "7");
    press(&mut cx, "time-2");
    says(&cx, "First qualifying reading");
    says(&cx, "9:00 AM");
    says(&cx, "Alert since 9:00 AM");
    says(&cx, "Last notified");
    says(&cx, "harbour-cafe");
    says(
        &cx,
        "Orders waiting, over an hour: 1,041, over 20, over 50% of Orders taken (45)",
    );
    says(&cx, "Back since 10:00 AM");
    says(&cx, "ada hasn’t recorded a finding yet.");
}

#[test]
fn a_figure_is_called_in_its_readers_language() {
    let figure = a_figure(WAITING).expect("it is a figure");
    assert_eq!(words::title(&figure), "Orders waiting");
    let korean = Speech::brought("ko").saying(|| words::title(&figure).to_owned());
    assert_eq!(korean, "기다리는 주문");
}

#[test]
fn a_figure_that_is_gone_is_called_by_its_number() {
    let mut gone = part(Is::Over(Than::Number(20)));
    gone.figure = "17".into();
    let (name, limit) = words::test(&gone, false, |_| None);
    assert_eq!((name.as_str(), limit.as_str()), ("Figure 17 [1h]", "> 20"));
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
