//! A dashboard on the screen: it opens first, anybody signed in lays it out by hand or under a finger,
//! and what somebody changed is put back by whoever sees it.
use super::*;

fn chart(number: u32, chart: Chart) -> Charted {
    Charted { number, chart }
}

fn most(figure: &str) -> Chart {
    Chart::Most {
        figure: figure.into(),
        how_many: 4,
    }
}

fn pace() -> Chart {
    Chart::Things {
        figure: "blocks-a-minute".into(),
        things: Vec::new(),
    }
}

fn dashboard(dashboard: u32, title: &str, charts: Vec<Charted>) -> Dashboard {
    Dashboard {
        dashboard,
        title: title.into(),
        also: Vec::new(),
        maker: Some(18),
        made: NOW - DAY,
        charts,
    }
}

fn speed() -> World {
    let charts = vec![
        chart(1, pace()),
        chart(2, most("block-time")),
        chart(3, most("op-time")),
    ];
    let brought = Dashboard {
        also: vec![Named {
            tag: "ko".into(),
            title: "빠르기".into(),
        }],
        maker: None,
        ..dashboard(1, "Speed", charts)
    };
    World {
        dashboards: vec![brought],
        ..a_world()
    }
}

fn drop_menu(cx: &mut TestAppContext, id: &str) {
    let (w, h) = cx.viewport();
    cx.simulate_click_at(id, (w - 20., h - 16.));
    cx.run_until_parked();
    assert!(cx.find("metrics-menu").is_none());
    assert!(cx.find("metrics-sheet").is_none());
    cx.simulate_bounds("metrics-menu-anchor", (w - 160., h - 44.), (144., 32.));
    cx.run_until_parked();
    cx.assert_anchored(
        "metrics-menu",
        view::wire::Anchor::BottomRight,
        [w - 16., h - 48.],
    );
    assert_eq!(
        cx.focused().and_then(|node| node.key()),
        Some("metrics-menu")
    );
}

fn sent(cx: &TestAppContext) -> Vec<Op> {
    cx.host().requests::<Submit<Contract>>()
}

fn charts_asked(cx: &TestAppContext) -> Vec<Asks> {
    let asked = cx.host().requests::<Asked<Contract>>().into_iter();
    let charts = asked.filter(|asked| matches!(asked, Asks::ChartLines { .. }));
    charts.collect()
}

#[test]
fn the_first_dashboard_opens_with_a_line_for_each_thing_of_its_charts() {
    let (mut cx, _) = seated(speed());
    for said in ["Speed", "Saves a minute", "Time by program", "Orders", "9"] {
        says(&cx, said);
    }
    says(&cx, "Orders place_order");
    let now = NOW / EVERY * EVERY;
    let asked = |chart: Chart, whole: u64, to: u64, step: u64| Asks::ChartLines {
        chart,
        from: to - whole,
        to,
        step,
    };
    let charts = [pace(), most("block-time"), most("op-time")];
    let four_hours = |to| charts.clone().map(|one| asked(one, 4 * HOUR, to, EVERY));
    assert_eq!(charts_asked(&cx), four_hours(now));
    cx.host().stream::<ChainHeads>().send(Head {
        time: NOW + EVERY,
        ..Head::default()
    });
    cx.run_until_parked();
    let now = now + EVERY;
    assert_eq!(charts_asked(&cx)[3..], four_hours(now));
    press(&mut cx, "metrics-past-1");
    let to = now.div_ceil(HOUR / 2) * (HOUR / 2);
    let two_days = charts.map(|one| asked(one, 2 * DAY, to, HOUR / 2));
    assert_eq!(charts_asked(&cx)[6..], two_days);
    says(&cx, say!(each_point_is_half_an_hour));
}

