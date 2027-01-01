//! How much was used, as the Stats page tells it: over a day, a week and a month, in the hour or the
//! day a hand is on, beside what is usual, and at the prices harness keeps. Beside them, what the
//! fake harness answers of the hours.
use super::work::{by_asks, by_work, in_order};
use super::*;
use view::Point;

const HOUR: u64 = 3_600_000;
const DAY: u64 = 24 * HOUR;

fn kept(provider: &str, thread: u64, model: &str) -> harness::ConversationModel {
    harness::ConversationModel {
        thread,
        kept: Some(harness::ModelKept {
            model: model.into(),
            max_tokens: 4096,
            thinking: None,
            compact_at: None,
            provider: provider.into(),
            service: None,
        }),
        window: Window::Unasked,
    }
}

fn spent(
    records: &[harness::UsageRecord],
    from: u64,
    to: u64,
) -> impl Iterator<Item = (&harness::UsageRecord, String, Usage)> {
    records
        .iter()
        .filter(move |record| (from / HOUR * HOUR..to).contains(&record.time))
        .filter_map(|record| match &record.kind {
            harness::UsageKind::Model { model, usage, .. } => Some((record, model.clone(), *usage)),
            _ => None,
        })
}

pub(super) fn hours(
    records: &[harness::UsageRecord],
    from: u64,
    to: u64,
) -> Vec<harness::UsageHour> {
    let rows = spent(records, from, to).map(|(record, model, usage)| harness::UsageHour {
        hour: record.time / HOUR * HOUR,
        agent: record.agent,
        model,
        provider: Some("anthropic".into()),
        summed: harness::Summed { usage, calls: 1 },
    });
    let mut rows: Vec<_> = rows.collect();
    rows.sort_by_key(|row| row.hour);
    rows
}

pub(super) fn stretches(
    records: &[harness::UsageRecord],
    (from, to): (u64, u64),
    step: u64,
) -> Vec<harness::UsageHour> {
    let mut rows: Vec<(u64, harness::UsageHour)> = Vec::new();
    for row in hours(records, from, to) {
        let at = (row.hour - from / HOUR * HOUR) / step;
        let whose = |(kept, other): &&mut (u64, harness::UsageHour)| {
            (*kept, other.agent, &other.model) == (at, row.agent, &row.model)
        };
        match rows.iter_mut().find(whose) {
            Some((_, kept)) => {
                kept.summed.usage.input += row.summed.usage.input;
                kept.summed.calls += row.summed.calls;
            }
            None => rows.push((at, row)),
        }
    }
    rows.into_iter().map(|(_, row)| row).collect()
}

pub(super) fn threads(
    records: &[harness::UsageRecord],
    agent: u64,
    from: u64,
    to: u64,
) -> Vec<harness::ThreadHour> {
    spent(records, from, to)
        .filter(|(record, _, _)| record.agent == agent)
        .map(|(record, _, usage)| harness::ThreadHour {
            hour: record.time / HOUR * HOUR,
            conversation: record.conversation,
            summed: harness::Summed { usage, calls: 1 },
        })
        .collect()
}

const MILLION: u64 = 1_000_000;

pub(super) fn used(agent: u64, hours_ago: u64, input: u64) -> harness::UsageRecord {
    of_model("reported-model", agent, hours_ago, input)
}

fn of_model(model: &str, agent: u64, hours_ago: u64, input: u64) -> harness::UsageRecord {
    let usage = Usage {
        input,
        ..Usage::default()
    };
    harness::UsageRecord {
        agent,
        conversation: if agent == ATLAS { 9 } else { 7 },
        time: LAST_TIME - hours_ago * HOUR,
        kind: harness::UsageKind::Model {
            model: model.into(),
            usage,
            tools: Vec::new(),
        },
        ..interval_usage::sample()
    }
}

fn keys(node: &view::wire::Node) -> Vec<&str> {
    let within = node.children().iter().flat_map(keys);
    node.key().into_iter().chain(within).collect()
}

