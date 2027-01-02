//! The signature a request ends in: whose it is, when a pen writes it before the reader, that the card
//! is as tall signed as it was with its verbs, and that nobody's stands under what was done unasked.
use approvals::Response as Answered;
use view::methods::{ChainFacts, FactsPage};
use view::testing::TestAppContext;

use super::{Book, EDDY, ORTHORY, answered, builds, opened, opening, press, shows};

const SIGNATURE: &str = "approval-signature";

fn ended(by: u64, with: Answered) -> Book {
    let book = builds();
    let request = book.requests.borrow()[0].clone();
    book.requests.replace(vec![answered(request, by, 43, with)]);
    book
}

fn signed_by(cx: &TestAppContext) -> Option<String> {
    cx.find(SIGNATURE)?;
    let label = cx.interactivity(SIGNATURE).aria.label.clone();
    label.map(|label| label.to_string())
}

fn is_being_written(cx: &TestAppContext) -> bool {
    let line = cx.interactivity("line").motion.as_ref();
    line.is_some_and(|motion| motion.enter.is_some())
}

#[test]
fn a_press_of_approve_is_signed_where_the_verbs_stood_in_as_much_room() {
    let mut cx = opened(&builds(), 3);
    let room = cx.style("approval-answer-now").min_size.height;
    assert!(room.is_some() && !shows(&cx, SIGNATURE));
    press(&mut cx, "approval-verb-0");
    assert_eq!(signed_by(&cx).as_deref(), Some("approved by orthory"));
    assert!(is_being_written(&cx));
    assert!(cx.has_text("orthory · 12:00 PM"), "{:?}", cx.texts());
    assert_eq!(cx.style("approval-answer-now").min_size.height, room);
}

#[test]
fn a_request_opened_after_it_was_approved_stands_signed_and_nothing_writes() {
    let cx = opened(&ended(EDDY, Answered::Ran), 3);
    assert_eq!(signed_by(&cx).as_deref(), Some("approved by eddy"));
    assert!(!is_being_written(&cx));
    assert!(cx.has_text("eddy · 15 Jan 2027"), "{:?}", cx.texts());
    assert!(cx.has_text("Asked by tech"), "the signature says by whom");
}

#[test]
fn a_request_approved_just_now_is_signed_with_its_time_though_the_node_keeps_no_block_of_then() {
    let mut cx = opening(&ended(EDDY, Answered::Ran), 3);
    cx.host().handle::<ChainFacts>(|_| {
        Ok(FactsPage {
            blocks: Vec::new(),
            listed_from: Some(901),
        })
    });
    cx.run_until_parked();
    assert!(cx.has_text("eddy · 15 Jan 2027"), "{:?}", cx.texts());
}

#[test]
fn a_declined_request_has_no_signature() {
    let mut cx = opened(&builds(), 3);
    press(&mut cx, "approval-verb-1");
    assert!(!shows(&cx, SIGNATURE) && !shows(&cx, "approval-answer"));
    assert!(cx.has_text("Declined by orthory"), "{:?}", cx.texts());
    assert!(cx.has_text("Asked by tech"), "its badge says by whom");
}

#[test]
fn a_reader_who_approved_after_another_sees_their_own_signature() {
    let book = ended(EDDY, Answered::Ran);
    let request = book.requests.borrow()[0].clone();
    book.requests
        .replace(vec![answered(request, ORTHORY, 44, Answered::Ran)]);
    let cx = opened(&book, 3);
    assert_eq!(signed_by(&cx).as_deref(), Some("approved by orthory"));
    assert!(cx.has_text("Asked by tech · approved by eddy"));
}

#[test]
fn what_was_done_for_somebody_unasked_bears_no_signature_of_theirs() {
    let done = (
        Answered::Applied { height: 43 },
        "Asked by tech · done without asking orthory",
    );
    let why = "that room is archived";
    let refused = (
        Answered::Failed { why: why.into() },
        "Asked by tech · refused, and orthory was not asked: that room is archived",
    );
    for (answered, says) in [done, refused] {
        let cx = opened(&ended(ORTHORY, answered), 3);
        assert!(!shows(&cx, SIGNATURE) && !shows(&cx, "approval-verb-0"));
        assert!(cx.has_text(says), "{:?}", cx.texts());
    }
}
