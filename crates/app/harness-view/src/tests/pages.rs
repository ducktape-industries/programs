//! A tab, a range or a page opened stays off the screen until it is read, with what stood there
//! before it in its place; what is read says one thing of itself, and a field says what is wrong in it.
use super::conversation::tells;
use super::day::PAYMENTS_LINE;
use super::work::{ASKED_OF_PAYMENTS, by_work, working};
use super::*;
use view::Length;
use view::accesskit::Invalid;
use view::wire::Node;

type Asks = fn(&harness::Query) -> bool;

fn holds(net: &Shared, asks: Asks) {
    net.borrow_mut().holds = Some(asks);
}

fn answers_all(cx: &mut TestAppContext, net: &Shared) {
    net.borrow_mut().holds = None;
    answer_held(&cx.host());
    cx.run_until_parked();
}

fn said_on(cx: &TestAppContext, room: &str, page: &str) -> Vec<String> {
    let is_it = |node: &&Node| node.identity().and_then(|id| id.name()) == Some(page);
    let page = cx.node(room).children().iter().find(is_it);
    written_in(page.expect("the page stands there"))
}

fn pages_in(cx: &TestAppContext, room: &str) -> Vec<String> {
    let pages = cx.node(room).children().iter();
    let named = pages.filter_map(|page| page.identity()?.name());
    named.map(str::to_owned).collect()
}

fn of_the_calls(query: &harness::Query) -> bool {
    matches!(query, harness::Query::UsageCalls { .. })
}

fn of_the_figures(query: &harness::Query) -> bool {
    matches!(
        query,
        harness::Query::UsageStats { .. } | harness::Query::UsageSums { .. }
    )
}

fn of_what_was_said(query: &harness::Query) -> bool {
    matches!(query, harness::Query::Moments { .. })
}

#[test]
fn a_conversation_read_after_its_page_opened_gives_the_page_its_name() {
    let (mut cx, net) = seated(Net::default(), EDDY);
    let titled = |cx: &TestAppContext| cx.host().requests::<HostTitle>().last().cloned();
    holds(&net, |_| true);
    cx.host()
        .stream::<HostRoute>()
        .send(harness::conversation_path(SCOUT, 7).join("/"));
    cx.run_until_parked();
    assert_eq!(titled(&cx).as_deref(), Some(""));
    answers_all(&mut cx, &net);
    assert_eq!(titled(&cx).as_deref(), Some("#general · 7"));
}

#[test]
fn an_agents_tab_stands_until_the_one_picked_is_read() {
    for phone in [false, true] {
        let (mut cx, net) = conversation::listed(Net::default(), phone);
        presses(&mut cx, &["agent-tab-metrics"]);
        tells(&cx, "agent-tab", &["Tokens", "reported-model"]);
        holds(&net, of_the_calls);
        presses(&mut cx, &["agent-tab-calls"]);
        let is_picked = cx.interactivity("agent-tab-calls").aria.selected;
        assert_eq!(is_picked, Some(true), "the press shows at once");
        assert_eq!(pages_in(&cx, "agent-tab"), ["Metrics", "Calls"]);
        tells(&cx, "Metrics", &["Tokens", "reported-model"]);
        answers_all(&mut cx, &net);
        assert_eq!(pages_in(&cx, "agent-tab"), ["Calls"]);
        tells(&cx, "agent-tab", &["reported-model"]);
    }
}

#[test]
fn a_ranges_figures_stand_until_the_next_ranges_are_read() {
    let (mut cx, net) = seated(Net::default(), EDDY);
    presses(&mut cx, &["agent-12"]);
    let of_the_week = pages_in(&cx, "usage-figures");
    let said = said_on(&cx, "usage-figures", &of_the_week[0]);
    assert!(!said.is_empty());
    holds(&net, of_the_figures);
    presses(&mut cx, &["usage-span-24h"]);
    let turning = pages_in(&cx, "usage-figures");
    assert_eq!(turning.len(), 2, "{turning:?}");
    assert_eq!(turning[..1], of_the_week);
    assert_eq!(said_on(&cx, "usage-figures", &turning[0]), said);
    answers_all(&mut cx, &net);
    assert_eq!(pages_in(&cx, "usage-figures"), turning[1..]);
}

fn of_the_tabs_count(query: &harness::Query) -> bool {
    matches!(
        query,
        harness::Query::UsageSums {
            spreads: Some(false),
            ..
        }
    )
}