/// The agents listed, from the one that used the most.
fn listed(cx: &TestAppContext) -> Vec<u64> {
    let agent = |key: &str| key.strip_prefix("stats-agent-")?.parse().ok();
    let mut agents: Vec<u64> = keys(cx.root()).into_iter().filter_map(agent).collect();
    agents.dedup();
    agents
}

fn press(cx: &mut TestAppContext, key: &str) {
    cx.simulate_click(key);
    cx.run_until_parked();
}

fn goes_over(cx: &mut TestAppContext, row: &str, x: f32) {
    let event = MouseMoveEvent {
        position: Point {
            x: px(x),
            y: px(13.),
        },
        ..Default::default()
    };
    cx.simulate_mouse_move(row, event);
    cx.run_until_parked();
}

const WAY_BACK: &str = "stats-whole-range";

/// Scout spent this hour and Atlas three before it, which is at five in the morning.
fn a_day_of_two() -> Net {
    Net {
        usage: vec![
            used(SCOUT, 0, 3 * MILLION),
            used(ATLAS, 3, MILLION),
            used(SCOUT, 30, 2 * MILLION),
        ],
        ..Net::default()
    }
}

fn price(model: &str) -> harness::ModelPrice {
    harness::ModelPrice {
        provider: ANTHROPIC.into(),
        model: model.into(),
        from: 0,
        price: harness::Price {
            input: 4_000_000,
            output: 20_000_000,
            cache_read: 200_000,
            cache_write: 8_000_000,
        },
        source: "https://prices.example/models".into(),
        by: Principal::Account(ADA),
        set_at: LAST_TIME,
    }
}

fn what_the_switch_says(cx: &TestAppContext) -> Option<view::Toggled> {
    cx.find("stats-priced")?;
    cx.interactivity("stats-priced").aria.toggled
}

const ON: Option<view::Toggled> = Some(view::Toggled::True);
const OFF: Option<view::Toggled> = Some(view::Toggled::False);

#[test]
fn a_day_says_how_much_beside_what_is_usual_whose_and_which_models_it_was() {
    let (cx, _) = seated(a_day_of_two(), EDDY);
    in_order(
        &cx,
        &[
            "4.0M",
            "tokens",
            "2.0 times the usual 2.0M a day",
            "By agent",
            "Scout",
            "3.0M",
            "75%",
            "tokens each",
            "#general",
            "Atlas",
            "1.0M",
            "25%",
            "By model",
            "reported-model",
            "4.0M",
            "100%",
            "Nothing is stopped. All 2 requests to a model in the last 24 hours were answered.",
        ],
    );
    assert_eq!(listed(&cx), [SCOUT, ATLAS]);
    assert!(!cx.has_text("What the price is for"), "{:?}", cx.texts());
}

#[test]
fn a_press_on_an_hour_lists_who_used_it_until_the_next_lets_go() {
    let (mut cx, _) = seated(a_day_of_two(), EDDY);
    press(&mut cx, "stats-hour-20");
    in_order(
        &cx,
        &["4.0M", "1.0M at 5 AM", "By agent", "at 5 AM", "Atlas"],
    );
    assert_eq!(listed(&cx), [ATLAS]);
    press(&mut cx, "stats-hour-20");
    assert_eq!(listed(&cx), [SCOUT, ATLAS]);
    assert!(!cx.has_text("1.0M at 5 AM"), "{:?}", cx.texts());
}

#[test]
fn an_hour_nothing_ran_in_says_so_in_each_part_and_the_requests_say_whose_they_are() {
    let (mut cx, _) = seated(a_day_of_two(), EDDY);
    press(&mut cx, "stats-hour-1");
    const NONE: &str = "No tokens were used";
    let asked = "Nothing is stopped. All 2 requests to a model in the last 24 hours were answered.";
    in_order(&cx, &["By agent", NONE, "By model", NONE, asked]);
}

