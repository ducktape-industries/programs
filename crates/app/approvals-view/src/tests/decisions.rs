//! The words on a decision button belong to the asker, never to the signature machinery.
use super::*;
use approvals::{Decision, DecisionAnswer, Op, Undo};
use view::methods::{LinkPlace, LinkVisit};

const POST: &str = "duck://example-0a1b2c3d/@ducktape-industries/chat/launch/42";

fn question(n: u64, change: impl FnOnce(&mut Decision)) -> Approval {
    let Op::AskDecision {
        asks, mut decision, ..
    } = approvals::examples::ask_decision()
    else {
        unreachable!()
    };
    change(&mut decision);
    asked(n, &asks, Target::Decision(decision))
}

#[test]
fn an_answer_in_the_thread_still_leaves_the_exact_post_and_the_work_with_the_answer() {
    let ask = question(3, |d| d.points[0].yes.says = approvals::APPROVE.into());
    let book = Book::of(vec![ask]).came_from(3, POST);
    let mut cx = opened(&book, 3);
    cx.host().handle::<LinkVisit>(|_| Ok(()));
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    assert!(cx.has_text("Desk shifts"), "{:?}", cx.texts());
    assert!(cx.has_text("One more paid hour each weekday."));
    assert!(shows(&cx, "decision-origin"));
    assert!(!shows(&cx, "approval-verb-0"));
    press(&mut cx, "decision-yes");
    assert!(cx.host().requests::<OpBulk>().is_empty());
    let sends = cx.host().requests::<NamedSubmit>();
    assert_eq!(sends.len(), 1);
    assert_eq!(
        sends[0].body,
        abi::encode(&Op::AnswerDecision {
            n: 3,
            answer: DecisionAnswer::single(true)
        })
    );
    assert!(cx.has_text("Yes: Approve"), "{:?}", cx.texts());
    assert!(!shows(&cx, "decision-yes"));
    assert!(shows(&cx, "decision-work"));
    press(&mut cx, "decision-origin");
    assert_eq!(cx.host().visited(LinkPlace::Beside), [POST]);
}

fn final_say(d: &mut Decision) {
    d.points[0].undo = Undo::Cannot {
        why: "The shift will already be paid for.".into(),
    };
}

#[test]
fn an_irreversible_yes_takes_a_slide_but_a_no_does_not() {
    let book = Book::of(vec![question(3, final_say)]).came_from(3, POST);
    let mut cx = opened(&book, 3);
    assert!(shows(&cx, "decision-yes-knob"), "{:?}", cx.texts());
    press(&mut cx, "decision-no");
    assert!(cx.has_text("No: Keep nine"), "{:?}", cx.texts());
}

#[test]
fn an_irreversible_recommendation_is_not_a_preselected_yes() {
    let ask = question(3, |d| {
        d.points[0].asks = Some("Weekdays?".into());
        d.points.push(d.points[0].clone());
        d.points[1].asks = Some("Weekends?".into());
        final_say(d);
    });
    let book = Book::of(vec![ask]).came_from(3, POST);
    let mut cx = opened(&book, 3);
    assert!(!shows(&cx, "decision-all"));
    press(&mut cx, "decision-side-0-true");
    assert!(shows(&cx, "decision-all-knob"));
    press(&mut cx, "decision-side-0-false");
    assert!(!shows(&cx, "decision-all-knob"));
    press(&mut cx, "decision-all");
    let sends = cx.host().requests::<NamedSubmit>();
    assert_eq!(
        sends[0].body,
        abi::encode(&Op::AnswerDecision {
            n: 3,
            answer: DecisionAnswer::Points { yes: vec![1] }
        })
    );
}

#[test]
fn the_old_link_keeps_its_words_and_never_offers_the_new_choices() {
    let old = Approval {
        state: State::Closed,
        ..question(3, |_| {})
    };
    let new = question(4, |d| d.instead_of = Some(3));
    let book = Book::of(vec![old, new])
        .came_from(3, POST)
        .came_from(4, POST);
    let cx = opened(&book, 3);
    assert!(shows(&cx, "decision-replaced"));
    assert!(shows(&cx, "decision-origin"));
    assert!(!shows(&cx, "decision-words"));
    assert!(!shows(&cx, "decision-yes"));
}

#[test]
fn a_decision_cannot_be_added_to_a_batch_of_signatures() {
    let book = Book::of(vec![
        question(3, |_| {}),
        asked(4, "Archive tests", one(archive("tests", true))),
        asked(5, "Rename builds", one(rename("builds", "ships"))),
    ])
    .came_from(3, POST);
    let cx = many::wide(&book);
    assert!(shows(&cx, "approval-tick-4"));
    assert!(!shows(&cx, "approval-tick-3"));
}