#[test]
fn the_tab_counts_the_calls_the_figures_under_it_do() {
    let three_days = 3 * 24 * 3_600_000;
    let of_today = interval_usage::sample();
    let earlier = harness::UsageRecord {
        event: 2,
        time: of_today.time - three_days,
        started: of_today.started.map(|at| at - three_days),
        finished: of_today.finished.map(|at| at - three_days),
        ..of_today.clone()
    };
    let both = Net {
        usage: vec![earlier, of_today],
        ..Net::default()
    };
    let (mut cx, net) = seated(both, EDDY);
    presses(&mut cx, &["agent-12"]);
    assert!(cx.has_text("Calls · 2"), "{:?}", cx.texts());
    holds(&net, of_the_tabs_count);
    presses(&mut cx, &["usage-span-24h"]);
    for text in ["0 of 1 model and tool call", "Calls · 1"] {
        assert!(cx.has_text(text), "{text}: {:?}", cx.texts());
    }
}

#[test]
fn a_range_that_is_refused_says_why_where_the_last_ones_figures_stood() {
    let (mut cx, net) = seated(Net::default(), EDDY);
    presses(&mut cx, &["agent-12"]);
    let of_the_week = pages_in(&cx, "usage-figures");
    net.borrow_mut().refuses = Some(of_the_figures);
    presses(&mut cx, &["usage-span-24h"]);
    let turned = pages_in(&cx, "usage-figures");
    assert_eq!(turned.len(), 1, "{turned:?}");
    assert_ne!(turned, of_the_week);
    assert!(cx.find("usage-refused").is_some(), "{:?}", cx.texts());
    assert!(cx.find("usage-kept-refused").is_none(), "it is said once");
    net.borrow_mut().refuses = None;
    presses(&mut cx, &["usage-retry"]);
    assert_eq!(pages_in(&cx, "usage-figures"), turned);
    assert!(cx.find("usage-refused").is_none(), "{:?}", cx.texts());
}

#[test]
fn an_agents_page_is_one_visit_whatever_tab_and_range_it_stands_on() {
    use view::methods::{HostNavigate, HostReturn, Navigation};
    let (mut cx, _) = seated(Net::default(), EDDY);
    presses(&mut cx, &["agent-12"]);
    let agent = [Navigation::Visit("12".into())];
    assert_eq!(cx.host().requests::<HostNavigate>(), agent);
    for tab in ["agent-tab-setup", "agent-tab-calls", "agent-tab-metrics"] {
        cx.simulate_turn(tab);
    }
    presses(&mut cx, &["usage-span-24h"]);
    assert_eq!(cx.host().requests::<HostNavigate>(), agent);
    cx.simulate_turn("agent-tab-calls");
    presses(&mut cx, &["agent-tab-conversations", "thread-7"]);
    cx.host().stream::<HostReturn>().send("12".into());
    cx.run_until_parked();
    let picked = cx.interactivity("agent-tab-conversations").aria.selected;
    assert_eq!(picked, Some(true), "the tab it was left on");
}

#[test]
fn calls_that_are_refused_over_those_of_another_range_say_why() {
    let (mut cx, net) = seated(Net::default(), EDDY);
    let to_the_figures = ["agent-tab-metrics", "usage-span-24h"];
    presses(&mut cx, &["agent-12", "agent-tab-calls"]);
    presses(&mut cx, &to_the_figures);
    net.borrow_mut().refuses = Some(of_the_calls);
    presses(&mut cx, &["agent-tab-calls"]);
    assert_eq!(pages_in(&cx, "agent-tab"), ["Calls"]);
    assert!(cx.find("usage-calls-refused").is_some(), "{:?}", cx.texts());
}

#[test]
fn a_range_of_everyones_that_is_refused_says_why_where_the_last_one_stood() {
    const ROOM: &str = "stats-counted";
    let refused: [(Asks, &str); 2] = [
        (
            |query| matches!(query, harness::Query::UsageStretches { .. }),
            "stats-refused",
        ),
        (
            |query| matches!(query, harness::Query::UsageStats { .. }),
            "stats-pieces-refused",
        ),
    ];
    for (asks, said) in refused {
        let (mut cx, net) = seated(working(), EDDY);
        net.borrow_mut().refuses = Some(asks);
        presses(&mut cx, &["stats-range-week"]);
        assert_eq!(pages_in(&cx, ROOM), ["week"], "{said}");
        assert!(cx.find(said).is_some(), "{said}: {:?}", cx.texts());
    }
}

