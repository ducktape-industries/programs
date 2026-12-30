//! Dashboards: charts beside each other that anybody lays out, each change with who made it and what stood there.
use super::*;
use crate::shelf::SWEPT_AT_ONCE;
use crate::state::CHANGES;

const PACE: &str = "blocks-a-minute";
const BUSY: &str = "block-time";

fn of(figure: &str, things: &[&str]) -> Chart {
    Chart::Things {
        figure: figure.into(),
        things: things.iter().map(|thing| (*thing).into()).collect(),
    }
}

fn most(figure: &str, how_many: u8) -> Chart {
    let figure = figure.into();
    Chart::Most { figure, how_many }
}

fn counting(world: World) -> World {
    let told = |so_far| {
        tells(&[
            (Some(SHOP), None, Counted::BlockTime, so_far),
            (Some("acme/wiki"), None, Counted::BlockTime, so_far),
            (Some(SHOP), Some("place_order"), Counted::Ops, so_far),
            (Some("acme/orders-old"), Some("ship"), Counted::Ops, so_far),
        ])
    };
    world.submit(HERE, &told(1)).unwrap();
    world.rounds(1);
    world.submit(HERE, &told(2)).unwrap();
    world
}

impl World {
    fn dashboards(&self) -> Vec<Dashboard> {
        let page = PageRequest::first(10);
        match self.ask(&Query::Dashboards { page }).unwrap() {
            Reply::Dashboards(all) => {
                let all = all.items.into_iter();
                all.map(|one| one.read().unwrap()).collect()
            }
            other => panic!("Dashboards answers dashboards: {other:?}"),
        }
    }

    fn dashboard(&self, dashboard: u32) -> Option<Dashboard> {
        match self.ask(&Query::Dashboard { dashboard }).unwrap() {
            Reply::Dashboard(one) => one.map(|one| one.read().unwrap()),
            other => panic!("Dashboard answers one: {other:?}"),
        }
    }

    fn order(&self, dashboard: u32) -> Vec<u32> {
        let charts = self.dashboard(dashboard).unwrap().charts.into_iter();
        charts.map(|chart| chart.number).collect()
    }

    fn changes(&self, dashboard: u32) -> Vec<DashboardChange> {
        let page = PageRequest::first(10);
        let asked = Query::DashboardChanges { dashboard, page };
        match self.ask(&asked).unwrap() {
            Reply::DashboardChanges(all) => {
                let all = all.items.into_iter();
                all.map(|one| one.read().unwrap()).collect()
            }
            other => panic!("DashboardChanges answers changes: {other:?}"),
        }
    }

    fn kept_changes(&self, dashboard: u32) -> usize {
        let chain = self.chain.borrow();
        let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
        let of_it = CHANGES.prefix_of(&dashboard);
        CHANGES.scan(&ctx, of_it).unwrap().len()
    }

    fn makes_dashboard(&self, key: &[u8], title: &str) -> u32 {
        let make = Op::MakeDashboard {
            title: title.to_owned(),
            charts: Vec::new(),
        };
        abi::decode(&self.submit(key, &make).unwrap()).unwrap()
    }

    fn puts_chart(&self, key: &[u8], on: u32, chart: Chart, before: Option<u32>) -> u32 {
        let put = Op::PutChart {
            dashboard: on,
            chart,
            before,
        };
        abi::decode(&self.submit(key, &put).unwrap()).unwrap()
    }

    fn drawn(&self, chart: Chart, from: u64, to: u64) -> Result<Vec<String>, Error> {
        let asked = Query::ChartLines {
            chart,
            from,
            to,
            step: EVERY,
        };
        self.ask(&asked).map(|drawn| match drawn {
            Reply::Lines(lines) => {
                let lines = lines.into_iter();
                lines.map(|line| line.series.thing).collect()
            }
            other => panic!("ChartLines answers lines: {other:?}"),
        })
    }
}

#[test]
fn a_new_network_has_one_in_its_first_round_and_every_chart_of_it_draws() {
    let world = network();
    assert_eq!(world.dashboards(), []);
    let round = Op::Work { work: Work::Round };
    world.submit(OTHER, &round).unwrap();
    world.rounds(2);
    let all = world.dashboards();
    assert_eq!(all.len(), 1, "one, however many rounds: {all:?}");
    let speed = &all[0];
    assert_eq!((speed.dashboard, speed.maker), (1, None));
    assert!(speed.also.iter().any(|also| also.tag == "ko"));
    assert!(speed.charts.len() > 3);
    let now = world.now();
    for one in &speed.charts {
        let drawn = world.drawn(one.chart.clone(), now - HOUR, now);
        assert!(drawn.is_ok(), "{one:?}: {drawn:?}");
    }
    let title = "How fast it goes".to_owned();
    let rename = Op::RenameDashboard {
        dashboard: 1,
        title: title.clone(),
    };
    world.submit(OTHER, &rename).unwrap();
    let named = world.dashboard(1).unwrap();
    assert_eq!(
        (named.title, named.also),
        (title, Vec::new()),
        "somebody's own words stay as they are in every language"
    );
    let from = speed.title.clone();
    let renamed = world.changes(1).remove(0).did;
    assert_eq!(renamed, Did::Renamed { from: from.clone() });
    let back = Op::RenameDashboard {
        dashboard: 1,
        title: from,
    };
    world.submit(MAKER, &back).unwrap();
    let named = world.dashboard(1).unwrap();
    assert_eq!(&named, speed, "put back, it is worded in every language");
}

