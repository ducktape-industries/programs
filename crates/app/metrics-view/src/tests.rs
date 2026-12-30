//! The metrics view against a fake host: a program that nobody fitted stands with all there is of it, a
//! figure with each thing it is of, one thing with how it went, yesterday with what moved most, and a
//! dashboard with its charts.
use std::cell::RefCell;
use std::rc::Rc;

use abi::open::Open;
use metrics_contract::{
    Chart, Charted, Compared, Contract, DAY, Dashboard, DashboardChange, Definition, Did, EVERY,
    Figure, From, HOUR, Kind, Line, Maker, Moved, Named, Of, Op, PageResponse, Query as Asks,
    Reply, Series, Source, Standing, Takes, Tongue, Trouble, Unit,
};
use view::methods::{
    ChainHeads, Head, HostBefore, HostNavigate, HostRoute, HostSession, Navigation, Query as Asked,
    Session, Submit,
};
use view::testing::{TestAppContext, applied};

use super::*;
use words::NOTHING;

mod dashboards;
mod ranges;

const NOW: u64 = 1_798_459_320_000;
const SHOP: &str = "acme/orders";
const OWNERS: u64 = 1;
const MADE: u32 = 2;
const KEY: &str = "00000000000000000000000000000000000000000000000000000000000000ab";

struct World {
    figures: Vec<Figure>,
    stand: Vec<Standing>,
    moved: Vec<Moved>,
    values: Vec<Option<u64>>,
    compared: Option<Compared>,
    dashboards: Vec<Dashboard>,
    changes: Vec<DashboardChange>,
    is_an_owner: bool,
}

type Shared = Rc<RefCell<World>>;

fn series(figure: &str, thing: &str) -> Series {
    Series {
        figure: figure.into(),
        thing: thing.into(),
    }
}

fn stands(figure: &str, thing: &str, newest: u64) -> Standing {
    Standing {
        series: series(figure, thing),
        read: NOW,
        newest: Some(newest),
        hour: Some(newest * 10),
        hour_a_week_before: None,
        day: Some(newest * 100),
        day_a_week_before: None,
    }
}

fn counted(figure: &str, title: &str, unit: Unit, of: Of, takes: Takes) -> Figure {
    Figure {
        figure: figure.into(),
        title: title.into(),
        meaning: format!("What {title} means."),
        also: Vec::new(),
        unit,
        of,
        takes,
        from: From::Computers,
        trouble: None,
        changed: None,
    }
}

fn kind(name: &str, title: &str) -> Kind {
    Kind {
        name: name.into(),
        title: title.into(),
        also: vec![Named {
            tag: "ko".into(),
            title: format!("{title} (ko)"),
        }],
    }
}

fn waiting() -> Figure {
    let source = Source {
        query: "{\"shops\": {}}".into(),
        at: "/shops/items/*/waiting".into(),
        thing: Some("/shops/items/*/name".into()),
        per: None,
    };
    let shops = Of::Things(kind("shop", "Shops"));
    let Definition { source, .. } = Definition {
        title: String::new(),
        meaning: String::new(),
        also: Vec::new(),
        unit: Unit::Count,
        of: shops.clone(),
        takes: Takes::Standing,
        source,
    };
    Figure {
        also: vec![Tongue {
            tag: "ko".into(),
            title: "밀린 주문".into(),
            meaning: "아직 보내지 않은 주문입니다.".into(),
        }],
        from: From::Asked {
            program: SHOP.into(),
            source,
            maker: Maker::Account(18),
            made: NOW - DAY,
            is_whole: true,
        },
        ..counted("17", "Orders waiting", Unit::Count, shops, Takes::Standing)
    }
}

fn yesterday(had_others: bool) -> Compared {
    let day = NOW / DAY * DAY - DAY;
    Compared { day, had_others }
}

fn a_world() -> World {
    let ops = || Of::Parts(kind("op", "Ops"));
    World {
        figures: vec![
            counted(
                "blocks-a-minute",
                "Saves a minute",
                Unit::Count,
                Of::Network,
                Takes::Mean,
            ),
            counted(
                "block-time",
                "Time by program",
                Unit::Microseconds,
                Of::Programs,
                Takes::Growing,
            ),
            counted("ops", "Ops done", Unit::Count, ops(), Takes::Growing),
            counted(
                "op-time",
                "Time an op takes",
                Unit::Microseconds,
                ops(),
                Takes::Mean,
            ),
            counted(
                "disk-free",
                "Free disk",
                Unit::Bytes,
                Of::Computers,
                Takes::Standing,
            ),
            counted(
                "placed-asks",
                "Asked of computers",
                Unit::Count,
                Of::Parts(kind("ask", "What it asks")),
                Takes::Growing,
            ),
            waiting(),
        ],
        stand: vec![
            stands("17", "Quay", 7),
            stands("block-time", SHOP, 20_000),
            stands("ops", "acme/orders place_order", 12),
            stands("op-time", "acme/orders place_order", 3_400),
            stands("blocks-a-minute", "", 60),
            stands("disk-free", KEY, 5 << 30),
            stands("placed-asks", &format!("{SHOP} http.open {KEY}"), 41),
        ],
        moved: Vec::new(),
        values: vec![Some(3), None, None, Some(9)],
        compared: Some(yesterday(true)),
        dashboards: Vec::new(),
        changes: Vec::new(),
        is_an_owner: false,
    }
}