#[test]
fn what_stands_under_a_head_goes_to_its_new_height_and_what_follows_goes_along() {
    let net = Net {
        prices: vec![price("reported-model")],
        ..a_day_of_two()
    };
    let (mut cx, _) = seated(net, EDDY);
    let holds = |cx: &TestAppContext, place: &str, said: &str| {
        let motion = cx.interactivity(place).motion.as_ref();
        let folds = motion.is_some_and(|motion| motion.height.is_some());
        assert!(folds, "{place}");
        format!("{:?}", cx.node(place)).contains(said)
    };
    const NONE: &str = "No tokens were used";
    assert!(holds(&cx, "stats-agents", "Atlas"));
    assert!(holds(&cx, "stats-models", "reported-model"));
    press(&mut cx, "stats-hour-1");
    assert!(holds(&cx, "stats-agents", NONE) && holds(&cx, "stats-models", NONE));
    const PRICE: &str = "What the price is for";
    assert!(!holds(&cx, "stats-cost", PRICE));
    press(&mut cx, "stats-priced");
    assert!(holds(&cx, "stats-cost", PRICE));
}

#[test]
fn a_hand_over_an_hour_tells_it_and_asks_nothing() {
    let (mut cx, _) = seated(a_day_of_two(), EDDY);
    cx.simulate_bounds("stats-hour-places", (0., 0.), (240., 26.));
    cx.run_until_parked();
    let asked = |cx: &TestAppContext| cx.host().requests::<Query<harness::Harness>>().len();
    let before = asked(&cx);
    goes_over(&mut cx, "stats-hour", 205.);
    assert!(cx.has_text("1.0M at 5 AM"), "{:?}", cx.texts());
    assert_eq!(listed(&cx), [ATLAS]);
    assert!(cx.find(WAY_BACK).is_none(), "nothing is kept");
    cx.simulate_hover("stats-hour", false);
    cx.run_until_parked();
    assert_eq!(listed(&cx), [SCOUT, ATLAS]);
    assert_eq!(asked(&cx), before);
}

#[test]
fn a_week_has_a_column_a_day_and_a_cell_an_hour_each_with_its_own_list() {
    let net = Net {
        usage: vec![
            used(SCOUT, 0, 3 * MILLION),
            used(ATLAS, 72, MILLION),
            used(ATLAS, 71, MILLION),
            used(SCOUT, 168, 2 * MILLION),
            used(ATLAS, 100 * 24, MILLION),
        ],
        ..Net::default()
    };
    let (mut cx, _) = seated(net, EDDY);
    press(&mut cx, "stats-range-week");
    in_order(
        &cx,
        &[
            "5.0M",
            "tokens",
            "2.5 times the 7 days before, 2.0M",
            "2.0M",
            "3.0M",
            "Fri",
            "Mon",
            "Today",
            "By agent",
            "Scout",
            "Atlas",
        ],
    );
    press(&mut cx, "stats-day-3");
    in_order(&cx, &["By agent", "on Mon", "Atlas", "2.0M"]);
    assert_eq!(listed(&cx), [ATLAS]);
    press(&mut cx, "stats-map-3-8");
    in_order(&cx, &["1.0M on Mon at 8 AM", "By agent", "Atlas", "1.0M"]);
    press(&mut cx, "stats-map-6-8");
    in_order(&cx, &["3.0M today at 8 AM", "By agent", "Scout"]);
    assert_eq!(listed(&cx), [SCOUT]);
    press(&mut cx, "stats-range-day");
    assert_eq!(listed(&cx), [SCOUT], "the other range keeps no hour");
    assert!(!cx.has_text("today at 8 AM"), "{:?}", cx.texts());
}

fn seven_million_in_a_month_after_two_in_the_one_before() -> Net {
    Net {
        usage: vec![
            used(SCOUT, 0, 3 * MILLION),
            used(ATLAS, 72, MILLION),
            used(ATLAS, 71, MILLION),
            used(SCOUT, 29 * 24, 2 * MILLION),
            used(SCOUT, 40 * 24, 2 * MILLION),
            used(ATLAS, 100 * 24, MILLION),
        ],
        prices: vec![price("reported-model")],
        ..Net::default()
    }
}

