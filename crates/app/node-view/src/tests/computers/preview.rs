//! A computer running in its owner's app: who can ask to see lines, what the owner reads and what a press sends.
use abi::role::halo::{LOGS_LANE, LogLines, LogShow, LogShown};
use delivery::Seeds;
use halo_contract::{LogAsked, LogSeen};
use sha2::{Digest as _, Sha256};
use view::methods::{FollowLane, HostMethods, HostRandom, Hosted, LaneHeard};
use view::testing::laid::laid_within;

use super::logs::{keeps, opened};
use super::*;

const LOG: &str = "24 2026-12-31T09:07:52.311090Z - halo on\n25 2026-12-31T09:08:00.109876Z 220 program writing two files\n";
const REVIEW: &str = "nodes-review-11";
const YES: &str = "nodes-log-yes";
const NO: &str = "nodes-log-no";
const AGAIN: &str = "nodes-log-again";

fn waiting() -> (TestAppContext, Shared) {
    let ask = LogAsked {
        ask: 11,
        by: 20,
        program: SHELL.into(),
        before: Some(230),
        lines: 100,
        since_ms: 321,
    };
    let (cx, world) = opened(Logs {
        asks_each_time: true,
        asks: vec![ask],
        readers: Vec::new(),
        ..keeps()
    });
    cx.host().handle::<HostRandom>(|n| Ok(vec![7; n as usize]));
    (cx, world)
}

fn file(cx: &TestAppContext, text: &str) -> Vec<u8> {
    let follow = cx.host().requests::<FollowLane>().pop().unwrap();
    assert_eq!(follow.lane, "halo/logs");
    assert_eq!(follow.node, SHED);
    let ask: LogShow = abi::decode(&follow.ask).unwrap();
    assert_eq!(ask.program, SHELL);
    assert_eq!(ask.before, Some(230));
    assert_eq!(ask.lines, 100);
    let answer: LogShown = Ok(Open::of(&LogLines {
        text: text.into(),
        older: None,
    }));
    let seeds = Seeds::of(&[1; Seeds::DRAWN]);
    delivery::seal(ask.to, &seeds, &abi::encode(&answer)).unwrap()
}

fn comes(cx: &mut TestAppContext, event: LaneHeard) {
    cx.host().stream::<FollowLane>().send(event);
    cx.run_until_parked();
}

fn show(cx: &mut TestAppContext, text: &str) {
    let file = file(cx, text);
    comes(cx, LaneHeard::Opened);
    comes(cx, LaneHeard::Bytes(file));
    comes(cx, LaneHeard::Finished);
}

fn answer(lets: Option<LogSeen>) -> Op {
    Op::AnswerLogAsk {
        node: SHED.to_vec(),
        ask: 11,
        lets,
    }
}

#[test]
fn no_other_view_can_ask_as_the_owner_to_see_a_log() {
    assert!(!<Nodes as View>::SHARED_LANES.contains(&LOGS_LANE));
}