#[test]
fn the_dashboard_shows_only_the_chosen_week_even_as_its_charts_arrive_apart() {
    for touch in [false, true] {
        let (mut cx, world) = seated(speed());
        if touch {
            cx.simulate_touch(true);
            cx.simulate_resize(390., 844.);
            cx.run_until_parked();
        }
        says(&cx, "9");
        says(&cx, "Orders place_order");
        world.borrow_mut().values = vec![Some(42)];
        let week = world.clone();
        cx.host().handle_or_hold::<Asked<Contract>>(move |asked| {
            if let Asks::ChartLines { chart, .. } = &asked {
                match chart.figure().as_str() {
                    "block-time" => return None,
                    "op-time" => return Some(Err(Error::new("unavailable", "No readings here."))),
                    _ => {}
                }
            }
            Some(Ok(answer(&week.borrow(), asked)))
        });
        press(&mut cx, "metrics-past-2");
        let picked = cx.interactivity("metrics-past-2").aria.toggled;
        assert_eq!(picked, Some(view::Toggled::True));
        says(&cx, say!(each_point_is_an_hour));
        says(&cx, "42");
        assert!(cx.interactivity("metrics-chart-2-plot").aria.busy);
        assert!(cx.find("metrics-chart-3-plot").is_none());
        assert!(cx.find("metrics-chart-3-refused").is_some());
        assert!(!cx.has_text("Orders place_order"));

        let before_retry = charts_asked(&cx).len();
        cx.host().never::<Asked<Contract>>();
        press(&mut cx, "metrics-chart-3-retry");
        let to = (NOW / EVERY * EVERY).div_ceil(HOUR) * HOUR;
        let week = Asks::ChartLines {
            chart: most("op-time"),
            from: to - 7 * DAY,
            to,
            step: HOUR,
        };
        assert_eq!(charts_asked(&cx)[before_retry..], [week]);
        says(&cx, "42");
        assert!(cx.interactivity("metrics-chart-2-plot").aria.busy);
        says(&cx, say!(reading));
        assert!(cx.find("metrics-chart-3-plot").is_none());
        assert!(!cx.has_text("Orders place_order"));

        cx.host()
            .handle::<Asked<Contract>>(move |asked| Ok(answer(&world.borrow(), asked)));
        cx.host().answer_held::<Asked<Contract>>();
        cx.run_until_parked();
        assert!(!cx.interactivity("metrics-chart-2-plot").aria.busy);
        assert!(!cx.interactivity("metrics-chart-3-plot").aria.busy);
        says(&cx, "Orders place_order");
        says(&cx, say!(each_point_is_an_hour));
    }
}

#[test]
fn a_chart_keeps_its_height_while_another_period_is_read() {
    for touch in [false, true] {
        let (mut cx, world) = seated(speed());
        let width = match touch {
            true => 390.,
            false => 1200.,
        };
        cx.simulate_touch(touch);
        cx.simulate_resize(width, 844.);
        cx.run_until_parked();
        let below = |cx: &TestAppContext| {
            let laid = view::testing::laid::laid(cx.root(), cx.styles(), width);
            laid.place("metrics-chart-3-plot").expect("it is drawn").top
        };
        let before = below(&cx);
        cx.host().never::<Asked<Contract>>();
        press(&mut cx, "metrics-past-2");
        assert!(cx.interactivity("metrics-chart-2-plot").aria.busy);
        assert_eq!(below(&cx), before, "{touch}");

        cx.host()
            .handle::<Asked<Contract>>(move |asked| Ok(answer(&world.borrow(), asked)));
        cx.host().answer_held::<Asked<Contract>>();
        cx.run_until_parked();
        assert!(!cx.interactivity("metrics-chart-2-plot").aria.busy);
        assert_eq!(below(&cx), before, "{touch}");
    }
}

#[test]
fn empty_charts_wait_in_place_and_only_the_last_period_lands() {
    let (mut cx, _) = seated(World {
        values: vec![None],
        ..speed()
    });
    says(&cx, say!(nothing_was_read_in_that_time));
    cx.host().never::<Asked<Contract>>();
    press(&mut cx, "metrics-past-1");
    press(&mut cx, "metrics-past-2");
    press(&mut cx, "metrics-past-2");
    assert_eq!(charts_asked(&cx).len(), 9);
    says(&cx, say!(each_point_is_an_hour));
    says(&cx, say!(reading));
    assert!(!cx.has_text(say!(nothing_was_read_in_that_time)));
    assert!(cx.find("metrics-chart-1-plot").is_none());
    cx.host().handle::<Asked<Contract>>(|asked| {
        let mut world = speed();
        if let Asks::ChartLines { step: HOUR, .. } = &asked {
            world.values = vec![Some(42)];
        }
        Ok(answer(&world, asked))
    });
    cx.host().answer_held::<Asked<Contract>>();
    cx.run_until_parked();
    says(&cx, "42");
    assert!(!cx.has_text(say!(reading)));
}

