//! The lists of a reader with hundreds of requests: what is asked of approvals for them, how many
//! rows are drawn, and where a list stands as a request leaves it and as the reader comes back to it.
use approvals::{Query, Request as Approval, Response as Answered};
use view::methods::{ChainFacts, Changes};
use view::prelude::Query as Asks;
use view::testing::TestAppContext;
use view::wire::Node;

use super::many::wide;
use super::{Book, ORTHORY, asked, hosting, one, press, rename, shows, sign_in};
use crate::Requests;

const LINES: &str = "approval-waiting-lines";
const HISTORY: &str = "approval-history-lines";

fn unlike_any_other(n: u64) -> Approval {
    let op = rename(&format!("room{n}"), &format!("name{n}"));
    asked(n, "Rename a room", one(op))
}

fn of(many: u64) -> Book {
    Book::of((1..=many).map(unlike_any_other).collect())
}

fn questions(cx: &TestAppContext, is: fn(&Query) -> bool) -> usize {
    let asked = cx.host().requests::<Asks<approvals::Approvals>>();
    asked.iter().filter(|asked| is(asked)).count()
}

fn of_many(asked: &Query) -> bool {
    matches!(asked, Query::Numbered { .. })
}

fn of_one(asked: &Query) -> bool {
    matches!(asked, Query::Request { .. } | Query::LinkOrigins(_))
}

fn drawn(cx: &TestAppContext, many: u64) -> usize {
    let rows = (1..=many).filter(|n| shows(cx, &format!("approval-waiting-{n}")));
    rows.count()
}

#[test]
fn many_waiting_requests_are_read_together_and_drawn_as_they_show() {
    let rows = [100, 800].map(|many| {
        let cx = wide(&of(many));
        let lists = questions(&cx, |asked| matches!(asked, Query::WaitingFor { .. }));
        assert_eq!(lists, 1, "the list is one question, however long");
        assert_eq!(questions(&cx, of_many) as u64, many / store::LISTED);
        assert_eq!(questions(&cx, of_one), 0);
        assert!(cx.host().requests::<ChainFacts>().is_empty());
        drawn(&cx, many)
    });
    assert_eq!(rows[0], rows[1], "as many as show, however many wait");
}

#[test]
fn what_each_request_asks_is_asked_for_all_of_them_at_once() {
    let book = of(100);
    let mut cx = hosting(&book);
    cx.host()
        .handle_or_hold::<Asks<approvals::Approvals>>(move |query| match of_many(&query) {
            true => None,
            false => Some(book.answer(query)),
        });
    cx.open::<Requests>();
    sign_in(&cx, ORTHORY);
    cx.run_until_parked();
    assert_eq!(questions(&cx, of_many), 5, "none waits for another");
}

#[test]
fn a_request_that_leaves_moves_no_row_that_stays_and_asks_nothing_of_them_again() {
    let book = of(100);
    let mut cx = wide(&book);
    cx.simulate_range(LINES, 40..60);
    let asked = questions(&cx, of_many);
    book.close(45, Answered::Ran);
    let changes = cx.host().stream::<Changes<approvals::Approvals>>();
    changes.send(None);
    cx.run_until_parked();
    let shown = [1, 44, 45, 50].map(|n| shows(&cx, &format!("approval-waiting-{n}")));
    assert_eq!(shown, [false, true, false, true]);
    assert_eq!(questions(&cx, of_many), asked + 1);
    let last = cx
        .host()
        .requests::<Asks<approvals::Approvals>>()
        .into_iter();
    let last = last.rev().find_map(|asked| match asked {
        Query::Numbered { requests, .. } => Some(requests),
        _ => None,
    });
    assert_eq!(last, Some(vec![45]), "what its signer read it as");
}

#[test]
fn a_request_pressed_with_the_key_held_is_the_hosts_to_open_and_the_list_stays() {
    let mut cx = wide(&of(3));
    cx.simulate_resize(480., 700.);
    cx.run_until_parked();
    cx.simulate_click_with("approval-waiting-2", view::Modifiers::control());
    cx.run_until_parked();
    let request = ducklink::mint("example-0a1b2c3d", approvals::PROGRAM, &["2"]);
    assert_eq!(cx.opened_by_the_host(), Vec::from_iter(request));
    assert!(shows(&cx, LINES), "{:?}", cx.texts());
}