#[test]
fn the_owner_sees_the_whole_answer_before_a_yes_and_sends_what_they_saw_not_the_latest_lines() {
    let (mut cx, world) = waiting();
    assert_eq!(
        texts_of(&cx, "nodes-review-11-row"),
        ["scout", "Commands", "Review"]
    );
    assert!(cx.host().requests::<FollowLane>().is_empty());
    click(&mut cx, REVIEW);
    assert!(cx.find(NO).is_some());
    assert!(cx.find(YES).is_none());
    let file = file(&cx, LOG);
    comes(&mut cx, LaneHeard::Opened);
    comes(&mut cx, LaneHeard::Bytes(file[..20].to_vec()));
    comes(&mut cx, LaneHeard::Opened);
    for half in file.chunks(file.len().div_ceil(2)) {
        comes(&mut cx, LaneHeard::Bytes(half.to_vec()));
    }
    assert!(cx.find(YES).is_none());
    assert!(!shows(&cx, "writing two files"));
    comes(&mut cx, LaneHeard::Finished);
    for shown in [
        "scout asks to read these 2 lines",
        "Commands logged this on shed",
        "311090 · - · halo",
        "109876 · run 220 · program",
        "writing two files",
        "Everyone in Workshop",
        "Allow these 2 lines",
    ] {
        assert!(shows(&cx, shown), "{shown} in {:?}", cx.texts());
    }
    assert!(sent(&cx).is_empty());
    world.borrow_mut().refuses = Some("not your computer".into());
    click(&mut cx, YES);
    assert!(shows(&cx, "not your computer"));
    assert!(cx.find(YES).is_some());
    assert_eq!(cx.host().requests::<FollowLane>().len(), 1);
    click(&mut cx, YES);
    let op = answer(Some(LogSeen {
        before: 26,
        lines: 2,
        sha256: Sha256::digest(LOG.as_bytes()).into(),
    }));
    assert_eq!(sent(&cx), [op.clone(), op]);
    assert!(shows(&cx, say!(log_allowed)), "{:?}", cx.texts());
    assert!(cx.find(YES).is_none() && cx.find(NO).is_none());
}

#[test]
fn even_when_the_computer_never_answers_the_notification_opens_a_way_to_decline() {
    let (mut cx, _) = waiting();
    cx.host()
        .stream::<HostRoute>()
        .send(format!("log-ask/{}/11", abi::hex(&SHED)));
    cx.run_until_parked();
    assert!(shows(
        &cx,
        "scout asks to read what Commands logged on shed"
    ));
    let lane = cx.host().stream::<FollowLane>();
    assert_eq!(lane.subscriptions(), 1);
    click(&mut cx, NO);
    assert_eq!(sent(&cx), [answer(None)]);
    assert_eq!(lane.subscriptions(), 0);
    assert!(shows(&cx, say!(log_declined)));
    assert!(cx.find(YES).is_none() && cx.find(NO).is_none());
}

#[test]
fn only_a_new_read_can_show_anything_after_a_broken_stream_or_an_empty_log() {
    let (mut cx, _) = waiting();
    click(&mut cx, REVIEW);
    let lane = cx.host().stream::<FollowLane>();
    lane.end_refused(refusal::LANE_BROKEN, "off");
    cx.run_until_parked();
    assert!(cx.find(YES).is_none() && cx.find(NO).is_some());
    assert!(shows(&cx, "try again when shed is available"));
    click(&mut cx, AGAIN);
    show(&mut cx, "");
    assert!(cx.has_text(say!(no_lines_here)));
    assert!(cx.find(YES).is_none());
    click(&mut cx, AGAIN);
    show(&mut cx, LOG);
    assert_eq!(cx.host().requests::<FollowLane>().len(), 3);
    assert!(cx.find(YES).is_some());
    click(&mut cx, "nodes-log-no-below");
    assert_eq!(sent(&cx), [answer(None)]);
}

#[test]
fn on_an_older_app_the_owner_can_decline_but_not_let_go_lines_they_cannot_see() {
    let (mut cx, _) = waiting();
    cx.host().handle::<HostMethods>(|()| {
        Ok(Hosted {
            level: view::wire::FOLLOW_LANE_LEVEL - 1,
            kinds: Vec::new(),
        })
    });
    click(&mut cx, REVIEW);
    assert!(cx.host().requests::<FollowLane>().is_empty());
    assert!(shows(&cx, say!(update_to_see_log)));
    assert!(cx.find(YES).is_none());
    click(&mut cx, NO);
    assert_eq!(sent(&cx), [answer(None)]);
}

#[test]
fn a_request_answered_elsewhere_loses_its_lines_and_controls() {
    let (mut cx, world) = waiting();
    click(&mut cx, REVIEW);
    show(&mut cx, LOG);
    world.borrow_mut().machines[0]
        .logs
        .as_mut()
        .unwrap()
        .asks
        .clear();
    cx.host().stand::<Halo>().moved();
    cx.run_until_parked();
    assert!(shows(&cx, say!(log_request_over)));
    assert!(!shows(&cx, "writing two files"));
    assert!(cx.find(YES).is_none() && cx.find(NO).is_none());
    assert!(sent(&cx).is_empty());
}