#[test]
fn a_month_has_a_column_a_day_by_its_date_and_is_measured_by_the_one_before() {
    let (mut cx, _) = seated(seven_million_in_a_month_after_two_in_the_one_before(), EDDY);
    press(&mut cx, "stats-range-month");
    let beside = "3.5 times the 30 days before, 2.0M";
    in_order(
        &cx,
        &[
            "30 days",
            "7.0M",
            "tokens",
            beside,
            "11 Sep",
            "20 Sep",
            "29 Sep",
            "8 Oct",
            "By agent",
            "Scout",
            "5.0M",
            "Atlas",
            "2.0M",
            "All 4 requests to a model in the last 30 days were answered.",
        ],
    );
    assert!(cx.find("stats-map-0").is_none(), "a month has no hours");
    press(&mut cx, "stats-day-26");
    in_order(
        &cx,
        &["7.0M", beside, "2.0M on 6 Oct", "By agent", "on 6 Oct"],
    );
    assert_eq!(listed(&cx), [ATLAS]);
    press(&mut cx, "stats-day-29");
    in_order(&cx, &["3.0M today", "By agent", "today", "Scout"]);
    press(&mut cx, "stats-priced");
    in_order(
        &cx,
        &["$28", "for 7.0M tokens", "3.5 times the 30 days before, $8"],
    );
}

fn a_month_with_the_sixth_of_october_kept() -> TestAppContext {
    let (mut cx, _) = seated(seven_million_in_a_month_after_two_in_the_one_before(), EDDY);
    press(&mut cx, "stats-range-month");
    assert!(cx.find(WAY_BACK).is_none(), "nothing is kept");
    press(&mut cx, "stats-day-26");
    in_order(&cx, &["By agent", "on 6 Oct", "Show all 30 days", "Atlas"]);
    assert_eq!(listed(&cx), [ATLAS]);
    cx
}

fn tells_the_whole_month(cx: &TestAppContext, by: &str) {
    assert_eq!(listed(cx), [SCOUT, ATLAS], "{by}");
    assert!(!cx.has_text("on 6 Oct"), "{by}: {:?}", cx.texts());
    assert!(cx.find(WAY_BACK).is_none(), "{by}: {:?}", cx.texts());
}

#[test]
fn show_all_replaces_the_ranking_instead_of_moving_one_agent_through_another() {
    let breakdown = |cx: &TestAppContext| {
        let name = keys(cx.root())
            .into_iter()
            .find(|key| key.starts_with("stats-breakdown-"))
            .expect("the breakdown");
        let rows = keys(cx.node(name));
        assert!(rows.contains(&"stats-agents"));
        assert!(rows.contains(&"stats-models"));
        name.to_owned()
    };
    let mut cx = a_month_with_the_sixth_of_october_kept();
    let day = breakdown(&cx);
    press(&mut cx, WAY_BACK);
    tells_the_whole_month(&cx, WAY_BACK);
    let month = breakdown(&cx);
    assert_ne!(day, month);
    press(&mut cx, &format!("stats-agent-{ATLAS}"));
    assert_eq!(month, breakdown(&cx));
}

#[test]
fn a_day_that_is_kept_says_the_way_back_and_each_way_leads_to_the_whole_range() {
    for pressed in [WAY_BACK, "stats-day-26", "stats-range-month"] {
        let mut cx = a_month_with_the_sixth_of_october_kept();
        press(&mut cx, pressed);
        tells_the_whole_month(&cx, pressed);
    }
    let mut cx = a_month_with_the_sixth_of_october_kept();
    cx.simulate_focus("stats-day");
    cx.simulate_key_down("stats-day", "escape");
    cx.run_until_parked();
    tells_the_whole_month(&cx, "Escape");
}

#[test]
fn a_bar_pressed_again_lets_its_day_go_though_the_hand_stays_on_it() {
    let mut cx = a_month_with_the_sixth_of_october_kept();
    cx.simulate_bounds("stats-day-places", (0., 0.), (300., 26.));
    goes_over(&mut cx, "stats-day", 262.);
    press(&mut cx, "stats-day-26");
    tells_the_whole_month(&cx, "the hand still on the bar");
    goes_over(&mut cx, "stats-day", 266.);
    tells_the_whole_month(&cx, "the hand moved within the bar");
    goes_over(&mut cx, "stats-day", 295.);
    assert_eq!(listed(&cx), [SCOUT], "another bar is told as ever");
}