#[test]
fn the_models_of_a_provider_that_are_refused_over_anothers_say_why() {
    let mut net = Net::default();
    net.models.push("openai".into());
    let (mut cx, net) = seated(net, EDDY);
    presses(&mut cx, &["agents-create", "create-provider-anthropic"]);
    assert!(cx.find("create-model-claude-listed").is_some());
    net.borrow_mut().refuses = Some(|query| matches!(query, harness::Query::ProviderModels { .. }));
    presses(&mut cx, &["create-provider-openai"]);
    assert!(
        cx.find("create-model-refused").is_some(),
        "{:?}",
        cx.texts()
    );
}

#[test]
fn the_agents_rows_change_once_with_all_that_is_told_of_the_range() {
    const ROOM: &str = "stats-counted";
    let (mut cx, net) = seated(working(), EDDY);
    let of_the_day = pages_in(&cx, ROOM);
    let said = said_on(&cx, ROOM, &of_the_day[0]);
    assert!(said.contains(&"#general".to_owned()), "{said:?}");
    holds(&net, |query| {
        matches!(query, harness::Query::UsageStats { .. })
    });
    presses(&mut cx, &["stats-range-week"]);
    assert_eq!(pages_in(&cx, ROOM), [of_the_day[0].as_str(), "week"]);
    assert_eq!(said_on(&cx, ROOM, &of_the_day[0]), said);
    answers_all(&mut cx, &net);
    assert_eq!(pages_in(&cx, ROOM), ["week"]);
    let said = said_on(&cx, ROOM, "week");
    assert!(said.contains(&"#general".to_owned()), "{said:?}");
}

fn of_the_tally(query: &harness::Query) -> bool {
    matches!(query, harness::Query::Tally { .. })
}

#[test]
fn a_conversations_progress_stands_until_its_record_is_read() {
    for phone in [false, true] {
        let (mut cx, net) = conversation::listed(conversation::under_way(), phone);
        holds(&net, of_the_tally);
        presses(&mut cx, &[conversation::ITS_ROW]);
        let room = "conversation-tab";
        assert_eq!(pages_in(&cx, room), ["progress"]);
        let said = said_on(&cx, room, "progress");
        assert!(!said.is_empty());
        presses(&mut cx, &["conversation-tab-record"]);
        assert_eq!(pages_in(&cx, room), ["progress", "record"]);
        assert_eq!(said_on(&cx, room, "progress"), said);
        answers_all(&mut cx, &net);
        assert_eq!(pages_in(&cx, room), ["record"]);
    }
}

#[test]
fn what_is_shown_of_a_record_stands_until_the_next_picked_is_read() {
    for phone in [false, true] {
        let (mut cx, net) = record::record_of(Net::default(), phone);
        let room = "record-picked";
        assert_eq!(pages_in(&cx, room), ["7-All"]);
        let said = said_on(&cx, room, "7-All");
        assert!(!said.is_empty());
        holds(&net, of_what_was_said);
        presses(&mut cx, &["record-pick-messages"]);
        assert_eq!(pages_in(&cx, room), ["7-All", "7-Messages"]);
        assert_eq!(said_on(&cx, room, "7-All"), said);
        answers_all(&mut cx, &net);
        assert_eq!(pages_in(&cx, room), ["7-Messages"]);
    }
}

#[test]
fn work_opens_with_what_each_was_asked_and_never_with_its_number() {
    let mut net = working();
    net.topics.clear();
    net.holds = Some(of_what_was_said);
    let (mut cx, net) = seated_wearing(net, EDDY, by_work);
    let is_numbered = |cx: &TestAppContext| {
        let texts = cx.texts();
        texts.iter().any(|text| text.contains("Conversation "))
    };
    assert!(!is_numbered(&cx), "{:?}", cx.texts());
    presses(&mut cx, &["home-tab-stats"]);
    presses(&mut cx, &["home-tab-work"]);
    assert!(!is_numbered(&cx), "{:?}", cx.texts());
    assert_eq!(pages_in(&cx, "home-tab").len(), 2);
    answers_all(&mut cx, &net);
    assert!(!is_numbered(&cx), "{:?}", cx.texts());
}