#[test]
fn whatever_anybody_changed_says_who_did_it_and_is_put_back_by_what_it_says() {
    let world = counting(network());
    let on = world.makes_dashboard(MAKER, "Morning");
    let maker = world.dashboard(on).unwrap().maker.unwrap();
    assert_eq!(on, 2, "the first is the one that comes with metrics");
    let first = world.puts_chart(MAKER, on, of(PACE, &[]), None);
    let second = world.puts_chart(MAKER, on, most(BUSY, 4), None);
    let third = world.puts_chart(MAKER, on, of(BUSY, &[SHOP]), Some(second));
    let laid_out = [first, third, second];
    assert_eq!(world.order(on), laid_out);
    let moves = |before| Op::MoveChart {
        dashboard: on,
        number: first,
        before,
    };
    world.submit(OTHER, &moves(None)).unwrap();
    assert_eq!(world.order(on), [third, second, first]);
    let moved = world.changes(on).remove(0);
    let Did::Moved { chart, before } = moved.did else {
        panic!("the newest change moved a chart: {moved:?}");
    };
    assert_eq!((chart.number, before), (first, Some(third)));
    assert_ne!(moved.by, maker);
    world.submit(MAKER, &moves(before)).unwrap();
    assert_eq!(world.order(on), laid_out);
    let so_far = world.changes(on).len();
    for stays in [Some(third), Some(first)] {
        world.submit(MAKER, &moves(stays)).unwrap();
    }
    assert_eq!(world.changes(on).len(), so_far, "nothing moved");
    let take = Op::TakeChart {
        dashboard: on,
        number: third,
    };
    world.submit(OTHER, &take).unwrap();
    assert_eq!(world.order(on), [first, second]);
    let took = world.changes(on).remove(0);
    let Did::Took { chart, before } = took.did else {
        panic!("the newest change took a chart off: {took:?}");
    };
    assert_eq!((took.by, chart.number), (moved.by, third));
    let again = world.puts_chart(MAKER, on, chart.chart, before);
    assert_eq!(world.order(on), [first, again, second]);
    assert!(again > third, "no other chart ever gets its number");
    let changes = world.changes(on).into_iter();
    let counted: Vec<u32> = changes.map(|change| change.change).collect();
    let newest_first: Vec<u32> = (1..=counted.len() as u32).rev().collect();
    assert_eq!(counted, newest_first);
}

#[test]
fn a_chart_of_what_is_most_draws_what_was_most_in_the_time_looked_at() {
    let world = network();
    let round = |orders, wiki| {
        world.rounds(1);
        let told = [
            (Some(SHOP), None, Counted::BlockTime, orders),
            (Some("acme/wiki"), None, Counted::BlockTime, wiki),
            (Some("acme/mail"), None, Counted::BlockTime, 1),
        ];
        world.submit(HERE, &tells(&told)).unwrap();
        world.now()
    };
    round(0, 0);
    let orders_were_busy = round(900, 10);
    let wiki_is_busy = round(910, 800);
    let drawn = |to| world.drawn(most(BUSY, 1), to - EVERY, to).unwrap();
    assert_eq!(drawn(orders_were_busy), [SHOP]);
    assert_eq!(drawn(wiki_is_busy), ["acme/wiki"]);
    let both = world.drawn(most(BUSY, 2), orders_were_busy - EVERY, wiki_is_busy);
    assert_eq!(both.unwrap(), [SHOP, "acme/wiki"]);
    let named = world.drawn(of(BUSY, &["acme/wiki", SHOP]), START, wiki_is_busy);
    assert_eq!(named.unwrap(), ["acme/wiki", SHOP], "as they were named");
}

