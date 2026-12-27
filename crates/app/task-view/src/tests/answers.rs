//! What a press on the tasks is answered with: a read that failed is tried again where it says so, a
//! change says it is on its way and is sent once, and the task's number is copied.
use std::cell::Cell;
use std::rc::Rc;

use view::methods::{ClipboardWrite, Submit};

use super::making::{opened_in, seated, takes_as};
use super::*;

type Sends = Submit<::task::Task>;

const AWAY: &str = "The node is away.";

/// A task program that refuses the queries `away` picks for as long as the cell says so.
fn refusing(cx: &TestAppContext, away: impl Fn(&Query) -> bool + 'static) -> Rc<Cell<bool>> {
    let is_away = Rc::new(Cell::new(true));
    let still = is_away.clone();
    cx.host()
        .handle::<Asked<::task::Task>>(move |query| match still.get() && away(&query) {
            true => Err(Error::new("unavailable", AWAY)),
            false => answer(query, false),
        });
    is_away
}

pub(super) fn takes_no_press(cx: &TestAppContext, id: &str) -> bool {
    cx.interactivity(id).on_click.is_none()
}

pub(super) fn is_busy(cx: &TestAppContext, id: &str) -> bool {
    takes_no_press(cx, id) && cx.interactivity(id).aria.busy
}

#[test]
fn each_part_of_the_list_that_failed_is_tried_again_where_it_says_so() {
    let mut cx = hosted(false);
    let away = refusing(&cx, |query| {
        matches!(
            query,
            Query::AwaitedBy { .. }
                | Query::FinishedBetween { .. }
                | Query::NewestInStatus {
                    status: Status::Active,
                    ..
                }
        )
    });
    cx.open::<Tasks>();
    in_session(&mut cx, false);
    seat_as(&mut cx, 15);
    let parts = ["asks", "tasks-active", "tasks-finished"];
    for part in parts {
        assert!(cx.find(&format!("{part}-refused")).is_some(), "{part}");
        press(&mut cx, &format!("{part}-retry"));
        assert!(
            cx.find(&format!("{part}-refused")).is_some(),
            "{part} is still refused"
        );
    }
    lacks(&cx, &["Op cards"]);
    away.set(false);
    for part in parts {
        press(&mut cx, &format!("{part}-retry"));
        assert!(cx.find(&format!("{part}-refused")).is_none(), "{part}");
    }
    has(&cx, &["Op cards", "Design boards"]);
}

#[test]
fn each_part_of_the_details_that_failed_is_tried_again_where_it_says_so() {
    let mut cx = seated(false);
    let away = refusing(&cx, |query| {
        matches!(
            query,
            Query::Participants { .. }
                | Query::Brief { .. }
                | Query::KindedLinks { .. }
                | Query::NewestSteps { .. }
        )
    });
    route(&mut cx, "1111");
    details(&mut cx);
    press(&mut cx, "task-record");
    let parts = [
        "task-people",
        "task-brief-said",
        "task-links",
        "task-record",
    ];
    for part in parts {
        press(&mut cx, &format!("{part}-retry"));
        assert!(cx.find(&format!("{part}-refused")).is_some(), "{part}");
    }
    assert!(
        cx.find("task-brief-open").is_none(),
        "whether there is a brief is not known"
    );
    away.set(false);
    for part in parts {
        press(&mut cx, &format!("{part}-retry"));
        assert!(cx.find(&format!("{part}-refused")).is_none(), "{part}");
    }
    assert!(cx.find("participants").is_some());
    let said = [
        "tech noted",
        "2 code changes, none merged yet",
        "Ops read as cards",
        "Change the brief",
    ];
    has(&cx, &said);
}

const OLDER: u32 = 3100;

/// A day in which so many were finished that the ones of its tenth hour are not read ahead.
fn a_busy_day(query: Query) -> Result<Reply, Error> {
    match query {
        Query::FinishedBetween { .. } => {
            let newest = (0..100).map(|n| (OLDER - 1 - n, Status::Done, NOW - u64::from(n)));
            let older =
                (0..3).map(|n| (OLDER + n, Status::Done, NOW - 13 * HOUR + u64::from(2 - n)));
            Ok(Reply::FinishedAt(page(newest.chain(older).collect())))
        }
        Query::Numbered { tasks, .. } => {
            let done = |id: u32| row(id, &format!("done {id}"), Status::Done, "", 60 * DAY);
            Ok(Reply::Tasks(page(tasks.into_iter().map(done).collect())))
        }
        other => answer(other, false),
    }
}

