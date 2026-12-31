//! The rows a person comes to a conversation by, on a phone and beside the list: each says what the
//! work is, how it stands and the last thing said of it, in the words its page then stands under.
use super::conversation::{
    INVOICES, ITS_ROW, answered_once, asked_a_person, clock, failed, is_done, listed, tells,
    tells_none, told, under_way,
};
use super::*;

fn opened_by_run(net: Net, phone: bool) -> (TestAppContext, Shared) {
    let (mut cx, net) = seated_wearing(net, EDDY, work::by_asks);
    if phone {
        cx.simulate_touch(true);
        cx.simulate_resize(390., 844.);
        cx.run_until_parked();
    }
    presses(&mut cx, &["agent-12"]);
    (cx, net)
}

fn by_run(net: Net, phone: bool) -> TestAppContext {
    opened_by_run(net, phone).0
}

fn all_of(net: Net, phone: bool) -> TestAppContext {
    let (mut cx, _) = seated(net, EDDY);
    if phone {
        cx.simulate_touch(true);
        cx.simulate_resize(390., 844.);
        cx.run_until_parked();
    }
    presses(&mut cx, &["agent-12", "agent-tab-conversations"]);
    cx
}

fn asked_of_the_reader() -> Net {
    asked_a_person(|program, _| (program == task::PROGRAM).then_some(EDDY))
}

fn done() -> Net {
    Net {
        stages: is_done,
        ..told(answered_once())
    }
}

#[test]
fn the_press_that_leads_to_every_conversation_comes_with_the_rows_above_it() {
    for phone in [true, false] {
        let held = Net {
            holds: Some(|query| matches!(query, harness::Query::StandingOf { .. })),
            ..under_way()
        };
        let (mut cx, net) = opened_by_run(held, phone);
        let stand = |cx: &TestAppContext| {
            ["agent-ways", "agent-conversations"].map(|key| cx.find(key).is_some())
        };
        assert_eq!(stand(&cx), [false, false], "{:?}", cx.texts());
        net.borrow_mut().holds = None;
        answer_held(&cx.host());
        cx.run_until_parked();
        assert_eq!(stand(&cx), [true, true], "{:?}", cx.texts());
    }
}

const REFUSED: &str = "invalid_request_error: prompt is too long\nrequest req_41";
const LINE: &str = "The dates come from the ledger.\nThe runner is written.";
const ANSWER: &str = "Invoices go out on the first, see cron.rs.";

#[test]
fn a_row_says_what_the_work_is_how_it_stands_and_the_last_of_it() {
    let at_work = Net {
        line: LINE,
        ..under_way()
    };
    for phone in [true, false] {
        let nets = [
            (
                under_way(),
                vec!["Working now", "reading a file"],
                vec!["ledger", "Waits"],
            ),
            (
                asked_of_the_reader(),
                vec!["Waits for your answer", "ago"],
                vec!["Working"],
            ),
            (
                failed(REFUSED),
                vec!["Stopped on an error", "ago", "prompt is too long"],
                vec!["req_41", "Working"],
            ),
            (done(), vec!["Done", "ago", ANSWER], vec!["**", "`"]),
        ];
        for (net, says, not) in nets {
            let (cx, _) = listed(net, phone);
            tells(&cx, ITS_ROW, &["Send invoices"]);
            tells(&cx, ITS_ROW, &says);
            tells_none(&cx, ITS_ROW, &not);
        }
    }
    let (cx, _) = listed(at_work, true);
    tells(&cx, ITS_ROW, &["Working now", "The dates come from"]);
    tells_none(&cx, ITS_ROW, &["The runner is written"]);
}

#[test]
fn a_row_says_the_same_where_no_shelf_stands() {
    let row = "thread-42";
    for phone in [true, false] {
        let answered = format!("{}, after 42 min", clock(8, 54));
        let nets = [
            (under_way(), vec!["Working now", "reading a file"]),
            (
                asked_of_the_reader(),
                vec!["Waits for your answer", "since"],
            ),
            (
                failed(REFUSED),
                vec!["Stopped on an error", "at", "prompt is too long"],
            ),
            (told(answered_once()), vec!["Answered", &answered, ANSWER]),
        ];
        for (net, says) in nets {
            let mut cx = by_run(net, phone);
            tells(&cx, row, &["Send invoices"]);
            tells(&cx, row, &says);
            tells_none(&cx, row, &["req_41"]);
            presses(&mut cx, &[row]);
            let page = "conversation-progress";
            assert!(cx.find(page).is_some(), "{:?}", cx.texts());
        }
    }
}