#[test]
fn what_moved_says_that_no_day_could_be_compared_when_opened_from_a_dashboard_too() {
    let (mut cx, _) = seated(World {
        compared: None,
        ..speed()
    });
    press(&mut cx, "metrics-moved");
    says(&cx, say!(nothing_to_compare_yet));
}

#[test]
fn the_dashboard_metrics_brings_is_called_in_the_readers_language() {
    let (mut cx, _) = seated(speed());
    cx.simulate_locale(&["ko"]);
    cx.run_until_parked();
    says(&cx, "빠르기");
}

#[test]
fn dismissing_the_dashboard_choices_gives_the_button_back_the_keys() {
    let mut cx = opened(speed(), "disk-free");
    let puts = "metrics-puts-on";
    assert!(cx.style(puts).background.is_none());
    assert!(cx.style(puts).border_color.is_none());
    assert_eq!(cx.interactivity(puts).aria.expanded, Some(false));
    drop_menu(&mut cx, puts);
    assert_eq!(cx.interactivity(puts).aria.expanded, Some(true));
    assert!(cx.style(puts).background.is_some());
    cx.simulate_dismiss("metrics-menu-over");
    cx.run_until_parked();
    assert!(cx.find("metrics-menu").is_none());
    assert_eq!(
        cx.focused().and_then(|node| node.key()),
        Some("metrics-puts-on")
    );
}

#[test]
fn a_chart_is_put_on_from_the_page_of_its_figure() {
    for (route, puts) in [
        ("disk-free", most("disk-free")),
        ("blocks-a-minute", pace()),
        (
            "op-time/acme/orders place_order",
            Chart::Things {
                figure: "op-time".into(),
                things: vec!["acme/orders place_order".into()],
            },
        ),
    ] {
        let mut world = speed();
        world.dashboards[0].charts.remove(0);
        let mut cx = opened(world, route);
        drop_menu(&mut cx, "metrics-puts-on");
        press(&mut cx, "metrics-menu/on-1");
        let put = Op::PutChart {
            dashboard: 1,
            chart: puts,
            before: None,
        };
        assert_eq!(sent(&cx), [put]);
        assert!(cx.find("metrics-dashboard-title").is_some(), "{route}");
    }
}

#[test]
fn a_chart_that_stands_there_already_is_shown_and_not_put_on_twice() {
    let mut cx = opened(speed(), "block-time");
    drop_menu(&mut cx, "metrics-puts-on");
    press(&mut cx, "metrics-menu/on-1");
    assert_eq!(sent(&cx), []);
    assert!(cx.find("metrics-dashboard-title").is_some());
}

#[test]
fn a_chart_is_moved_and_taken_off_by_a_pointer_by_the_keys_and_by_a_finger() {
    let moves = |before| Op::MoveChart {
        dashboard: 1,
        number: 2,
        before,
    };
    let takes = Op::TakeChart {
        dashboard: 1,
        number: 2,
    };
    for (item, op) in [
        ("metrics-menu/earlier", moves(Some(1))),
        ("metrics-menu/later", moves(None)),
        ("metrics-menu/takes", takes),
    ] {
        for (is_touched, is_by_keys) in [(false, false), (false, true), (true, false)] {
            let (mut cx, _) = seated(speed());
            cx.simulate_touch(is_touched);
            match is_by_keys {
                true => cx.simulate_enter("metrics-chart-2-more"),
                false if is_touched => cx.simulate_click("metrics-chart-2-more"),
                false => drop_menu(&mut cx, "metrics-chart-2-more"),
            }
            cx.run_until_parked();
            let is_a_sheet = cx.find("metrics-sheet").is_some();
            assert_eq!(is_a_sheet, is_touched | is_by_keys);
            press(&mut cx, item);
            assert_eq!(sent(&cx), std::slice::from_ref(&op), "{item}");
            assert!(cx.find(item).is_none(), "{item} is put away");
        }
    }
}

