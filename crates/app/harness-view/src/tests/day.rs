//! An agent's last day on its page: what it says of the whole of it, of the hour under a hand and of
//! the one that is kept, what each piece of work is called there, and what a hand and a call draw.
use super::work::{
    ASKED_OF_PAYMENTS, INVOICES, REMINDERS, at_a_task, by_asks, by_work, in_lent_faces, in_order,
    spent_in, wears, working,
};
use super::*;
use crate::tokens::HOUR;
use view::wire::Node;
use view::{Point, ScrollDelta, ScrollSource, TouchPhase};

pub(super) const PAYMENTS_LINE: &str = "day-line-~7";
const INVOICES_LINE: &str = "day-line-ducktape-industries/task task 42";
const REMINDERS_LINE: &str = "day-line-ducktape-industries/task task 44";
const LINES: [&str; 3] = [PAYMENTS_LINE, INVOICES_LINE, REMINDERS_LINE];

/// Scout is at the payments, sent the invoices in this hour and wrote a reminder twelve before it.
fn a_day_of_three() -> Net {
    let mut net = working();
    net.usage.push(harness::UsageRecord {
        time: LAST_TIME - 12 * HOUR,
        ..spent_in(SCOUT, REMINDERS)
    });
    net.threads.push(at_a_task(REMINDERS, SCOUT));
    net
}

fn opened(net: Net, touch: bool, dress: fn(&mut Agents)) -> (TestAppContext, Shared) {
    let (mut cx, net) = seated_wearing(net, EDDY, dress);
    let (width, height) = match touch {
        true => (390., 844.),
        false => (1280., 800.),
    };
    cx.simulate_touch(touch);
    cx.simulate_resize(width, height);
    cx.run_until_parked();
    if touch {
        cx.simulate_click("agents-tab-agents");
        cx.run_until_parked();
    }
    cx.simulate_click("agent-12");
    cx.run_until_parked();
    (cx, net)
}

/// Its page, whose hours stand ten to a hundred pixels.
fn day_on(touch: bool) -> (TestAppContext, Shared) {
    day_of(a_day_of_three(), touch)
}

fn day_of(net: Net, touch: bool) -> (TestAppContext, Shared) {
    let (mut cx, net) = opened(net, touch, by_work);
    cx.simulate_bounds("day-hours-places", (0., 0.), (240., 26.));
    cx.run_until_parked();
    (cx, net)
}

fn listed(cx: &TestAppContext) -> Vec<&'static str> {
    let is_listed = |line: &&str| cx.find(line).is_some();
    LINES.into_iter().filter(is_listed).collect()
}

fn point(x: f32) -> Point<Pixels> {
    Point {
        x: px(x),
        y: px(13.),
    }
}

fn over(cx: &mut TestAppContext, x: f32) {
    let event = MouseMoveEvent {
        position: point(x),
        ..Default::default()
    };
    cx.simulate_mouse_move("day-hours", event);
}

fn slides(cx: &mut TestAppContext, touch_phase: TouchPhase, x: f32) {
    let event = ScrollEvent {
        position: point(195.),
        delta: ScrollDelta::Pixels(Point {
            x: px(x),
            y: px(0.),
        }),
        touch_phase,
        source: ScrollSource::Touch,
        ..Default::default()
    };
    cx.simulate_scroll_wheel("day-hours", event);
    cx.run_until_parked();
}

fn began(hours_ago: u64) -> u64 {
    LAST_TIME / HOUR * HOUR - hours_ago * HOUR
}

fn when(hours_ago: u64) -> String {
    let said = |time| design::clock(time).replacen(":00", "", 1);
    format!(
        "{} to {}",
        said(began(hours_ago)),
        said(began(hours_ago) + HOUR)
    )
}

fn says_the_whole_day(cx: &TestAppContext) {
    in_order(
        cx,
        &[
            "Last 24 hours",
            "3 things",
            "2 finished",
            "1 still open",
            "3 model calls",
            "Now",
        ],
    );
    assert!(!cx.has_text("At work"), "{:?}", cx.texts());
    assert_eq!(listed(cx), LINES);
}

#[test]
fn a_day_says_how_many_things_came_to_what_and_lists_them() {
    for touch in [false, true] {
        let (cx, _) = day_on(touch);
        says_the_whole_day(&cx);
        for title in [
            ASKED_OF_PAYMENTS,
            "Send invoices on the first of the month",
            "Remind whoever pays late",
        ] {
            assert!(
                cx.has_text(title),
                "touch {touch}, {title}: {:?}",
                cx.texts()
            );
        }
        let page = cx.texts();
        assert_eq!(page.contains(&"Done".to_owned()), !touch, "{page:?}");
    }
}