#[test]
fn back_from_a_request_returns_to_where_the_list_was_left() {
    let mut cx = wide(&of(100));
    cx.simulate_resize(480., 700.);
    cx.run_until_parked();
    cx.simulate_range(LINES, 40..60);
    press(&mut cx, "approval-waiting-50");
    assert!(!shows(&cx, LINES), "{:?}", cx.texts());
    press(&mut cx, "approval-page-back");
    assert!(shows(&cx, "approval-waiting-50"), "{:?}", cx.texts());
    assert!(!shows(&cx, "approval-waiting-1"));
    let Node::List { scroll_handler, .. } = cx.node(LINES) else {
        panic!("the list of what waits");
    };
    assert!(scroll_handler.is_some(), "the host tells where it stands");
}

#[test]
fn the_keys_bring_a_row_that_does_not_show_to_the_reader() {
    let mut cx = wide(&of(100));
    assert!(!shows(&cx, "approval-waiting-100"));
    cx.simulate_focus("approval-waiting");
    cx.simulate_key_down("approval-waiting", "ctrl-end");
    cx.run_until_parked();
    let last = cx.interactivity("approval-waiting-100");
    assert!(last.aria.active_descendant);
}

#[test]
fn a_page_of_answers_is_read_in_two_questions() {
    let book = of(100);
    (1..=100).for_each(|n| book.close(n, Answered::Ran));
    let mut cx = wide(&book);
    press(&mut cx, "approval-tab-history");
    let pages = questions(&cx, |asked| matches!(asked, Query::Answers { .. }));
    assert!(pages > 0);
    assert_eq!(questions(&cx, of_many), pages);
    assert_eq!(questions(&cx, of_one), 0);
    assert!(cx.host().requests::<ChainFacts>().is_empty());
}

fn answers_drawn(cx: &TestAppContext) -> Vec<String> {
    let lines = cx.node(HISTORY).children().iter().filter_map(Node::key);
    let answers = lines.filter(|line| line.starts_with("approval-answered"));
    answers.map(str::to_owned).collect()
}

#[test]
fn an_answer_that_lands_moves_no_row_of_who_reads_on_in_history() {
    let book = of(101);
    (1..=100).for_each(|n| book.close(n, Answered::Ran));
    let mut cx = wide(&book);
    press(&mut cx, "approval-tab-history");
    for read in 1..5 {
        let more = 1 + read * store::LISTED as usize;
        cx.simulate_range(HISTORY, more - 10..more + 1);
        cx.run_until_parked();
    }
    cx.simulate_range(HISTORY, 40..60);
    let before = answers_drawn(&cx);
    let reads = |n: u64| before.iter().any(|row| row.contains(&format!("-{n}-at-")));
    assert_eq!([100, 50].map(reads), [false, true], "{before:?}");
    book.close(101, Answered::Ran);
    let changes = cx.host().stream::<Changes<approvals::Approvals>>();
    changes.send(None);
    cx.run_until_parked();
    assert_eq!(answers_drawn(&cx), before);
}

#[test]
fn a_row_of_either_list_is_as_wide_as_the_list() {
    let book = of(4);
    book.close(4, Answered::Ran);
    let mut cx = wide(&book);
    let whole = Some(view::relative(1.).into());
    let fills = |cx: &TestAppContext, row: String| cx.style(&row).size.width == whole;
    for width in [390., 1_440.] {
        cx.simulate_resize(width, 700.);
        cx.run_until_parked();
        press(&mut cx, "approval-tab-waiting");
        assert!((1..4).all(|n| fills(&cx, format!("approval-row-{n}"))));
        press(&mut cx, "approval-tab-history");
        let answered = cx.node(HISTORY).children();
        let answered = answered.iter().filter_map(Node::key);
        let answered: Vec<_> = answered
            .filter(|key| key.starts_with("approval-answered"))
            .collect();
        assert!(!answered.is_empty());
        assert!(answered.into_iter().all(|key| fills(&cx, key.to_string())));
    }
}
