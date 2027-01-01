//! A request that is over by the time the reader's own answer reaches it: answered by another signer
//! or on another device, or taken back. It shows how it ended and who ended it, never a refusal.
use approvals::{Request as Approval, Response as Answered};
use view::methods::{BulkStep, Bulked, Changes, Haptic, HostHaptic, OpBulk};
use view::testing::TestAppContext;

use super::{
    Book, EDDY, ORTHORY, archive, asked, builds, hosting, one, opened, press, ran, shows, sign_in,
};
use crate::Requests;

fn answered_under_the_press(by: u64, with: Answered) -> TestAppContext {
    let book = builds();
    let mut cx = opened(&book, 3);
    let changes = cx.host().stream::<Changes<approvals::Approvals>>();
    cx.host().never::<OpBulk>();
    press(&mut cx, "approval-verb-0");
    book.answer_as(by, 3, with);
    changes.send(None);
    cx.run_until_parked();
    book.refuse(3, 1, error::code::WRONG_STATE, "step 1: request 3 is over");
    cx.host().handle::<OpBulk>(move |steps| Ok(book.run(steps)));
    cx.host().answer_held::<OpBulk>();
    cx.run_until_parked();
    cx
}

#[test]
fn a_press_that_finds_it_answered_shows_who_answered_and_no_failure() {
    for by in [EDDY, ORTHORY] {
        let cx = answered_under_the_press(by, Answered::Ran);
        assert_eq!(cx.host().requests::<OpBulk>().len(), 1);
        assert!(!shows(&cx, "approval-stopped"), "{:?}", cx.texts());
        assert!(shows(&cx, "approval-badge"), "{:?}", cx.texts());
        assert!(shows(&cx, "approval-signature"), "{:?}", cx.texts());
        assert!(!shows(&cx, "approval-verb-0"));
        assert!(cx.host().requests::<HostHaptic>().is_empty());
    }
    let cx = answered_under_the_press(EDDY, Answered::Declined);
    assert!(!shows(&cx, "approval-stopped"), "{:?}", cx.texts());
    for said in ["Declined by eddy", "Asked by tech"] {
        assert!(cx.has_text(said), "{said}: {:?}", cx.texts());
    }
}

#[test]
fn a_press_refused_before_the_card_heard_of_the_answer_draws_no_failure_either() {
    let book = builds();
    let mut cx = opened(&book, 3);
    let changes = cx.host().stream::<Changes<approvals::Approvals>>();
    book.answer_as(EDDY, 3, Answered::Ran);
    book.refuse(3, 1, error::code::WRONG_STATE, "step 1: request 3 is over");
    press(&mut cx, "approval-verb-0");
    assert!(!shows(&cx, "approval-stopped"), "{:?}", cx.texts());
    changes.send(None);
    cx.run_until_parked();
    assert!(shows(&cx, "approval-badge"), "{:?}", cx.texts());
    assert!(!shows(&cx, "approval-stopped"), "{:?}", cx.texts());
}

fn five() -> Book {
    let rooms = ["alpha", "beta", "gamma", "delta", "epsilon"];
    let each = (3..).zip(rooms);
    let each = each.map(|(n, room)| {
        let why = format!("{room} 방을 보관합니다");
        asked(n, &why, one(archive(room, true)))
    });
    Book::of(each.collect::<Vec<Approval>>())
}

fn wide(book: &Book) -> TestAppContext {
    let mut cx = hosting(book);
    cx.open::<Requests>();
    cx.simulate_resize(1000., 700.);
    sign_in(&cx, ORTHORY);
    cx.run_until_parked();
    cx
}

fn lines_ending(cx: &TestAppContext, with: &str) -> usize {
    let texts = cx.texts();
    texts.iter().filter(|text| text.ends_with(with)).count()
}

#[test]
fn one_answered_elsewhere_in_a_batch_is_told_apart_from_a_refusal() {
    let book = five();
    let mut cx = wide(&book);
    press(&mut cx, "approval-alike-3");
    book.answer_as(EDDY, 4, Answered::Ran);
    book.take_back(5);
    let sent = book.clone();
    cx.host().handle::<OpBulk>(move |steps: Vec<BulkStep>| {
        let answered_on_the_way = steps.last() == Some(&ran(6));
        if answered_on_the_way {
            sent.answer_as(EDDY, 6, Answered::Declined);
            return Ok(Bulked::Refused {
                frame: [1; 32],
                until: 9,
                step: 1,
                refusal: view::host::Error::new(error::code::WRONG_STATE, "step 1: over"),
            });
        }
        Ok(sent.run(steps))
    });
    press(&mut cx, "approval-approve-all");
    let texts = cx.texts();
    assert!(cx.has_text("2 approved, 3 over already"), "{texts:?}");
    assert!(cx.has_text(say!(over_before_your_answer_came)), "{texts:?}");
    assert!(!shows(&cx, "approval-refused"), "{texts:?}");
    for (n, how) in [
        (4, " · approved by eddy"),
        (5, " · taken back by tech"),
        (6, " · declined by eddy"),
    ] {
        assert!(shows(&cx, &format!("approval-over-{n}")), "{n}: {texts:?}");
        assert_eq!(lines_ending(&cx, how), 1, "{how}: {texts:?}");
        for gone in ["refusal", "approve", "decline"] {
            assert!(!shows(&cx, &format!("approval-{gone}-{n}")), "{gone} {n}");
        }
    }
    let felt = cx.host().requests::<HostHaptic>();
    assert_eq!(felt, [Haptic::Done], "nothing failed");
}