fn page<T>(items: Vec<T>) -> PageResponse<Open<T>>
where
    Open<T>: std::convert::From<T>,
{
    PageResponse {
        height: 1,
        items: items.into_iter().map(Open::from).collect(),
        next: None,
    }
}

fn answer(world: &World, asked: Asks) -> Reply {
    let stand = world.stand.iter().cloned();
    match asked {
        Asks::Figures { .. } => Reply::Figures(page(world.figures.clone())),
        Asks::Figure { figure } => {
            let middle = counted(
                "op-time@50",
                "Time an op takes (50 of 100)",
                Unit::Microseconds,
                Of::Parts(kind("op", "Ops")),
                Takes::Spread,
            );
            Reply::Figure((figure == middle.figure).then(|| middle.into()))
        }
        Asks::Standings { figure, things, .. } => {
            let asked = |one: &Standing| {
                let is_it = things.is_empty() | things.contains(&one.series.thing);
                (one.series.figure == figure) & is_it
            };
            Reply::Standings(page(stand.filter(asked).collect()))
        }
        Asks::Program { program, .. } => {
            assert_eq!(program, SHOP);
            let is_its = |one: &Standing| {
                let is_asked = one.series.figure == "17";
                one.series.thing.starts_with(SHOP) | is_asked
            };
            Reply::Standings(page(stand.filter(is_its).collect()))
        }
        Asks::Lines { series, .. } => Reply::Lines(vec![Line {
            series: series[0].clone(),
            values: world.values.clone(),
        }]),
        Asks::Moved { .. } => Reply::Moved(page(world.moved.clone())),
        Asks::Compared => Reply::Compared(world.compared.clone().map(Open::from)),
        Asks::Dashboards { .. } => Reply::Dashboards(page(world.dashboards.clone())),
        Asks::DashboardChanges { .. } => Reply::DashboardChanges(page(world.changes.clone())),
        Asks::ChartLines { chart, .. } => {
            let line = |series: Series| Line {
                series,
                values: world.values.clone(),
            };
            let lines = match chart {
                Chart::Things { figure, things } if things.is_empty() => {
                    vec![line(series(&figure, ""))]
                }
                Chart::Things { figure, things } => {
                    let things = things.iter().map(|thing| series(&figure, thing));
                    things.map(line).collect()
                }
                Chart::Most { figure, .. } => {
                    let stand = stand.filter(|one| one.series.figure == figure);
                    stand.map(|one| line(one.series)).collect()
                }
            };
            Reply::Lines(lines)
        }
        other => panic!("the view asks metrics {other:?}"),
    }
}

fn called(account: u64) -> String {
    match account {
        18 => "mina".into(),
        40 => "attic".into(),
        other => panic!("nobody here is account {other}"),
    }
}

fn owned(world: &World, asked: ownership_contract::Query) -> ownership_contract::Reply {
    use ownership_contract::{Query, Reply};
    match asked {
        Query::Owners => Reply::Owners(Some(OWNERS)),
        Query::InGroup { group, account } => {
            assert_eq!((group, account), (OWNERS, 18));
            Reply::InGroup(world.is_an_owner)
        }
        other => panic!("the view asks ownership {other:?}"),
    }
}

fn seated(world: World) -> (TestAppContext, Shared) {
    seated_as(Some(18), world)
}