#[test]
fn every_conversation_an_agent_holds_says_how_it_stands() {
    let row = |net: &mut Net, change: fn(&mut ThreadRow)| {
        let row = net.threads.iter_mut().find(|row| row.id == INVOICES);
        change(row.expect("the invoices' conversation"));
    };
    let mut closed = done();
    row(&mut closed, |row| row.closed = true);
    let mut noted = Net::default();
    noted.threads[0].asking = Asking::Idle;
    noted.topics = vec![(7, "Finding why payments is slow".into())];
    let failed_last = format!("last at {}", clock(8, 41));
    for phone in [true, false] {
        let nets = [
            (
                under_way(),
                "thread-42",
                vec!["Send invoices", "Working now", "reading a file"],
            ),
            (
                asked_of_the_reader(),
                "thread-42",
                vec!["Send invoices", "Waits for your answer"],
            ),
            (
                failed(REFUSED),
                "thread-42",
                vec![
                    "Send invoices",
                    "Failing",
                    &failed_last,
                    "prompt is too long",
                ],
            ),
            (done(), "thread-42", vec!["Send invoices", "Done"]),
        ];
        for (net, row, says) in nets {
            let cx = all_of(net, phone);
            tells(&cx, row, &says);
            tells_none(&cx, row, &["req_41"]);
        }
    }
    let cx = all_of(noted, true);
    tells(
        &cx,
        "thread-7",
        &["#general · 7", "At rest", "Finding why payments is slow"],
    );
    let mut cx = all_of(closed, true);
    presses(&mut cx, &["agent-sessions-closed"]);
    tells(&cx, "thread-42", &["Send invoices", "Closed"]);
    tells_none(&cx, "thread-42", &["Done"]);
}

#[test]
fn a_conversation_nothing_was_said_in_tells_no_time_of_it() {
    let row = "thread-42";
    for phone in [true, false] {
        let mut unsaid = told(Vec::new());
        let invoices = unsaid.threads.iter_mut().find(|row| row.id == INVOICES);
        invoices.expect("the invoices' conversation").last_time = 0;
        let mut cx = all_of(unsaid, phone);
        tells(&cx, row, &["Send invoices", "At rest"]);
        tells_none(&cx, row, &["ago"]);
        presses(&mut cx, &[row, "conversation-tab-progress"]);
        assert_eq!(written(&cx, "conversation-state"), ["At rest"]);
        let aside = cx.find("conversation-aside");
        assert!(aside.is_none(), "{:?}", cx.texts());
    }
}

#[test]
fn a_closed_conversation_says_when_it_last_moved_and_never_that_it_closed_then() {
    for phone in [true, false] {
        let mut closed = told(Vec::new());
        let invoices = closed.threads.iter_mut().find(|row| row.id == INVOICES);
        invoices.expect("the invoices' conversation").closed = true;
        let mut cx = all_of(closed, phone);
        presses(&mut cx, &["agent-sessions-closed"]);
        tells(&cx, "thread-42", &["Closed", "last active 5m ago"]);
        presses(&mut cx, &["thread-42", "conversation-tab-progress"]);
        assert_eq!(written(&cx, "conversation-state"), ["Closed"]);
        let last = format!("last active {}", view::design::clock(LAST_TIME));
        assert_eq!(written(&cx, "conversation-aside"), [last]);
    }
}

#[test]
fn a_row_is_heard_with_its_age_in_words() {
    let heard = |cx: &TestAppContext, row: &str| {
        let label = cx.interactivity(row).aria.label.as_deref();
        label.unwrap_or_default().to_owned()
    };
    for phone in [true, false] {
        let (cx, _) = listed(done(), phone);
        let of_the_day = heard(&cx, ITS_ROW);
        assert!(is_aged_in_words(&of_the_day), "{of_the_day}");
        let mut cx = all_of(Net::default(), phone);
        presses(&mut cx, &["agent-sessions-closed"]);
        let closed = heard(&cx, "thread-3");
        assert!(
            closed.contains("Closed, last active 5 minutes ago"),
            "{closed}"
        );
    }
}

#[test]
fn a_conversation_that_opens_alone_is_asked_what_it_is_about() {
    let (mut cx, shared) = seated(done(), EDDY);
    presses(&mut cx, &["agent-12", "agent-tab-conversations"]);
    let of_places = |cx: &TestAppContext| -> Vec<Vec<u64>> {
        let asked = cx.host().requests::<Query<harness::Harness>>();
        let each = asked.into_iter().filter_map(|query| match query {
            harness::Query::LinksOf { conversations, .. } => Some(conversations),
            _ => None,
        });
        each.collect()
    };
    let before = of_places(&cx).len();
    let opened = work::at_a_task(work::RECEIPTS, SCOUT);
    shared.borrow_mut().threads.push(opened);
    cx.host().stand::<harness::Harness>().moved();
    cx.run_until_parked();
    assert_eq!(of_places(&cx)[before..], [vec![work::RECEIPTS]]);
    tells(&cx, "thread-43", &["Send invoices", "Done"]);
}

#[test]
fn a_task_with_no_answer_due_and_no_more_work_says_stopped_not_an_error() {
    let idle = || Net {
        stages: |program, _| {
            (program == task::PROGRAM).then_some(::store::standings::Stage::UnderWay)
        },
        ..told(answered_once())
    };
    for phone in [true, false] {
        let mut cx = all_of(idle(), phone);
        tells(&cx, "thread-42", &["Send invoices", "Stopped"]);
        presses(&mut cx, &["thread-42", "conversation-tab-progress"]);
        assert_eq!(written(&cx, "conversation-state"), ["Stopped"]);
        let cx = by_run(idle(), phone);
        tells(&cx, "thread-42", &["Send invoices", "Stopped"]);
        tells_none(&cx, "thread-42", &["on an error"]);
    }
}