#[test]
fn a_chart_that_could_show_nothing_is_refused_and_so_is_ending_anothers_dashboard() {
    let world = counting(network());
    let on = world.makes_dashboard(MAKER, "Morning");
    let nine = ["a", "b", "c", "d", "e", "f", "g", "h", "i"];
    let shown_nowhere = [
        (of("nothing", &[SHOP]), code::NOT_FOUND),
        (most("ops@95", 4), code::NOT_FOUND),
        (of(PACE, &[SHOP]), code::INVALID_INPUT),
        (of(BUSY, &[]), code::INVALID_INPUT),
        (of(BUSY, &nine), code::INVALID_INPUT),
        (most(BUSY, 0), code::INVALID_INPUT),
        (most(BUSY, 9), code::INVALID_INPUT),
    ];
    let so_far = world.dashboards().len();
    for (chart, why) in shown_nowhere {
        let drawn = world.drawn(chart.clone(), START, START + HOUR);
        assert_eq!(drawn.unwrap_err().code, why, "{chart:?}");
        let put = Op::PutChart {
            dashboard: on,
            chart: chart.clone(),
            before: None,
        };
        assert_eq!(world.submit(MAKER, &put).unwrap_err().code, why);
        let make = Op::MakeDashboard {
            title: "Evening".to_owned(),
            charts: vec![of(PACE, &[]), chart],
        };
        assert_eq!(world.submit(MAKER, &make).unwrap_err().code, why);
    }
    assert_eq!(world.dashboards().len(), so_far, "none is made in part");
    let misspelt = of(BUSY, &[SHOP, "acme/wikl"]);
    let make = Op::MakeDashboard {
        title: "Evening".to_owned(),
        charts: vec![misspelt.clone()],
    };
    let put = Op::PutChart {
        dashboard: on,
        chart: misspelt,
        before: None,
    };
    for op in [make, put] {
        let refused = world.submit(MAKER, &op).unwrap_err();
        assert_eq!(refused.code, code::NOT_FOUND);
        assert!(refused.message.contains("acme/wikl"), "{refused:?}");
    }
    let elsewhere = [
        Op::PutChart {
            dashboard: 9,
            chart: of(PACE, &[]),
            before: None,
        },
        Op::PutChart {
            dashboard: on,
            chart: of(PACE, &[]),
            before: Some(1),
        },
        Op::TakeChart {
            dashboard: on,
            number: 1,
        },
    ];
    for op in elsewhere {
        let refused = world.submit(MAKER, &op).unwrap_err();
        assert_eq!(refused.code, code::NOT_FOUND, "{op:?}");
    }
    assert_eq!(world.changes(on), []);
    world.puts_chart(OTHER, on, of(PACE, &[]), None);
    let end = |dashboard| Op::EndDashboard { dashboard };
    let theirs = world.submit(OTHER, &end(on)).unwrap_err();
    assert_eq!(theirs.code, code::UNAUTHORIZED);
    let nobodys = world.submit(MAKER, &end(1)).unwrap_err();
    assert_eq!(nobodys.code, code::UNAUTHORIZED);
    world.submit(MAKER, &end(on)).unwrap();
    world.submit(OWNER, &end(1)).unwrap();
    let round = Op::Work { work: Work::Round };
    world.submit(OTHER, &round).unwrap();
    world.rounds(2);
    assert_eq!(world.dashboards(), [], "one that ended comes no more");
    let page = PageRequest::first(10);
    let gone = Query::DashboardChanges {
        dashboard: on,
        page,
    };
    assert!(world.ask(&gone).is_err());
    assert_eq!(world.makes_dashboard(MAKER, "Evening"), on + 1);
}

#[test]
fn a_dashboard_with_more_changes_than_one_block_takes_out_ends_at_once_and_leaves_none() {
    let world = network();
    let on = world.makes_dashboard(MAKER, "Morning");
    let kept = world.makes_dashboard(MAKER, "Evening");
    let rename = |dashboard, title: String| Op::RenameDashboard { dashboard, title };
    let changes = SWEPT_AT_ONCE + 1;
    for change in 0..changes {
        let title = format!("Morning {change}");
        world.submit(OTHER, &rename(on, title)).unwrap();
    }
    world
        .submit(OTHER, &rename(kept, "Night".to_owned()))
        .unwrap();
    assert_eq!(world.kept_changes(on) as u64, changes);
    world
        .submit(MAKER, &Op::EndDashboard { dashboard: on })
        .unwrap();
    assert_eq!(world.dashboard(on), None);
    world.settles();
    assert_eq!(world.kept_changes(on), 0);
    let sweep = Work::SweepChanges { dashboard: kept };
    world.submit(OTHER, &Op::Work { work: sweep }).unwrap();
    assert_eq!(world.kept_changes(kept), 1, "one that stands keeps them");
}

#[test]
fn a_chart_of_a_program_goes_on_under_the_name_it_is_given() {
    let world = counting(world());
    let on = world.makes_dashboard(MAKER, "Morning");
    let others = "acme/orders-old ship";
    let ops = |of_program: &str| of("ops", &[&part_of(of_program, "place_order"), others]);
    world.puts_chart(MAKER, on, ops(SHOP), None);
    world.chain.borrow().rename(SHOP, "acme/shop").unwrap();
    let charts = world.dashboard(on).unwrap().charts;
    assert_eq!(charts[0].chart, ops("acme/shop"));
}