#[test]
fn a_press_in_flight_is_not_a_yes_and_takes_no_second_press() {
    let (mut cx, _) = waiting();
    click(&mut cx, REVIEW);
    show(&mut cx, LOG);
    cx.host().never::<Submit<Halo>>();
    click(&mut cx, YES);
    for button in [YES, NO, "nodes-log-no-below"] {
        assert!(is_disabled(&cx, button));
    }
    assert!(!shows(&cx, say!(log_allowed)));
    assert_eq!(sent(&cx).len(), 1);
}

#[test]
fn changing_accounts_takes_the_lines_off_the_page() {
    let (mut cx, _) = waiting();
    click(&mut cx, REVIEW);
    show(&mut cx, LOG);
    assert!(shows(&cx, "writing two files"));
    cx.host().stream::<HostSession>().send(Session {
        chain_id: "workshop#0a1b2c3d".into(),
        connected: true,
        ..Default::default()
    });
    cx.run_until_parked();
    assert!(!shows(&cx, "writing two files"));
    assert!(cx.find(YES).is_none());
    assert!(sent(&cx).is_empty());
}

#[test]
fn a_hundred_long_lines_wrap_and_scroll_with_no_at_the_top_and_yes_only_after_the_last_line() {
    let (mut cx, _) = waiting();
    cx.simulate_resize(1200., 844.);
    cx.run_until_parked();
    click(&mut cx, REVIEW);
    let mut text = String::new();
    let mut bodies = Vec::new();
    for n in 1..=100 {
        let body = format!("row {n}: {} {}", "요청 ".repeat(20), "x".repeat(300));
        text.push_str(&format!(
            "{n} 2026-12-31T09:00:00.001234Z 200 program {body}\n"
        ));
        bodies.push(body);
    }
    show(&mut cx, &text);
    assert!(cx.has_text("Allow these 100 lines"));
    for width in [1200., 360., 390., 430.] {
        cx.simulate_touch(width < 1200.);
        cx.simulate_resize(width, 844.);
        cx.run_until_parked();
        let pane = "nodes-log-request-11";
        assert_eq!(format!("{:?}", cx.style(pane).overflow.y), "Some(Scroll)");
        let page = laid_within(cx.root(), cx.styles(), (width, 844.));
        let scroll = page.place(pane).unwrap();
        let no = page.place(NO).unwrap();
        let yes = page.place(YES).unwrap();
        assert!(
            no.top >= scroll.top && no.bottom <= scroll.bottom && no.bottom <= 844.,
            "{no:?}, {scroll:?}"
        );
        let mut bottom = no.bottom;
        let rows = page.said();
        let lines: Vec<_> = rows
            .iter()
            .filter(|row| row.says.starts_with("row "))
            .collect();
        assert_eq!(lines.len(), 100);
        for (line, body) in lines.into_iter().zip(&bodies) {
            assert_eq!(&line.says, body);
            assert!(
                line.drawn.left >= scroll.left
                    && line.drawn.right <= scroll.right
                    && line.drawn.right <= width,
                "{line:?}"
            );
            assert!(line.drawn.top >= bottom && line.drawn.height() > view::testing::laid::LETTER);
            bottom = line.drawn.bottom;
        }
        assert!(yes.top > bottom && bottom > 844., "{yes:?} at {bottom}");
        assert!(yes.right <= width);
    }
    cx.simulate_back();
    cx.run_until_parked();
    assert!(cx.find(REVIEW).is_some());
    assert!(cx.find(YES).is_none());
    click(&mut cx, REVIEW);
    assert!(!shows(&cx, "row 1:"));
    assert_eq!(cx.host().requests::<FollowLane>().len(), 2);
    cx.simulate_back();
    cx.run_until_parked();
    assert_eq!(cx.host().stream::<FollowLane>().subscriptions(), 0);
    assert!(sent(&cx).is_empty());
}