#[test]
fn what_somebody_changed_says_who_and_is_put_back_as_it_was() {
    let gone = chart(4, most("disk-free"));
    let put = |before| Op::PutChart {
        dashboard: 1,
        chart: gone.chart.clone(),
        before,
    };
    let took = |before| Did::Took {
        chart: gone.clone(),
        before,
    };
    let moved = Did::Moved {
        chart: chart(3, most("op-time")),
        before: Some(1),
    };
    let renamed = Did::Renamed {
        from: "Pace".into(),
    };
    let more = Chart::Most {
        figure: "op-time".into(),
        how_many: 8,
    };
    let added = Did::Put {
        chart: chart(2, most("block-time")),
    };
    for (did, said, back) in [
        (took(Some(3)), "Taken off: Free disk", put(Some(3))),
        (took(Some(9)), "Taken off: Free disk", put(None)),
        (
            Did::Took {
                chart: chart(4, more.clone()),
                before: None,
            },
            "Taken off: Time an op takes",
            Op::PutChart {
                dashboard: 1,
                chart: more.clone(),
                before: None,
            },
        ),
        (
            moved,
            "Moved: Time an op takes",
            Op::MoveChart {
                dashboard: 1,
                number: 3,
                before: Some(1),
            },
        ),
        (
            renamed,
            "Renamed, Pace before",
            Op::RenameDashboard {
                dashboard: 1,
                title: "Pace".into(),
            },
        ),
        (
            added,
            "Put on: Time by program",
            Op::TakeChart {
                dashboard: 1,
                number: 2,
            },
        ),
    ] {
        let mut world = speed();
        world.changes = vec![DashboardChange {
            change: 7,
            at: NOW - HOUR,
            by: 18,
            did,
        }];
        let (mut cx, _) = seated(world);
        says(&cx, said);
        says(&cx, "mina, 11:02 AM");
        press(&mut cx, "metrics-change-7-back");
        assert_eq!(sent(&cx), [back]);
    }
}

#[test]
fn a_change_that_is_undone_already_offers_nothing_to_put_back() {
    let gone = || chart(9, most("disk-free"));
    let was_last = Did::Moved {
        chart: chart(3, most("op-time")),
        before: None,
    };
    let is_there = Did::Took {
        chart: chart(8, most("op-time")),
        before: None,
    };
    let of_one_that_is_gone = Did::Moved {
        chart: gone(),
        before: None,
    };
    let from = String::from("Speed");
    let mut world = speed();
    let done = [
        Did::Put { chart: gone() },
        was_last,
        is_there,
        of_one_that_is_gone,
        Did::Renamed { from },
    ];
    let changes = (1..).zip(done).map(|(change, did)| DashboardChange {
        change,
        at: NOW - HOUR,
        by: 18,
        did,
    });
    world.changes = changes.collect();
    let (cx, _) = seated(world);
    says(&cx, say!(what_was_changed));
    for change in 1..=5 {
        let back = format!("metrics-change-{change}-back");
        assert!(cx.find(&back).is_none(), "{back}");
    }
}

#[test]
fn a_new_dashboard_opens_once_it_is_made() {
    let (mut cx, world) = seated(speed());
    press(&mut cx, "metrics-dashboard-new");
    cx.simulate_input("metrics-dashboard-called", " Builds ");
    press(&mut cx, "metrics-form-save");
    let make = Op::MakeDashboard {
        title: "Builds".into(),
        charts: Vec::new(),
    };
    assert_eq!(sent(&cx), [make]);
    assert!(cx.find("metrics-dashboard-gone").is_none());
    let made = dashboard(MADE, "Builds", Vec::new());
    world.borrow_mut().dashboards.push(made);
    cx.host().stand::<Contract>().moved();
    cx.run_until_parked();
    says(&cx, say!(no_chart_on_it_yet));
}

#[test]
fn a_dashboard_is_begun_with_the_chart_of_the_page_it_is_made_from() {
    let mut cx = opened(speed(), "disk-free");
    drop_menu(&mut cx, "metrics-puts-on");
    press(&mut cx, "metrics-menu/another");
    cx.simulate_input("metrics-dashboard-called", "Builds");
    cx.simulate_submit("metrics-dashboard-called");
    cx.run_until_parked();
    let make = Op::MakeDashboard {
        title: "Builds".into(),
        charts: vec![most("disk-free")],
    };
    assert_eq!(sent(&cx), [make]);
}