#[test]
fn a_page_left_with_a_hand_on_an_hour_tells_the_whole_day_as_it_is_opened_again() {
    let (mut cx, _) = seated_wearing(a_day_of_two(), EDDY, by_work);
    cx.simulate_bounds("stats-hour-places", (0., 0.), (240., 26.));
    goes_over(&mut cx, "stats-hour", 205.);
    assert_eq!(listed(&cx), [ATLAS]);
    press(&mut cx, "agent-12");
    press(&mut cx, "agent-back");
    cx.simulate_bounds("stats-hour-places", (0., 0.), (241., 26.));
    cx.run_until_parked();
    assert_eq!(listed(&cx), [SCOUT, ATLAS], "no hand is over it");
}

#[test]
fn a_phone_has_the_way_back_too() {
    let (mut cx, _) = seated(a_day_of_two(), EDDY);
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    press(&mut cx, "agents-tab-stats");
    press(&mut cx, "stats-hour-20");
    in_order(&cx, &["By agent", "at 5 AM", "Show all 24 hours", "Atlas"]);
    press(&mut cx, WAY_BACK);
    assert_eq!(listed(&cx), [SCOUT, ATLAS]);
}

#[test]
fn a_month_is_read_by_the_day_beside_the_hour_under_way_the_page_already_has() {
    let (mut cx, _) = seated(seven_million_in_a_month_after_two_in_the_one_before(), EDDY);
    let stretches = |cx: &TestAppContext| {
        let asked = cx.host().requests::<Query<harness::Harness>>().into_iter();
        let stretches = asked.filter_map(|query| match query {
            harness::Query::UsageStretches { from, to, step, .. } => Some((to - from, step)),
            _ => None,
        });
        stretches.collect::<Vec<(u64, u64)>>()
    };
    let opened = stretches(&cx);
    assert!(opened.contains(&(HOUR, HOUR)), "{opened:?}");
    press(&mut cx, "stats-range-month");
    let mut of_the_month = stretches(&cx).split_off(opened.len());
    of_the_month.sort_unstable();
    let over = LAST_TIME / HOUR * HOUR % DAY + 29 * DAY;
    assert_eq!(of_the_month, [(over, DAY), (over + HOUR, DAY)]);
}

#[test]
fn a_network_that_began_within_the_days_before_is_not_compared_with_them() {
    let net = Net {
        usage: vec![used(SCOUT, 0, 3 * MILLION), used(SCOUT, 35 * 24, MILLION)],
        ..Net::default()
    };
    let (mut cx, _) = seated(net, EDDY);
    press(&mut cx, "stats-range-month");
    let said = "The 30 days before can’t be compared: use began on 4 Sep 2025.";
    in_order(&cx, &["3.0M", "tokens", said, "By agent"]);
    press(&mut cx, "stats-range-week");
    assert!(cx.find("stats-usual").is_none(), "{:?}", cx.texts());
}

#[test]
fn a_months_agent_leads_to_its_metrics_over_the_same_30_days() {
    let (mut cx, _) = seated(seven_million_in_a_month_after_two_in_the_one_before(), EDDY);
    press(&mut cx, "stats-range-month");
    press(&mut cx, "stats-figures");
    let picked = &cx.interactivity("usage-span-30d").aria;
    assert_eq!(picked.toggled, ON, "{:?}", cx.texts());
}

#[test]
fn the_price_turns_the_page_to_dollars_and_leaves_out_what_has_none() {
    let net = Net {
        usage: vec![
            used(SCOUT, 0, 3 * MILLION),
            of_model("another-model", ATLAS, 3, 9 * MILLION),
        ],
        prices: vec![price("reported-model")],
        ..Net::default()
    };
    let (mut cx, _) = seated(net, EDDY);
    assert!(!cx.has_text("$12"), "{:?}", cx.texts());
    assert_eq!(what_the_switch_says(&cx), OFF);
    press(&mut cx, "stats-priced");
    assert_eq!(what_the_switch_says(&cx), ON);
    in_order(
        &cx,
        &[
            "$12",
            "for 3.0M tokens",
            "By agent",
            "Scout",
            "$12",
            "100%",
            "Atlas",
            "9.0M tokens",
            "What the price is for",
            "New input",
            "$12",
            "By model",
            "reported-model",
            "another-model",
            "No price set, 9.0M tokens",
            "This is what the API would charge at its public prices.",
            &format!("Prices as of {}", design::day(LAST_TIME)),
        ],
    );
    assert!(!cx.has_text("prices.example"));
    press(&mut cx, "stats-prices");
    in_order(
        &cx,
        &[
            "For a million tokens:",
            "reported-model",
            "$4 in, $20 out, $0.20 read from the cache, $8 written to it",
            "prices.example",
        ],
    );
}

