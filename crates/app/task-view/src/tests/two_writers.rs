//! A task two people have open: what someone else changes never takes a title being typed nor moves
//! the people being picked from, and what was left as it opened puts nothing back over it.
use std::cell::RefCell;
use std::rc::Rc;

use ::task::Op;
use view::methods::{Submit, Submitted};

use super::making::{open_the_people, seated, takes_as};
use super::parts::a_block_moved_it;
use super::*;

const THEIRS: &str = "Op cards, on every screen";

fn opened() -> (TestAppContext, Rc<RefCell<TaskRow>>) {
    let mut cx = seated(false);
    let task = Rc::new(RefCell::new(row(
        1111,
        "Op cards",
        Status::Active,
        "",
        90 * DAY,
    )));
    let stands = task.clone();
    cx.host().handle::<Asked<::task::Task>>(move |query| {
        let row = stands.borrow().clone();
        match query {
            Query::Task { task: 1111 } => Ok(Reply::Task(Some(row))),
            Query::NewestInStatus { status, .. } => Ok(in_status(vec![row], status)),
            query => answer(query, false),
        }
    });
    takes_as(&cx, 1111);
    route(&mut cx, "1111");
    details(&mut cx);
    (cx, task)
}

fn someone_renames_it(cx: &mut TestAppContext, task: &RefCell<TaskRow>) {
    task.borrow_mut().title = THEIRS.into();
    a_block_moved_it(cx);
}

fn someone_takes_it(cx: &mut TestAppContext, task: &RefCell<TaskRow>) {
    task.borrow_mut().owner = Some(15);
    a_block_moved_it(cx);
}

fn renames_sent(cx: &TestAppContext) -> Vec<String> {
    let sent = cx.host().requests::<Submit<::task::Task>>().into_iter();
    sent.map(|op| match op {
        Op::Retitle { task: 1111, title } => title,
        other => panic!("{other:?}"),
    })
    .collect()
}

#[test]
fn a_title_that_changes_while_a_rename_is_typed_leaves_the_field_alone() {
    let (mut cx, task) = opened();
    press(&mut cx, "task-rename-open");
    cx.simulate_input("task-rename", "Cards for every op");
    someone_renames_it(&mut cx, &task);
    let typed = cx.field_text("task-rename");
    assert_eq!(typed.as_deref(), Some("Cards for every op"));
    press(&mut cx, "task-rename-save");
    assert_eq!(renames_sent(&cx), ["Cards for every op"]);
}

#[test]
fn a_rename_with_nothing_typed_sends_nothing_and_the_others_title_stands() {
    let (mut cx, task) = opened();
    press(&mut cx, "task-rename-open");
    someone_renames_it(&mut cx, &task);
    press(&mut cx, "task-rename-save");
    assert!(
        renames_sent(&cx).is_empty(),
        "it would put the old one back"
    );
    assert!(cx.find("task-rename").is_none(), "the field closes");
    has(&cx, &[THEIRS]);
}

#[test]
fn while_a_rename_is_out_the_title_shown_is_the_one_that_stands_and_refused_it_goes_again() {
    let (mut cx, task) = opened();
    cx.host().never::<Submit<::task::Task>>();
    press(&mut cx, "task-rename-open");
    cx.simulate_input("task-rename", "Cards for every op");
    press(&mut cx, "task-rename-save");
    let sent = cx.field_text("task-rename");
    assert_eq!(sent.as_deref(), Some("Cards for every op"));
    let save = cx.interactivity("task-rename-save");
    assert!(
        save.on_click.is_none() && save.aria.busy,
        "it is on its way"
    );
    someone_renames_it(&mut cx, &task);
    has(&cx, &[THEIRS]);
    cx.host().handle::<Submit<::task::Task>>(|_| {
        Ok(Submitted::Refused {
            frame: [0; 32],
            until: 9,
            refusal: Error::new("capacity", "this block is full"),
        })
    });
    cx.host().answer_held::<Submit<::task::Task>>();
    cx.run_until_parked();
    let typed = cx.field_text("task-rename");
    assert_eq!(typed.as_deref(), Some("Cards for every op"));
    takes_as(&cx, 1111);
    press(&mut cx, "task-rename-save");
    assert_eq!(renames_sent(&cx), ["Cards for every op"; 2]);
    assert!(cx.find("task-rename").is_none());
}

fn given_to_the_third(meanwhile: fn(&mut TestAppContext, &RefCell<TaskRow>)) -> Vec<Op> {
    let (mut cx, task) = opened();
    open_the_people(&mut cx, "task-give");
    for _ in 0..2 {
        cx.simulate_field_key("task-give-search", "down");
        cx.run_until_parked();
    }
    meanwhile(&mut cx, &task);
    cx.simulate_submit("task-give-search");
    cx.run_until_parked();
    cx.host().requests::<Submit<::task::Task>>()
}

#[test]
fn whom_a_reader_stands_on_stays_theirs_as_the_task_changes_hands() {
    let alone = given_to_the_third(|_, _| {});
    assert!(
        matches!(alone[..], [Op::Assign { owner: Some(_), .. }]),
        "{alone:?}"
    );
    assert_eq!(given_to_the_third(someone_takes_it), alone);
}

#[test]
fn whom_the_people_opened_on_picked_again_takes_the_task_back_from_no_one() {
    let (mut cx, task) = opened();
    open_the_people(&mut cx, "task-give");
    someone_takes_it(&mut cx, &task);
    cx.simulate_submit("task-give-search");
    cx.run_until_parked();
    assert!(cx.find("task-give-search").is_none());
    let sent = cx.host().requests::<Submit<::task::Task>>();
    assert!(sent.is_empty(), "{sent:?}");
}
