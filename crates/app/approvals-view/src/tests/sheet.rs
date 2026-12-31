//! An op that has sent a text: the letter as whoever gets it will see it, what changed in it, and the words of
//! the program that sends it, in place of the op's fields.
use confirming_trait::{
    Asked as Confirming, Head, Paper, Query as Confirms, Reply as Confirmed, Run, Said, Sheet,
    Shown, Words,
};
use view::methods::{HostRoute, LinkVisit, OpBulk};
use view::prelude::Query as Asks;
use view::testing::TestAppContext;

use super::titled::is_told_of_the_card;
use super::{Book, ORTHORY, asked, hosting, one, opening, press, rename, shows, sign_in};
use crate::Requests;

const TITLE: &str = "Let Bookings send this email instead";

fn paper(minutes: &str) -> Paper {
    let subject = vec![Run::said("Your table on "), Run::example("9 January")];
    Paper {
        heads: vec![
            Head::new("To", vec![Run::said("the guest who booked")]),
            Head::new("Subject", subject),
        ],
        text: vec![Run::said(format!("We keep it for {minutes} minutes."))],
    }
}

fn worded(instead_of: Option<Paper>, asks: Confirms) -> Confirmed {
    let language = || "en".to_owned();
    match asks {
        Confirms::Words(_) => Confirmed::Words(vec![Said {
            language: language(),
            words: Words::of(TITLE)
                .follows("You aren't asked for every email.")
                .fact("In one day", "50 emails at most"),
        }]),
        Confirms::Sheet(_) => Confirmed::Sheet(vec![Shown {
            language: language(),
            sheet: Sheet {
                label: "What a guest gets".into(),
                paper: paper("10"),
                instead_of,
                examples: Some("An example, filled in for each guest".into()),
            },
        }]),
    }
}

fn book() -> Book {
    Book::of(vec![asked(
        3,
        "Bookings wants to change its email",
        one(rename("releases", "ships")),
    )])
}

fn sends(cx: &TestAppContext, instead_of: Option<Paper>) {
    cx.host()
        .handle::<Asks<Confirming>>(move |asks| Ok(worded(instead_of.clone(), asks)));
}

fn opened(instead_of: Option<Paper>, width: f32) -> TestAppContext {
    let mut cx = hosting(&book());
    sends(&cx, instead_of);
    cx.open::<Requests>();
    cx.simulate_resize(width, 700.);
    sign_in(&cx, ORTHORY);
    cx.host().stream::<HostRoute>().send("3".into());
    cx.run_until_parked();
    cx
}

fn has_each(cx: &TestAppContext, said: &[&str]) {
    let missing: Vec<_> = said.iter().filter(|said| !cx.has_text(said)).collect();
    assert!(missing.is_empty(), "{missing:?} of {:?}", cx.texts());
}

#[test]
fn a_letter_stands_as_it_arrives_over_the_answer_with_all_that_is_signed() {
    for width in [1000., 390.] {
        let mut cx = opened(None, width);
        has_each(
            &cx,
            &[
                TITLE,
                "You aren't asked for every email.",
                "What a guest gets",
                "the guest who booked",
                "Your table on 9 January",
                "We keep it for 10 minutes.",
                "An example, filled in for each guest",
                "In one day",
                "50 emails at most",
            ],
        );
        assert!(!cx.has_text("Rename a room"), "{:?}", cx.texts());
        assert!(!cx.has_text(say!(new_words)), "{:?}", cx.texts());
        press(&mut cx, "approval-verb-0");
        assert_eq!(cx.host().requests::<OpBulk>().len(), 1);
    }
}

#[test]
fn a_letter_that_changed_says_what_went_and_what_came() {
    let cx = opened(Some(paper("15")), 1000.);
    has_each(
        &cx,
        &[
            "We keep it for 15 10 minutes.",
            say!(new_words),
            say!(words_gone),
        ],
    );
}

#[test]
fn under_a_link_card_the_letter_unfolds_but_approve_needs_no_other_press() {
    let letter = "We keep it for 10 minutes.";
    for opens in [false, true] {
        let mut cx = opening(&book(), 3);
        sends(&cx, None);
        is_told_of_the_card(&cx);
        cx.run_until_parked();
        assert!(cx.texts().iter().any(|line| line.starts_with(TITLE)));
        assert!(!cx.has_text(letter) && shows(&cx, "approval-verb-0"));
        if opens {
            press(&mut cx, "approval-details");
            assert!(cx.has_text(letter));
            assert!(cx.host().requests::<OpBulk>().is_empty());
        }
        press(&mut cx, "approval-verb-0");
        assert_eq!(cx.host().requests::<OpBulk>().len(), 1);
        assert!(cx.host().requests::<LinkVisit>().is_empty());
    }
}
