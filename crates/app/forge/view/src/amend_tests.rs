//! One change edited by two at once, in the form a person edits it in: each sends what they changed
//! of the change they opened, and what both wrote stands.
use super::{answer, opened_as};
use crate::api::{Ask, SubmitForge};
use crate::state::Said;
use forge::{Op, Principal, Reply};
use std::cell::RefCell;
use std::rc::Rc;
use view::testing::TestAppContext;

const BEGAN: &str = "Goat milk\nEggs\nBread";

type Stands = Rc<RefCell<Said>>;

/// The form of change 1 open on one device, over a forge that keeps the change as it is edited.
fn opened() -> (TestAppContext, Stands) {
    let (mut cx, _) = opened_as("default", 1);
    let stands = Stands::default();
    *stands.borrow_mut() = Said {
        title: "Shopping".into(),
        body: BEGAN.into(),
        reviewers: vec![Principal::Account(1)],
    };
    let read = stands.clone();
    cx.host().handle::<Ask>(move |query| {
        let mut reply = answer(&query, "default");
        if let Reply::Change { change, .. } = &mut reply {
            let stands = read.borrow().clone();
            (change.title, change.body) = (stands.title, stands.body);
            change.reviewers = stands.reviewers;
        }
        Ok(reply)
    });
    let written = stands.clone();
    cx.host().handle::<SubmitForge>(move |op| {
        let Op::ChangeAmend {
            title,
            body,
            add,
            remove,
            ..
        } = op
        else {
            panic!("not an edit: {op:?}")
        };
        let mut stands = written.borrow_mut();
        if let Some(body) = body {
            stands.body = both_edits::both(&body.over, &stands.body, &body.text);
        }
        stands.title = title.unwrap_or_else(|| stands.title.clone());
        stands.reviewers.retain(|who| !remove.contains(who));
        stands.reviewers.extend(add);
        Ok(view::testing::applied(Vec::new()))
    });
    for id in ["forge-tab-changes", "forge-change-1", "forge-edit-change"] {
        press(&mut cx, id);
    }
    assert_eq!(cx.field_text("forge-change-body").as_deref(), Some(BEGAN));
    (cx, stands)
}

fn press(cx: &mut TestAppContext, id: &str) {
    cx.simulate_click(id);
    cx.run_until_parked();
}

#[test]
fn what_each_of_them_changed_stands_after_both_saved() {
    let (mut cx, stands) = opened();
    cx.simulate_input("forge-change-body", "Goat milk\nEggs\nRye bread");
    {
        let mut theirs = stands.borrow_mut();
        theirs.title = "Saturday".into();
        theirs.body = "Oat milk\nEggs\nBread\nSalt".into();
        theirs.reviewers.push(Principal::Account(7));
    }
    press(&mut cx, "forge-change-submit");
    let stands = stands.borrow().clone();
    assert_eq!(stands.body, "Oat milk\nEggs\nRye bread\nSalt");
    assert_eq!(
        stands.title, "Saturday",
        "a title left as it was is not sent"
    );
    assert_eq!(stands.reviewers, [1, 7].map(Principal::Account));
    assert!(cx.find("forge-change-form").is_none(), "it closed");
}

#[test]
fn a_save_over_the_same_words_goes_at_once_and_asks_the_person_nothing() {
    let (mut cx, stands) = opened();
    cx.simulate_input("forge-change-body", "Goat milk\nTwelve eggs\nBread");
    stands.borrow_mut().body = "Goat milk\nSix eggs\nBread\nSalt".into();
    press(&mut cx, "forge-change-submit");
    let both = "Goat milk\nSix eggs\nTwelve eggs\nBread\nSalt";
    assert_eq!(stands.borrow().body, both);
    assert!(cx.find("forge-change-form").is_none(), "it closed");
    assert_eq!(cx.host().requests::<SubmitForge>().len(), 1, "it went once");
}

#[test]
fn a_save_of_a_form_left_as_it_was_sends_nothing() {
    let (mut cx, stands) = opened();
    stands.borrow_mut().body = "Oat milk".into();
    press(&mut cx, "forge-change-submit");
    assert_eq!(cx.host().requests::<SubmitForge>(), []);
    assert_eq!(stands.borrow().body, "Oat milk");
    assert!(cx.find("forge-change-form").is_none(), "it closed");
}