#[test]
fn work_asked_in_private_is_called_by_who_asked_it_and_quotes_nothing() {
    let mut net = a_day_of_three();
    net.frames[0] = (7, post(1, harness::SAID_PRIVATELY));
    let (cx, _) = opened(net, false, by_work);
    assert!(
        cx.has_text("Ada, in a private conversation"),
        "{:?}",
        cx.texts()
    );
    let quoted = format!("“{}”", harness::SAID_PRIVATELY);
    assert!(!cx.texts().iter().any(|text| text.contains(&quoted)));
}

#[test]
fn an_agents_other_look_has_the_same_day_and_a_line_there_opens_its_conversation() {
    let (mut cx, _) = opened(a_day_of_three(), false, by_asks);
    says_the_whole_day(&cx);
    cx.simulate_click(INVOICES_LINE);
    cx.run_until_parked();
    let page = cx.texts();
    assert!(!cx.has_text("Last 24 hours"), "{page:?}");
    assert!(cx.has_text("Send the invoices on time"), "{page:?}");
}

#[test]
fn an_hour_stays_kept_for_whoever_comes_back_from_one_of_its_lines() {
    let (mut cx, _) = opened(a_day_of_three(), false, by_asks);
    cx.simulate_click(&format!("day-hour-{}", began(0)));
    cx.run_until_parked();
    let of_the_hour = [PAYMENTS_LINE, INVOICES_LINE];
    assert_eq!(listed(&cx), of_the_hour);
    cx.simulate_click(INVOICES_LINE);
    cx.run_until_parked();
    cx.simulate_click("conversation-back");
    cx.run_until_parked();
    in_order(&cx, &["Since", "2 things"]);
    assert_eq!(listed(&cx), of_the_hour);
}

#[test]
fn a_line_opens_its_work() {
    let (mut cx, _) = day_on(false);
    cx.simulate_click(INVOICES_LINE);
    cx.run_until_parked();
    in_order(
        &cx,
        &["Send invoices", "42", "Ada", "Send the invoices on time"],
    );
}

#[test]
fn a_hand_over_an_hour_reads_it_and_draws_nothing_beside_the_day() {
    let (mut cx, _) = day_on(false);
    cx.memo_checks(false);
    cx.drawn_until_parked();
    over(&mut cx, 115.);
    let mut drawn = cx.memos_lowered();
    drawn.extend(cx.drawn_until_parked());
    let holds_the_day = ["stands", "agent-page", "agent-day"];
    let is_of_the_day =
        |id: &String| holds_the_day.contains(&id.as_str()) || id.starts_with("day-");
    assert!(drawn.iter().all(is_of_the_day), "{drawn:?}");
    in_order(&cx, &[&when(12), "1 thing", "1 finished", "1 model call"]);
    assert_eq!(listed(&cx), LINES, "no line moves under a hand");
    over(&mut cx, 5.);
    cx.run_until_parked();
    in_order(&cx, &[&when(23), "Asleep", "nothing ran"]);
    cx.simulate_hover("day-hours", false);
    cx.run_until_parked();
    says_the_whole_day(&cx);
}

#[test]
fn a_press_keeps_an_hour_and_lists_what_ran_in_it_until_the_next_lets_go() {
    let (mut cx, _) = day_on(false);
    let hour = format!("day-hour-{}", began(12));
    cx.simulate_click(&hour);
    cx.run_until_parked();
    in_order(&cx, &[&when(12), "1 thing"]);
    assert_eq!(listed(&cx), [REMINDERS_LINE]);
    over(&mut cx, 235.);
    cx.run_until_parked();
    in_order(&cx, &["Since", "2 things"]);
    assert_eq!(
        listed(&cx),
        [REMINDERS_LINE],
        "it reads and lists nothing else"
    );
    cx.simulate_hover("day-hours", false);
    cx.run_until_parked();
    in_order(&cx, &[&when(12), "1 thing"]);
    cx.simulate_click(&hour);
    cx.run_until_parked();
    says_the_whole_day(&cx);
}

#[test]
fn an_agents_page_opened_from_the_list_keeps_no_hour() {
    let (mut cx, _) = day_on(false);
    cx.simulate_click(&format!("day-hour-{}", began(12)));
    cx.run_until_parked();
    cx.simulate_click("agent-back");
    cx.run_until_parked();
    cx.simulate_click("agent-12");
    cx.run_until_parked();
    says_the_whole_day(&cx);
}