fn seated_as(account: Option<u64>, world: World) -> (TestAppContext, Shared) {
    let mut cx = TestAppContext::new();
    let world = Rc::new(RefCell::new(world));
    let host = cx.host();
    let of = world.clone();
    host.handle::<Asked<Contract>>(move |asked| Ok(answer(&of.borrow(), asked)));
    host.handle::<Asked<identity_contract::Contract>>(|asked| {
        if let identity_contract::Query::Resolve { references } = &asked {
            let are = references.iter().map(|_| Some(40)).collect();
            return Ok(identity_contract::Reply::Resolved(are));
        }
        let answer = identity_contract::mock::people(called, &asked);
        Ok(answer.unwrap_or_else(|| panic!("the view asks identity {asked:?}")))
    });
    let of = world.clone();
    host.handle::<Asked<ownership_contract::Contract>>(move |asked| Ok(owned(&of.borrow(), asked)));
    host.handle::<Submit<Contract>>(|op| match op {
        Op::MakeDashboard { .. } => Ok(applied(abi::encode(&MADE))),
        _ => Ok(applied(Vec::new())),
    });
    cx.open::<Metrics>();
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

fn opened(world: World, route: &str) -> TestAppContext {
    let (mut cx, _) = seated(world);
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

fn lines_asked(cx: &TestAppContext) -> Vec<Asks> {
    let asked = cx.host().requests::<Asked<Contract>>().into_iter();
    let lines = asked.filter(|asked| matches!(asked, Asks::Lines { .. }));
    lines.collect()
}

#[test]
fn a_route_names_the_page_it_opens() {
    for route in [
        Route::List,
        Route::Dashboard(2),
        Route::Figures,
        Route::Moved,
        Route::Program(SHOP.into()),
        Route::Figure("acme.orders:waiting".into()),
        Route::Thing("ops".into(), "acme/orders place_order".into()),
    ] {
        assert_eq!(route_of(&route.path()), Some(route));
    }
    assert_eq!(route_of("program"), None);
    assert_eq!(route_of("dashboard/speed"), None);
}

#[test]
fn a_program_nobody_fitted_stands_with_all_there_is_of_it() {
    let (mut cx, _) = seated(a_world());
    says(&cx, "Orders");
    says(&cx, "2 s a day");
    press(&mut cx, "metrics-program-acme/orders");
    for said in [
        "place_order",
        "1,200 a day",
        "120 in the last hour",
        "3.4 ms",
        "Quay",
    ] {
        says(&cx, said);
    }
    press(&mut cx, "metrics-known-ops-acme/orders place_order");
    says(&cx, "All there is of Orders");
    let steps = cx.host().requests::<HostNavigate>();
    let opened = ["program/acme/orders", "ops/acme/orders place_order"];
    let opened = opened.map(|place| Navigation::Visit(place.into()));
    assert_eq!(steps, opened);
}

#[test]
fn a_program_in_its_first_day_stands_with_the_longest_time_there_is_of_it() {
    for (hour, said) in [
        (Some(200_000), "200 ms in the last hour"),
        (None, "20 ms in five minutes"),
    ] {
        let mut world = a_world();
        for one in &mut world.stand {
            (one.hour, one.day) = (hour, None);
        }
        let (cx, _) = seated(world);
        says(&cx, said);
        assert!(!cx.has_text(NOTHING), "{:?}", cx.texts());
    }
}

#[test]
fn a_figure_of_the_whole_network_shows_how_it_went_at_once() {
    let mut cx = opened(a_world(), "blocks-a-minute");
    let noon = NOW / HOUR * HOUR;
    let most = design::moment(noon - 2 * DAY + 3 * EVERY, noon);
    says(&cx, &format!("Most 9, {most}"));
    let asked = |whole: u64, step: u64| Asks::Lines {
        series: vec![series("blocks-a-minute", "")],
        from: noon - whole,
        to: noon,
        step,
    };
    assert_eq!(lines_asked(&cx), [asked(2 * DAY, EVERY)]);
    press(&mut cx, "metrics-reach-1");
    assert_eq!(lines_asked(&cx)[1..], [asked(14 * DAY, HOUR)]);
    says(&cx, say!(each_point_is_an_hour));
}

#[test]
fn a_time_in_which_nothing_was_read_is_a_gap_and_no_zero() {
    let mut world = a_world();
    world.values = vec![None, None];
    let cx = opened(world, "17/Quay");
    says(&cx, say!(nothing_was_read_in_that_time));
    let mut world = a_world();
    world.stand[0].newest = None;
    world.stand[0].day = None;
    let cx = opened(world, "17");
    says(&cx, NOTHING);
}

#[test]
fn a_figure_says_who_made_it_and_why_it_is_not_read() {
    let mut world = a_world();
    if let Some(figure) = world.figures.last_mut() {
        figure.trouble = Some(Trouble {
            why: "no /shops there: it has /stores".into(),
            since: NOW - HOUR,
            is_resting: false,
        });
    }
    let cx = opened(world, "17");
    says(&cx, "mina made it of what acme/orders answers.");
    says(
        &cx,
        "Not read since 11:02 AM: no /shops there: it has /stores.",
    );
}

#[test]
fn a_figure_is_called_in_the_readers_language() {
    let (mut cx, _) = seated(a_world());
    cx.simulate_locale(&["ko"]);
    press(&mut cx, "metrics-by-figure");
    says(&cx, "밀린 주문");
    says(&cx, "Shops (ko)");
}

#[test]
fn a_computer_is_called_by_its_name() {
    let cx = opened(a_world(), "disk-free");
    says(&cx, "attic");
    says(&cx, "5 GB");
}

#[test]
fn what_a_program_does_on_a_computer_names_that_computer_too() {
    for route in ["placed-asks", "program/acme/orders"] {
        let cx = opened(a_world(), route);
        says(&cx, "http.open, attic");
    }
    let one = opened(a_world(), &format!("placed-asks/{SHOP} http.open {KEY}"));
    says(&one, "acme/orders http.open, attic");
}

#[test]
fn a_figure_is_found_by_a_part_of_its_name() {
    let (mut cx, _) = seated(a_world());
    press(&mut cx, "metrics-by-figure");
    cx.simulate_input("metrics-search", "WAIT");
    cx.run_until_parked();
    assert!(cx.find("metrics-figure-17").is_some());
    assert!(cx.find("metrics-figure-ops").is_none());
    cx.simulate_input("metrics-search", "nowhere");
    cx.run_until_parked();
    says(&cx, say!(nothing_found));
}

#[test]
fn yesterday_says_what_moved_and_from_what() {
    let (cx, _) = seated(a_world());
    says(&cx, say!(nothing_moved_far));
    let mut world = a_world();
    world.moved = vec![Moved {
        series: series("block-time", SHOP),
        day: NOW / DAY * DAY - DAY,
        value: 60_000_000,
        day_before: Some(2_000_000),
        week_before: None,
        change: 900_000,
    }];
    let (cx, _) = seated(world);
    says(&cx, "Time by program: acme/orders");
    says(&cx, "2 s the day before");
    says(&cx, "1 min");
}

#[test]
fn a_day_with_no_other_to_lay_it_beside_says_so_and_not_that_nothing_moved() {
    let read_on = |compared: Option<Compared>| {
        let world = World {
            compared,
            ..a_world()
        };
        seated(world).0
    };
    for compared in [None, Some(yesterday(false))] {
        let cx = read_on(compared);
        says(&cx, say!(nothing_to_compare_yet));
        says(&cx, say!(what_moved_shows_after_two_days));
        assert!(!cx.has_text(say!(nothing_moved_far)));
    }
    let last = yesterday(true);
    let at = |time: u64| view::design::moment(time, NOW);
    let (from, to) = (at(last.day), at(last.day + DAY));
    let cx = read_on(Some(last));
    says(&cx, say!(nothing_moved_far));
    says(&cx, &say!(nothing_was_far_from_to, from, to));
    assert!(!cx.has_text(say!(nothing_to_compare_yet)));
}

#[test]
fn a_page_a_link_landed_on_leads_to_the_list_it_stands_in() {
    for (route, row) in [
        ("moved", "metrics-figure-ops"),
        ("ops", "metrics-figure-ops"),
        ("program/acme/orders", "metrics-program-acme/orders"),
    ] {
        let (mut cx, _) = seated(a_world());
        cx.simulate_touch(true);
        cx.host().stream::<HostBefore>().send(true);
        cx.host().stream::<HostRoute>().send(route.into());
        cx.run_until_parked();
        press(&mut cx, "metrics-page-list");
        assert!(cx.find(row).is_some(), "{route}: {:?}", cx.texts());
    }
}

#[test]
fn back_from_one_thing_leads_to_the_page_it_was_opened_from() {
    let (mut cx, _) = seated(a_world());
    cx.simulate_touch(true);
    press(&mut cx, "metrics-program-acme/orders");
    press(&mut cx, "metrics-known-ops-acme/orders place_order");
    cx.simulate_back();
    cx.run_until_parked();
    says(&cx, "3.4 ms");
    assert!(cx.find("metrics-reaches").is_none());
}

#[test]
fn a_link_to_a_figure_that_is_none_says_so() {
    let cx = opened(a_world(), "99");
    says(&cx, say!(no_such_figure));
}

#[test]
fn a_link_opens_a_percentile_that_the_list_leaves_out() {
    let mut world = a_world();
    let middle = stands("op-time@50", "acme/orders place_order", 2_100);
    world.stand.push(middle);
    let cx = opened(world, "op-time@50");
    says(&cx, "Time an op takes (50 of 100)");
    says(&cx, "2.1 ms");
    let cx = opened(a_world(), "op-time@51");
    says(&cx, say!(no_such_figure));
}

#[test]
fn a_link_that_names_no_page_says_so_over_the_list_until_one_is_opened() {
    for touch in [false, true] {
        let mut cx = opened(a_world(), "program/acme/orders");
        cx.simulate_touch(touch);
        cx.simulate_link_to_nothing(OF_A_PROGRAM);
        press(&mut cx, "metrics-program-acme/orders");
        says(&cx, "3.4 ms");
        assert!(cx.find(design::OPENS_NOTHING).is_none(), "touch {touch}");
    }
}