#[test]
fn a_piece_of_work_is_blank_until_what_it_was_asked_is_read_and_not_called_by_its_room() {
    let mut net = working();
    net.topics.clear();
    net.holds = Some(of_what_was_said);
    let (mut cx, net) = seated_wearing(net, EDDY, by_work);
    presses(&mut cx, &["agent-12"]);
    let line = |cx: &TestAppContext| match cx.find(PAYMENTS_LINE) {
        Some(line) => written_in(line),
        None => Vec::new(),
    };
    let unread = line(&cx);
    let is_called_by_its_room = unread.iter().any(|said| said.contains("general"));
    assert!(!is_called_by_its_room, "{unread:?}");
    answers_all(&mut cx, &net);
    let read = line(&cx);
    assert!(read.contains(&ASKED_OF_PAYMENTS.to_owned()), "{read:?}");
}

#[test]
fn work_whose_name_was_refused_is_not_blanked_as_it_is_asked_for_again() {
    fn of_names(query: &harness::Query) -> bool {
        matches!(query, harness::Query::Topic { .. })
    }
    let mut net = working();
    net.refuses = Some(of_names);
    let (mut cx, net) = seated_wearing(net, EDDY, by_work);
    let changes = cx.host().stand::<harness::Harness>();
    let blanks = |cx: &TestAppContext| {
        let texts = cx.texts();
        texts.iter().filter(|text| text.trim().is_empty()).count()
    };
    let before = blanks(&cx);
    net.borrow_mut().refuses = None;
    holds(&net, of_names);
    changes.moved();
    cx.run_until_parked();
    assert_eq!(blanks(&cx), before, "{:?}", cx.texts());
}

#[test]
fn work_that_came_to_rest_with_no_answer_is_not_called_answered() {
    let mut net = working();
    net.frames.retain(|(id, frame)| *id != 7 || frame.seq == 1);
    net.threads[0].frames = 1;
    net.threads[0].last_stop = Some(Stop::EndTurn);
    net.under_way.clear();
    let (cx, _) = seated_wearing(net, EDDY, by_work);
    let drawn = cx.texts();
    let of_scout = drawn.iter().filter(|text| text.starts_with("Scout · "));
    let of_scout: Vec<&String> = of_scout.collect();
    assert!(
        !of_scout.contains(&&"Scout · Answered".to_owned()),
        "{drawn:?}"
    );
}

#[test]
fn work_whose_answer_is_still_read_is_not_said_to_have_none() {
    let mut net = working();
    net.topics.clear();
    net.under_way.clear();
    net.owed = |_, _| None;
    net.holds = Some(of_what_was_said);
    let (mut cx, net) = seated_wearing(net, EDDY, by_work);
    let is_at_rest = |cx: &TestAppContext| {
        let texts = cx.texts();
        texts.iter().any(|text| text.contains("At rest"))
    };
    assert!(!is_at_rest(&cx), "{:?}", cx.texts());
    assert!(!cx.has_text("Scout · Answered"), "{:?}", cx.texts());
    answers_all(&mut cx, &net);
    let texts = cx.texts();
    let is_told = texts.iter().any(|text| text.starts_with("Scout · "));
    assert!(is_told, "{texts:?}");
}

fn asks_the_model(cx: &mut TestAppContext) {
    presses(cx, &["agent-12", "agent-tab-conversations", "thread-7"]);
    opens_its_usage(cx);
}

fn run_elsewhere() -> Net {
    let mut net = Net {
        contexts: vec![(7, super::context::report())],
        ..Net::default()
    };
    let row = &mut net.threads[0];
    row.context = Fill::Measured(0);
    row.last_stop = None;
    row.frames = 4;
    let usage = Usage {
        input: 390_000,
        ..Usage::default()
    };
    let turn = Body::Turn {
        model: SONNET.into(),
        config: SNAPSHOT,
        said: vec![Said::Text("Invoices went out.".into())],
        stop: Stop::EndTurn,
        usage,
    };
    net.frames.push((7, frame(4, turn)));
    net
}

#[test]
fn a_context_still_read_is_not_said_to_be_unmeasured() {
    let mut net = run_elsewhere();
    net.holds = Some(|query| matches!(query, harness::Query::Context { .. }));
    let (mut cx, net) = seated(net, EDDY);
    asks_the_model(&mut cx);
    assert!(cx.find("thread-context").is_some(), "{:?}", cx.texts());
    assert!(!cx.has_text("Not measured yet"), "{:?}", cx.texts());
    answers_all(&mut cx, &net);
    tells(&cx, "thread-context", &["50,000"]);
}