#[test]
fn an_hour_whose_tasks_do_not_come_says_that_it_reads_and_why_they_did_not() {
    let mut cx = hosted(false);
    cx.host().handle::<Asked<::task::Task>>(a_busy_day);
    cx.open::<Tasks>();
    in_session(&mut cx, false);
    has(&cx, &["done 3099"]);
    cx.host().never::<Asked<::task::Task>>();
    press(&mut cx, "finished-hour-10");
    assert!(is_busy(&cx, "more-finished"));
    let is_away = Rc::new(Cell::new(true));
    let still = is_away.clone();
    cx.host().handle::<Asked<::task::Task>>(move |query| {
        let asks_for_older =
            matches!(&query, Query::Numbered { tasks, .. } if tasks.contains(&OLDER));
        match still.get() && asks_for_older {
            true => Err(Error::new("unavailable", AWAY)),
            false => a_busy_day(query),
        }
    });
    cx.host().answer_held::<Asked<::task::Task>>();
    cx.run_until_parked();
    assert!(cx.find("more-finished-refused").is_some());
    press(&mut cx, "more-finished-retry");
    assert!(cx.find("more-finished-refused").is_some(), "still refused");
    is_away.set(false);
    press(&mut cx, "more-finished-retry");
    assert!(cx.find("more-finished-refused").is_none());
    has(&cx, &["done 3100", "done 3102"]);
}

#[test]
fn a_task_of_the_day_that_is_not_the_readers_to_read_is_not_waited_for() {
    let mut cx = hosted(false);
    cx.host()
        .handle::<Asked<::task::Task>>(|query| match &query {
            Query::Numbered { .. } => Ok(Reply::Tasks(page(Vec::new()))),
            _ => answer(query, false),
        });
    cx.open::<Tasks>();
    in_session(&mut cx, false);
    lacks(&cx, &["Design boards"]);
    assert!(cx.find("more-finished").is_none());
}

#[test]
fn a_page_of_the_record_that_does_not_come_says_why_and_the_pages_read_stay() {
    let mut cx = seated(false);
    let away = refusing(&cx, |query| match query {
        Query::NewestSteps { page, .. } => page.after.is_some(),
        _ => false,
    });
    route(&mut cx, "1111");
    details(&mut cx);
    press(&mut cx, "task-record");
    press(&mut cx, "more-record");
    assert!(cx.find("more-record-refused").is_some());
    has(&cx, &["tech noted"]);
    away.set(false);
    press(&mut cx, "more-record-retry");
    assert!(cx.find("more-record-refused").is_none());
    has(&cx, &["tech noted", "chief opened the task"]);
}

#[test]
fn a_change_says_it_is_on_its_way_and_the_others_wait_for_it() {
    let mut cx = opened_in(Status::Todo);
    cx.host().never::<Sends>();
    press(&mut cx, "task-done");
    assert!(is_busy(&cx, "task-done"));
    for id in ["task-start", "task-cancel", "task-give"] {
        assert!(takes_no_press(&cx, id) && !is_busy(&cx, id), "{id}");
    }
    assert!(!takes_no_press(&cx, "task-rename-open"));
    takes_as(&cx, 0);
    cx.host().answer_held::<Sends>();
    cx.run_until_parked();
    for id in ["task-start", "task-done", "task-cancel", "task-give"] {
        assert!(!takes_no_press(&cx, id), "{id}");
    }
    assert_eq!(cx.host().requests::<Sends>().len(), 1);
}

#[test]
fn a_task_opened_again_says_so_under_its_title_until_it_is() {
    let mut cx = opened_in(Status::Done);
    cx.host().never::<Sends>();
    press(&mut cx, "task-open-again");
    assert!(is_busy(&cx, "task-open-again"));
    assert!(is_busy(&cx, "task-reopen"), "the same act in the details");
}

#[test]
fn the_number_is_copied_by_a_press_on_it() {
    let mut cx = opened_in(Status::Active);
    cx.host().handle::<ClipboardWrite>(|_| Ok(()));
    press(&mut cx, "task-number");
    assert_eq!(cx.host().requests::<ClipboardWrite>(), ["1111"]);
}