fn priced_from(from: u64, input: u64) -> harness::ModelPrice {
    let mut row = price("reported-model");
    (row.from, row.price.input) = (from, input);
    row
}

#[test]
fn what_is_usual_is_told_in_tokens_where_some_of_it_had_no_price() {
    let told = |from: u64| {
        let net = Net {
            prices: vec![priced_from(from, 4_000_000)],
            ..a_day_of_two()
        };
        let (mut cx, _) = seated(net, EDDY);
        press(&mut cx, "stats-priced");
        cx
    };
    in_order(&told(0), &["$16", "2.0 times the usual $8 a day"]);
    in_order(
        &told(LAST_TIME - 10 * HOUR),
        &["$16", "2.0 times the usual 2.0M tokens a day"],
    );
}

#[test]
fn what_an_agents_tokens_went_to_costs_what_each_hour_did() {
    let net = Net {
        usage: vec![used(SCOUT, 0, 3 * MILLION), used(SCOUT, 30, 2 * MILLION)],
        prices: vec![
            priced_from(0, 4_000_000),
            priced_from(LAST_TIME - 5 * HOUR, 8_000_000),
        ],
        kept: vec![kept(ANTHROPIC, 7, "reported-model")],
        ..Net::default()
    };
    let (mut cx, _) = seated(net, EDDY);
    press(&mut cx, "stats-range-week");
    press(&mut cx, "stats-priced");
    in_order(&cx, &["for 5.0M tokens", "Scout", "$32", "#general", "$32"]);
}

#[test]
fn hours_with_nothing_used_cost_nothing() {
    let net = Net {
        usage: vec![used(SCOUT, 30, MILLION)],
        prices: vec![price("reported-model")],
        ..Net::default()
    };
    let (mut cx, _) = seated(net, EDDY);
    press(&mut cx, "stats-priced");
    assert_eq!(what_the_switch_says(&cx), ON);
    let asked_nothing = "No model was asked anything in the last 24 hours.";
    in_order(&cx, &["$0", "for 0 tokens", asked_nothing]);
}

#[test]
fn all_that_an_unfolded_agent_pushes_down_slides_with_the_rows() {
    let net = Net {
        prices: vec![price("reported-model")],
        ..a_day_of_two()
    };
    let (mut cx, _) = seated(net, EDDY);
    press(&mut cx, "stats-priced");
    for key in [
        "section-price",
        "stats-paid-for",
        "section-models",
        "stats-health",
        "stats-about-the-price",
    ] {
        let motion = cx.interactivity(key).motion.as_ref();
        let slides = motion.is_some_and(|motion| motion.moves.is_some());
        assert!(slides, "{key}: {:?}", cx.texts());
    }
}

#[test]
fn a_model_that_charges_nothing_is_told_at_that_price() {
    let free = harness::ModelPrice {
        price: harness::Price::default(),
        ..price("reported-model")
    };
    let net = Net {
        prices: vec![free],
        ..a_day_of_two()
    };
    let (mut cx, _) = seated(net, EDDY);
    press(&mut cx, "stats-priced");
    assert_eq!(what_the_switch_says(&cx), ON);
    let usual = "2.0 times the usual 2.0M tokens a day";
    in_order(&cx, &["$0", "for 4.0M tokens", usual]);
}