#[test]
fn a_finger_reads_the_hours_it_slides_over_and_keeps_the_one_it_is_lifted_at() {
    let (mut cx, _) = day_on(true);
    slides(&mut cx, TouchPhase::Started, -10.);
    slides(&mut cx, TouchPhase::Moved, -70.);
    in_order(&cx, &[&when(12), "1 thing"]);
    assert_eq!(listed(&cx), LINES);
    slides(&mut cx, TouchPhase::Ended, 0.);
    in_order(&cx, &[&when(12), "1 thing"]);
    assert_eq!(listed(&cx), [REMINDERS_LINE]);
}

#[test]
fn a_model_call_more_draws_the_day_and_nothing_beside_it() {
    let (mut cx, net) = day_on(false);
    let changes = cx.host().stand::<harness::Harness>();
    cx.memo_checks(false);
    cx.drawn_until_parked();
    net.borrow_mut().usage.push(spent_in(SCOUT, 7));
    changes.moved();
    let drawn = cx.drawn_until_parked();
    in_order(&cx, &["3 things", "4 model calls"]);
    assert!(drawn.contains("agent-day"), "{drawn:?}");
    let shown = cx.memos_lowered_for();
    for id in ["agent-head", "agent-profile", "agent-record"] {
        assert!(!drawn.contains(id), "{id}: {shown:?}");
    }
}

#[test]
fn work_that_failed_is_said_first_and_in_the_hour_it_failed_in() {
    let mut net = a_day_of_three();
    net.failing = vec![harness::FinalError {
        time: LAST_TIME - 12 * HOUR,
        ..failing::failing(REMINDERS, 1)
    }];
    let (mut cx, _) = opened(net, false, by_work);
    in_order(
        &cx,
        &[
            "3 things",
            "1 stopped on an error",
            "1 finished",
            "1 still open",
            "Remind whoever pays late",
            "Stopped on an error",
        ],
    );
    cx.simulate_bounds("day-hours-places", (0., 0.), (240., 26.));
    over(&mut cx, 115.);
    cx.run_until_parked();
    in_order(&cx, &[&when(12), "1 thing", "1 stopped on an error"]);
    over(&mut cx, 235.);
    cx.run_until_parked();
    in_order(&cx, &["2 things", "1 finished", "1 still open"]);
}

#[test]
fn a_day_of_one_piece_is_called_by_it_and_lists_nothing() {
    let mut net = working();
    net.usage.retain(|spent| spent.conversation != INVOICES);
    let (mut cx, _) = opened(net, false, by_work);
    in_order(
        &cx,
        &["Last 24 hours", "1 model call", ASKED_OF_PAYMENTS, "Now"],
    );
    assert_eq!(listed(&cx), [""; 0]);
    cx.simulate_bounds("day-hours-places", (0., 0.), (240., 26.));
    over(&mut cx, 235.);
    cx.run_until_parked();
    in_order(&cx, &["Since", "At work", "1 model call"]);
}

#[test]
fn a_day_nothing_ran_in_says_so_once() {
    for touch in [false, true] {
        let mut net = Net::default();
        net.usage.clear();
        for thread in &mut net.threads {
            thread.asking = Asking::Idle;
            thread.last_time = 1;
        }
        let (cx, _) = opened(net, touch, by_work);
        in_order(&cx, &["Last 24 hours", "Nothing ran", "Now"]);
        assert!(!cx.has_text("Nothing in the last day"), "{:?}", cx.texts());
    }
}

#[test]
fn its_day_says_who_an_agent_is_and_the_head_above_it_is_one_line() {
    let (mut cx, _) = day_on(false);
    let of_the_head = ["agent-state", "agent-sentence"];
    let is_there = |cx: &TestAppContext, id| cx.find(id).is_some();
    assert!(
        ["agent-back", "agent-name"]
            .iter()
            .all(|id| is_there(&cx, id))
    );
    assert_eq!(of_the_head.map(|id| is_there(&cx, id)), [false, false]);
    cx.simulate_click("agent-tab-setup");
    cx.run_until_parked();
    assert!(
        ["agent-back", "agent-name"]
            .iter()
            .all(|id| is_there(&cx, id))
    );
    assert_eq!(of_the_head.map(|id| is_there(&cx, id)), [true, true]);
}

fn above(cx: &TestAppContext, key: &str) -> Vec<String> {
    fn is_past(node: &Node, key: &str, said: &mut Vec<String>) -> bool {
        if node.key() == Some(key) {
            return true;
        }
        said.extend(node.text().map(str::to_owned));
        node.children()
            .iter()
            .any(|child| is_past(child, key, said))
    }
    let mut said = Vec::new();
    assert!(is_past(cx.root(), key, &mut said), "{key}: {said:?}");
    said
}