#[test]
fn a_dashboard_is_renamed_from_what_it_is_called() {
    let (mut cx, _) = seated(speed());
    drop_menu(&mut cx, "metrics-dashboard-more");
    press(&mut cx, "metrics-menu/renames");
    says(&cx, say!(rename_dashboard));
    cx.simulate_input("metrics-dashboard-called", "Pace");
    press(&mut cx, "metrics-form-save");
    let rename = Op::RenameDashboard {
        dashboard: 1,
        title: "Pace".into(),
    };
    assert_eq!(sent(&cx), [rename]);
    assert!(cx.find("metrics-sheet").is_none());
}

#[test]
fn its_maker_and_an_owner_of_the_network_end_a_dashboard_and_nobody_else_is_offered_to() {
    for (maker, is_an_owner, may_end) in [
        (Some(18), false, true),
        (Some(40), false, false),
        (None, false, false),
        (Some(40), true, true),
        (None, true, true),
    ] {
        let mut world = speed();
        world.dashboards[0].maker = maker;
        world.is_an_owner = is_an_owner;
        let (mut cx, _) = seated(world);
        drop_menu(&mut cx, "metrics-dashboard-more");
        assert_eq!(cx.find("metrics-menu/ends").is_some(), may_end, "{maker:?}");
        if may_end {
            press(&mut cx, "metrics-menu/ends");
            press(&mut cx, "metrics-form-end");
            assert_eq!(sent(&cx), [Op::EndDashboard { dashboard: 1 }]);
        }
    }
}

#[test]
fn whoever_is_not_signed_in_sees_the_charts_and_no_button_that_is_refused() {
    let mut world = speed();
    world.changes = vec![DashboardChange {
        change: 1,
        at: NOW - HOUR,
        by: 18,
        did: Did::Took {
            chart: chart(4, most("disk-free")),
            before: None,
        },
    }];
    let (mut cx, _) = seated_as(None, world);
    says(&cx, "Time by program");
    says(&cx, "Taken off: Free disk");
    for button in [
        "metrics-dashboard-new",
        "metrics-dashboard-more",
        "metrics-change-1-back",
    ] {
        assert!(cx.find(button).is_none(), "{button}");
    }
    drop_menu(&mut cx, "metrics-chart-2-more");
    assert!(cx.find("metrics-menu/takes").is_none());
    press(&mut cx, "metrics-menu/opens");
    says(&cx, "What Time by program means.");
    assert!(cx.find("metrics-puts-on").is_none());
}

#[test]
fn a_phone_has_the_dashboards_and_the_list_under_tabs() {
    let mut world = speed();
    let builds = dashboard(2, "Builds", vec![chart(1, most("disk-free"))]);
    world.dashboards.push(builds);
    let (mut cx, _) = seated(world);
    cx.simulate_touch(true);
    cx.run_until_parked();
    says(&cx, "Time by program");
    cx.simulate_turn("metrics-front-dashboard-2");
    says(&cx, "Free disk");
    says(&cx, "attic");
    assert!(!cx.has_text("Time by program"));
    cx.simulate_turn("metrics-front-figures");
    press(&mut cx, "metrics-program-acme/orders");
    says(&cx, "3.4 ms");
    cx.simulate_back();
    cx.run_until_parked();
    assert!(cx.find("metrics-search").is_some());
}

#[test]
fn a_chart_says_that_its_figure_ended_or_that_nothing_was_read() {
    let mut world = speed();
    world.dashboards[0].charts = vec![chart(1, most("99"))];
    let (cx, _) = seated(world);
    says(&cx, say!(it_ended_or_never_was));
    let mut world = speed();
    world.values = vec![None, None];
    let (cx, _) = seated(world);
    says(&cx, say!(nothing_was_read_in_that_time));
}

#[test]
fn a_link_to_a_dashboard_that_ended_says_so() {
    let cx = opened(speed(), "dashboard/9");
    says(&cx, say!(no_such_dashboard));
}

#[test]
fn a_refused_change_says_why_on_the_page() {
    let (mut cx, _) = seated(speed());
    cx.host().handle::<Submit<Contract>>(|_| {
        let why = "no chart 2 on dashboard 1";
        Ok(view::testing::refused("not_found", why))
    });
    drop_menu(&mut cx, "metrics-chart-2-more");
    press(&mut cx, "metrics-menu/takes");
    let is_said = cx
        .texts()
        .iter()
        .any(|text| text.contains("chart 2 on dashboard 1"));
    assert!(is_said, "{:?}", cx.texts());
}