#[test]
fn a_conversation_that_was_answered_does_not_say_nothing_was_asked_of_it() {
    let (mut cx, _) = seated(run_elsewhere(), EDDY);
    asks_the_model(&mut cx);
    let texts = cx.texts();
    assert!(!cx.has_text("0 tokens"), "{texts:?}");
    assert!(!cx.has_text("Nothing asked yet"), "{texts:?}");
    let label = "Context at the last model call";
    tells(&cx, "thread-context", &[label, "50,000"]);
    assert!(cx.has_text("Context now · 50.0k"), "{texts:?}");
}

const A_DATE_IN_EMS_OF_INTER: f32 = 6.89;

fn drawn(length: Option<impl Into<Length>>) -> f32 {
    view::testing::drawn_px(length.map(Into::into)).expect("a length that is said")
}

#[test]
fn the_dates_of_a_range_have_room_for_a_whole_date() {
    for phone in [false, true] {
        let (mut cx, _) = seated(Net::default(), EDDY);
        cx.simulate_touch(phone);
        cx.run_until_parked();
        presses(&mut cx, &["agent-12", "usage-span-custom"]);
        for date in ["usage-from", "usage-to"] {
            let field = cx.style(date);
            let words = A_DATE_IN_EMS_OF_INTER * drawn(field.text.font_size);
            let inset = drawn(field.padding.left) + drawn(field.padding.right);
            let edge = drawn(field.border_widths.left) + drawn(field.border_widths.right);
            let room = cx.style(&format!("{date}-room"));
            let (has, needs) = (drawn(room.size.width), words + inset + edge);
            assert!(has >= needs, "{date}, phone {phone}: {has} of {needs}");
            assert_eq!(room.flex_shrink, Some(0.), "{date}, phone {phone}");
        }
    }
}

fn wrong_in(cx: &TestAppContext, field: &str) -> bool {
    let Node::Field { options, .. } = cx.node(field) else {
        panic!("{field} is a field");
    };
    options.invalid == Some(Invalid::True)
}

fn is_said_aloud(cx: &TestAppContext, line: &str) -> bool {
    cx.interactivity(line).role == Some(view::Role::Alert)
}

const NO_NUMBER: &str = "Max output tokens is a whole number, at least 1.";

#[test]
fn a_field_that_takes_a_number_says_so_as_words_are_typed_in_it() {
    for phone in [false, true] {
        let (mut cx, _) = seated(Net::default(), EDDY);
        cx.simulate_touch(phone);
        cx.run_until_parked();
        presses(&mut cx, &["agents-create"]);
        assert!(!wrong_in(&cx, "create-max-tokens"));
        cx.simulate_input("create-max-tokens", "lots");
        cx.run_until_parked();
        assert!(wrong_in(&cx, "create-max-tokens"));
        assert!(cx.has_text(NO_NUMBER), "{:?}", cx.texts());
        assert!(is_said_aloud(&cx, "create-max-tokens-problem"));
        cx.simulate_input("create-max-tokens", "");
        cx.run_until_parked();
        assert!(!wrong_in(&cx, "create-max-tokens"), "it is being written");
        assert!(!wrong_in(&cx, "create-name"), "nobody sent it empty yet");
        presses(&mut cx, &["create-next"]);
        assert!(wrong_in(&cx, "create-name"));
        assert!(is_said_aloud(&cx, "create-name-problem"));
        assert!(cx.find("create-problem").is_none(), "{:?}", cx.texts());
        cx.simulate_input("create-name", "Rover");
        cx.run_until_parked();
        assert!(!wrong_in(&cx, "create-name"));
    }
}

#[test]
fn the_form_of_a_new_agent_opens_with_the_providers_it_offers() {
    let (mut cx, _) = seated(Net::default(), EDDY);
    cx.host().never::<Query<harness_provider_trait::Asked>>();
    presses(&mut cx, &["agents-create"]);
    let turning = ["with the agents", "alone"];
    assert_eq!(pages_in(&cx, "agents-screen"), turning);
    cx.host()
        .handle::<Query<harness_provider_trait::Asked>>(|query| {
            Ok(match query {
                harness_provider_trait::Query::Providers { .. } => {
                    harness_provider_trait::Reply::Providers(Vec::new())
                }
                _ => harness_provider_trait::Reply::Provider(None),
            })
        });
    cx.host()
        .answer_held::<Query<harness_provider_trait::Asked>>();
    cx.run_until_parked();
    assert_eq!(pages_in(&cx, "agents-screen"), ["alone"]);
    assert!(cx.has_text("No node holds a model account yet: add one in Models."));
}