#[test]
fn a_press_on_a_tab_changes_nothing_above_the_tabs() {
    for touch in [false, true] {
        let (mut cx, _) = day_on(touch);
        let stands = above(&cx, "agent-tabs");
        for tab in ["metrics", "calls", "setup", "work"] {
            cx.simulate_click(&format!("agent-tab-{tab}"));
            cx.run_until_parked();
            assert_eq!(above(&cx, "agent-tabs"), stands, "{tab}");
        }
    }
}

#[test]
fn an_agents_face_says_the_same_over_each_tab_and_in_its_sheet() {
    for touch in [false, true] {
        let (mut cx, _) = day_of(in_lent_faces(a_day_of_three()), touch);
        let worn = wears(&cx, "day-face");
        assert_eq!(worn, (2, true), "Scout is at work");
        cx.simulate_click("agent-tab-setup");
        cx.run_until_parked();
        assert_eq!(wears(&cx, "agent-face"), worn, "touch {touch}");
        if touch {
            cx.simulate_click("agent-actions");
            cx.run_until_parked();
            assert_eq!(wears(&cx, "agent-sheet-face"), worn);
        }
    }
}

#[test]
fn an_agent_still_read_stands_as_tall_as_its_day_in_a_window_of_each_width() {
    let in_a_window = |across: f32, is_held: bool| {
        let (mut cx, net) = seated_wearing(a_day_of_three(), EDDY, by_work);
        cx.simulate_resize(across, 800.);
        cx.run_until_parked();
        if is_held {
            net.borrow_mut().holds = Some(|_| true);
        }
        cx.simulate_click("agent-12");
        cx.run_until_parked();
        cx
    };
    let tall = |cx: &TestAppContext, node: &Node| {
        let style = node.style()?;
        cx.styles()[style].size.height
    };
    let hours = [880., 1280.].map(|across| {
        let day = in_a_window(across, false);
        let hours = tall(&day, &day.node("day-hours-and-axis").children()[0]);
        let to_come = in_a_window(across, true);
        let shapes = &to_come.node("agent-loading").children()[0];
        let day_to_come = shapes.children().last().unwrap();
        let hours_to_come = day_to_come.children().last().unwrap();
        assert_eq!(tall(&to_come, hours_to_come), hours, "{across} across");
        hours
    });
    assert_ne!(hours[0], hours[1], "the day is smaller beside the list");
}

#[test]
fn every_conversation_stands_under_the_tab_that_leads_there() {
    for touch in [false, true] {
        let (mut cx, _) = day_on(touch);
        cx.simulate_click("agent-conversations");
        cx.run_until_parked();
        assert!(
            cx.find("agent-sessions-listed").is_some(),
            "{:?}",
            cx.texts()
        );
        assert_eq!(cx.interactivity("agent-tab-work").aria.selected, Some(true));
        cx.simulate_click("agent-tab-work");
        cx.run_until_parked();
        assert!(cx.find("agent-record").is_some(), "{:?}", cx.texts());
    }
}

#[test]
fn on_a_phone_the_sheet_offers_the_way_to_an_agent_that_no_head_above_its_day_does() {
    let (mut cx, _) = day_on(true);
    assert!(cx.find("agent-open").is_none());
    cx.simulate_click("agent-actions");
    cx.run_until_parked();
    cx.simulate_click("agent-sheet-open");
    cx.run_until_parked();
    assert!(cx.find("agent-sheet").is_none(), "{:?}", cx.texts());
    assert_eq!(cx.host().visited(LinkPlace::Here).len(), 1);
}

#[test]
fn an_agent_whose_day_could_not_be_read_is_told_by_its_head() {
    for touch in [false, true] {
        let mut net = working();
        net.refuses = Some(|query| matches!(query, harness::Query::UsageThreadHours { .. }));
        let (cx, _) = opened(net, touch, by_work);
        assert!(!cx.has_text("Last 24 hours"), "{:?}", cx.texts());
        for id in ["agent-back", "agent-name", "agent-state"] {
            let is_there = cx.find(id).is_some();
            let is_the_title_rows = touch && id != "agent-state";
            assert!(is_there || is_the_title_rows, "{id}: {:?}", cx.texts());
        }
    }
}

#[test]
fn an_agents_page_has_its_way_back_while_the_list_of_agents_is_not_read() {
    let mut net = working();
    net.refuses = Some(|query| matches!(query, harness::Query::Setups { .. }));
    let (mut cx, _) = seated_wearing(net, EDDY, by_work);
    let route = SCOUT.to_string();
    cx.host().stream::<HostRoute>().send(route);
    cx.run_until_parked();
    assert!(cx.find("agent-page").is_some(), "{:?}", cx.texts());
    assert!(cx.find("agent-name").is_none(), "{:?}", cx.texts());
    assert!(cx.find("agent-back").is_some(), "{:?}", cx.texts());
}
