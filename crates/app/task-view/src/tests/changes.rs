//! What a person changes of the opened task among its details, from the press to the screen that says so:
//! what was sent is on its way until the task was read again with it, and a form is met whole. Where the
//! host stands no question the view reads after each block, so a read may be out as a change lands.
use std::cell::Cell;

use view::design::rem;
use view::methods::Submit;

use super::answers::{is_busy, takes_no_press};
use super::making::{opened_in, seated, takes_as};
use super::parts::a_block_moved_it;
use super::*;

type Sends = Submit<::task::Task>;

const TYPED: &str = "Cards for every op";

fn stands_as(title: &str, status: Status) -> Result<Reply, Error> {
    Ok(Reply::Task(Some(row(1111, title, status, "", 90 * DAY))))
}

fn opened_where_no_question_stands() -> TestAppContext {
    let mut cx = seated(false);
    cx.host().stands_none();
    is_read_as(&mut cx, "Op cards", Status::Active);
    route(&mut cx, "1111");
    details(&mut cx);
    cx
}

fn holds_its_reads(cx: &TestAppContext) {
    cx.host()
        .handle_or_hold::<Asked<::task::Task>>(|query| match query {
            Query::Task { .. } | Query::Brief { .. } => None,
            query => Some(answer(query, false)),
        });
}

fn is_read_as(cx: &mut TestAppContext, title: &'static str, status: Status) {
    cx.host()
        .handle::<Asked<::task::Task>>(move |query| match query {
            Query::Task { task: 1111 } => stands_as(title, status),
            query => answer(query, false),
        });
    cx.host().answer_held::<Asked<::task::Task>>();
    cx.run_until_parked();
}

fn the_reads_out_say_what_stood_before(cx: &mut TestAppContext) {
    let (head, brief) = (Cell::new(true), Cell::new(true));
    cx.host()
        .handle_or_hold::<Asked<::task::Task>>(move |query| match query {
            Query::Task { task: 1111 } => {
                head.take().then(|| stands_as("Op cards", Status::Active))
            }
            Query::Brief { .. } => brief.take().then(|| answer(query, false)),
            query => Some(answer(query, false)),
        });
    cx.host().answer_held::<Asked<::task::Task>>();
    cx.run_until_parked();
}

fn lands(cx: &mut TestAppContext) {
    takes_as(cx, 1111);
    cx.host().answer_held::<Sends>();
    cx.run_until_parked();
}

#[test]
fn a_change_is_on_its_way_until_the_task_was_read_with_it() {
    let mut cx = opened_where_no_question_stands();
    cx.host().never::<Sends>();
    press(&mut cx, "task-done");
    holds_its_reads(&cx);
    a_block_moved_it(&mut cx);
    lands(&mut cx);
    assert!(is_busy(&cx, "task-done"), "nothing was read of it yet");
    the_reads_out_say_what_stood_before(&mut cx);
    assert!(is_busy(&cx, "task-done"), "that read says nothing of it");
    is_read_as(&mut cx, "Op cards", Status::Done);
    assert!(cx.find("task-done").is_none());
    assert!(!takes_no_press(&cx, "task-reopen"));
}

#[test]
fn a_change_that_lands_while_another_task_is_open_is_over_as_its_own_is_opened_again() {
    let mut cx = opened_in(Status::Active);
    cx.host().never::<Sends>();
    press(&mut cx, "task-done");
    route(&mut cx, "1188");
    lands(&mut cx);
    assert!(!takes_no_press(&cx, "task-done"), "this one is not it");
    is_read_as(&mut cx, "Op cards", Status::Done);
    route(&mut cx, "1111");
    assert!(!takes_no_press(&cx, "task-reopen"));
}

#[test]
fn what_was_typed_stays_in_its_field_until_the_task_was_read_with_it() {
    for field in ["task-rename", "task-brief"] {
        let mut cx = opened_where_no_question_stands();
        let save = format!("{field}-save");
        cx.host().never::<Sends>();
        press(&mut cx, &format!("{field}-open"));
        cx.simulate_input(field, TYPED);
        press(&mut cx, &save);
        holds_its_reads(&cx);
        a_block_moved_it(&mut cx);
        lands(&mut cx);
        the_reads_out_say_what_stood_before(&mut cx);
        assert_eq!(cx.field_text(field).as_deref(), Some(TYPED));
        assert!(is_busy(&cx, &save), "{field}");
        is_read_as(&mut cx, TYPED, Status::Active);
        assert!(cx.find(field).is_none(), "{field}");
    }
}

#[test]
fn a_field_that_says_nothing_has_nothing_to_send() {
    let mut cx = seated(false);
    takes_as(&cx, 1188);
    route(&mut cx, "1188");
    details(&mut cx);
    for field in ["task-rename", "task-brief", "task-link"] {
        press(&mut cx, &format!("{field}-open"));
        cx.simulate_input(field, "  ");
        cx.run_until_parked();
        assert!(takes_no_press(&cx, &format!("{field}-save")), "{field}");
    }
    for field in ["task-rename", "task-link"] {
        cx.simulate_submit(field);
        cx.run_until_parked();
        assert!(cx.find(field).is_some(), "{field} stays to be written in");
    }
    assert!(cx.host().requests::<Sends>().is_empty());
    cx.simulate_input("task-link", PAGE_LINK);
    cx.run_until_parked();
    assert!(!takes_no_press(&cx, "task-link-save"));
}

#[test]
fn a_form_comes_once_its_place_is_open_and_the_brief_fills_its_own() {
    let mut cx = opened_in(Status::Active);
    for field in ["task-rename", "task-brief", "task-link"] {
        press(&mut cx, &format!("{field}-open"));
        let form = cx.interactivity(&format!("{field}-form"));
        let motion = form.motion.as_ref().expect("it moves");
        let comes = motion.enter.as_ref().expect("it comes in");
        assert!(comes.joining && comes.timing.delay_ms > 0, "{field}");
    }
    assert_eq!(cx.style("task-brief").size.height, Some(rem(160.).into()));
}