#[test]
fn a_reader_who_asked_for_prices_opens_on_them_the_next_time() {
    let net = Net {
        prices: vec![price("reported-model")],
        ..a_day_of_two()
    };
    let (mut cx, _) = seated(net, EDDY);
    press(&mut cx, "stats-priced");
    press(&mut cx, "stats-range-week");
    let kept = cx.snapshot().unwrap();
    cx.restore_dressed::<Agents>(&kept, by_asks).unwrap();
    cx.host().stream::<ChainHeads>().send(Head {
        height: 9010,
        time: NOW,
        ..Head::default()
    });
    cx.run_until_parked();
    in_order(&cx, &["$24", "for 6.0M tokens", "Today", "By agent"]);
}

#[test]
fn where_no_model_used_has_a_price_the_page_says_so_in_place_of_the_switch() {
    let (cx, _) = seated(a_day_of_two(), EDDY);
    assert_eq!(what_the_switch_says(&cx), None, "{:?}", cx.texts());
    in_order(&cx, &["No price set", "4.0M", "tokens", "By agent"]);
}

#[test]
fn nothing_is_said_of_a_price_until_the_prices_are_read() {
    let net = Net {
        holds: Some(|query| matches!(query, harness::Query::Prices { .. })),
        ..a_day_of_two()
    };
    let (mut cx, net) = seated(net, EDDY);
    in_order(&cx, &["4.0M", "tokens", "By agent"]);
    assert_eq!(what_the_switch_says(&cx), None, "{:?}", cx.texts());
    assert!(!cx.has_text("No price set"), "{:?}", cx.texts());
    net.borrow_mut().holds = None;
    answer_held(&cx.host());
    cx.run_until_parked();
    assert!(cx.has_text("No price set"), "{:?}", cx.texts());
}

#[test]
fn the_switch_says_what_the_amounts_are_told_in_from_one_range_to_the_other() {
    let net = Net {
        usage: vec![
            of_model("another-model", ATLAS, 3, 9 * MILLION),
            used(SCOUT, 30, 3 * MILLION),
        ],
        prices: vec![price("reported-model")],
        ..Net::default()
    };
    let (mut cx, _) = seated(net, EDDY);
    assert_eq!(what_the_switch_says(&cx), None, "{:?}", cx.texts());
    press(&mut cx, "stats-range-week");
    assert_eq!(what_the_switch_says(&cx), OFF);
    in_order(&cx, &["12.0M", "tokens"]);
    press(&mut cx, "stats-priced");
    assert_eq!(what_the_switch_says(&cx), ON);
    in_order(&cx, &["$12", "for 3.0M tokens"]);
    press(&mut cx, "stats-range-day");
    assert_eq!(what_the_switch_says(&cx), None, "{:?}", cx.texts());
    in_order(&cx, &["No price set", "9.0M", "tokens"]);
    press(&mut cx, "stats-range-week");
    assert_eq!(what_the_switch_says(&cx), ON);
    in_order(&cx, &["$12", "for 3.0M tokens"]);
}

#[test]
fn prices_that_are_refused_leave_the_switch_off_and_are_asked_for_again() {
    let net = Net {
        refuses: Some(|query| matches!(query, harness::Query::Prices { .. })),
        prices: vec![price("reported-model")],
        ..a_day_of_two()
    };
    let (mut cx, shared) = seated(net, EDDY);
    assert!(cx.find("stats-prices-refused").is_none());
    press(&mut cx, "stats-priced");
    assert!(cx.find("stats-prices-refused").is_some());
    assert_eq!(what_the_switch_says(&cx), OFF);
    in_order(&cx, &["4.0M", "tokens"]);
    shared.borrow_mut().refuses = None;
    press(&mut cx, "stats-prices-retry");
    assert_eq!(what_the_switch_says(&cx), ON);
    in_order(&cx, &["$16", "for 4.0M tokens"]);
}

#[test]
fn hours_that_are_refused_say_so_and_are_asked_for_again() {
    let net = Net {
        refuses: Some(|query| matches!(query, harness::Query::UsageStretches { .. })),
        ..a_day_of_two()
    };
    let (mut cx, shared) = seated(net, EDDY);
    assert!(cx.find("stats-refused").is_some(), "{:?}", cx.texts());
    shared.borrow_mut().refuses = None;
    press(&mut cx, "stats-retry");
    assert!(cx.has_text("4.0M"), "{:?}", cx.texts());
}
