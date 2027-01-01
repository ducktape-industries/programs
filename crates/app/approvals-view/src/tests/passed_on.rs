//! A request whose op needs somebody else's signature than its reader's: what stands in place of a
//! try that would end the same way, the press that passes it on, and what is offered once the reader
//! comes back to it.
use approvals::{Op, PROGRAM, PassedOn};
use view::methods::{Call, NamedSubmit, OpBulk};
use view::testing::TestAppContext;

use super::many::wide;
use super::{
    Asks, Book, CHIEF, Identities, ORTHORY, archive, asked, builds, one, opened, press, rename,
    shows,
};

pub(super) const NEEDS_CHIEF: &str = "step 0: orthory may not rename builds. Ask chief (account 17) through ducktape-industries/approvals to sign this op";
const NEEDS_A_VOTE: &str = "step 0: only the validators may. Ask the person who manages each validator's computer, never the computer's own account, through ducktape-industries/approvals to sign this op as a vote of the role egress";
const NEEDS: &str = "This needs chief’s approval.";
pub(super) const PASS_ON: &str = "approval-pass-on";

fn needs(book: Book, n: u64, whom: &str) -> Book {
    book.refuse(n, 0, error::code::UNAUTHORIZED, whom);
    book
}

fn passed_on(n: u64) -> Call {
    let to = vec![CHIEF];
    Call {
        target: PROGRAM.into(),
        body: abi::encode(&Op::PassOn { n, to }),
    }
}

fn refused(book: &Book) -> TestAppContext {
    let mut cx = opened(book, 3);
    press(&mut cx, "approval-verb-0");
    cx
}

#[test]
fn a_refusal_that_names_who_signs_offers_to_ask_them_and_no_second_try() {
    let mut cx = refused(&needs(builds(), 3, NEEDS_CHIEF));
    let texts = cx.texts();
    for said in [NEEDS, "Ask chief", approvals::DECLINE] {
        assert!(cx.has_text(said), "{said}: {texts:?}");
    }
    assert!(!cx.has_text(say!(try_again)), "{texts:?}");
    assert!(!shows(&cx, "approval-verb-0"), "{texts:?}");
    press(&mut cx, PASS_ON);
    assert_eq!(cx.host().requests::<NamedSubmit>(), [passed_on(3)]);
    assert_eq!(cx.host().requests::<OpBulk>().len(), 1);
    let stands = "Asked by tech · passed on by orthory · waits for chief";
    assert!(cx.has_text(stands), "{:?}", cx.texts());
    for gone in [
        "approval-stopped",
        PASS_ON,
        "approval-verb-1",
        "approval-badge",
    ] {
        assert!(!shows(&cx, gone), "{gone}: {:?}", cx.texts());
    }
}

#[test]
fn what_it_needs_stands_while_it_is_being_passed_on() {
    let mut cx = refused(&needs(builds(), 3, NEEDS_CHIEF));
    cx.host().never::<NamedSubmit>();
    press(&mut cx, PASS_ON);
    for said in [NEEDS, "Ask chief"] {
        assert!(cx.has_text(said), "{said}: {:?}", cx.texts());
    }
    for verb in [PASS_ON, "approval-verb-1"] {
        assert!(cx.interactivity(verb).on_click.is_none(), "{verb}");
    }
}

#[test]
fn what_landed_goes_on_until_the_card_that_tells_of_it_is_read() {
    for (refusal, verb, other) in [
        (None, "approval-verb-0", "approval-verb-1"),
        (Some(NEEDS_CHIEF), PASS_ON, "approval-verb-1"),
    ] {
        let mut book = builds();
        let mut cx = match refusal {
            Some(refusal) => {
                book = needs(book, 3, refusal);
                refused(&book)
            }
            None => opened(&book, 3),
        };
        cx.host().never::<Asks<approvals::Approvals>>();
        press(&mut cx, verb);
        let texts = cx.texts();
        for verb in [verb, other] {
            assert!(
                cx.interactivity(verb).on_click.is_none(),
                "{verb}: {texts:?}"
            );
        }
        let offers_to_approve = shows(&cx, "approval-verb-0");
        assert_eq!(offers_to_approve, refusal.is_none(), "{texts:?}");
        let read = book.clone();
        cx.host()
            .handle::<Asks<approvals::Approvals>>(move |query| read.answer(query));
        cx.host().answer_held::<Asks<approvals::Approvals>>();
        cx.host().stand::<approvals::Approvals>().moved();
        cx.run_until_parked();
        for gone in [verb, other, "approval-stopped"] {
            assert!(!shows(&cx, gone), "{gone}: {:?}", cx.texts());
        }
    }
}

#[test]
fn whom_to_ask_is_named_before_the_network_says_who_they_are() {
    let mut cx = opened(&needs(builds(), 3, NEEDS_CHIEF), 3);
    cx.host().never::<Identities>();
    press(&mut cx, "approval-verb-0");
    assert!(cx.has_text("Ask chief"), "{:?}", cx.texts());
}

#[test]
fn a_pass_that_is_refused_itself_says_why_and_can_be_pressed_again() {
    let mut cx = refused(&needs(builds(), 3, NEEDS_CHIEF));
    let why = "approvals is not running here";
    cx.host().refuse::<NamedSubmit>("unavailable", why);
    press(&mut cx, PASS_ON);
    let texts = cx.texts();
    assert!(texts.iter().any(|text| text.contains(why)), "{texts:?}");
    for verb in [PASS_ON, "approval-verb-1"] {
        assert!(cx.interactivity(verb).on_click.is_some(), "{verb}");
    }
    assert!(!cx.has_text(say!(try_again)), "{texts:?}");
}

#[test]
fn where_nobody_can_be_named_only_declining_is_left() {
    let cx = refused(&needs(builds(), 3, NEEDS_A_VOTE));
    let texts = cx.texts();
    let vote = "Whoever approves changes in this workspace has to approve this.";
    assert!(cx.has_text(vote), "{texts:?}");
    let offered = [PASS_ON, "approval-verb-0", "approval-verb-1"].map(|verb| shows(&cx, verb));
    assert_eq!(offered, [false, false, true], "{texts:?}");
}

#[test]
fn one_who_handed_it_on_is_not_asked_it_again() {
    let book = needs(builds(), 3, NEEDS_CHIEF);
    let from_chief = PassedOn {
        by: CHIEF,
        height: 4,
        to: vec![ORTHORY],
    };
    book.passed.borrow_mut().insert(3, vec![from_chief]);
    let cx = refused(&book);
    for said in [NEEDS, "Asked by tech · passed on by chief · waits for you"] {
        assert!(cx.has_text(said), "{said}: {:?}", cx.texts());
    }
    let offered = [PASS_ON, "approval-verb-0", "approval-verb-1"].map(|verb| shows(&cx, verb));
    assert_eq!(offered, [false, false, true], "{:?}", cx.texts());
}

fn two() -> Book {
    let archives = one(archive("builds", true));
    let renames = one(rename("releases", "ships"));
    Book::of(vec![
        asked(3, "Archive the old build room", archives),
        asked(5, "Rename the release room", renames),
    ])
}

#[test]
fn a_reader_who_comes_back_to_it_may_approve_it_again() {
    let book = needs(two(), 3, NEEDS_CHIEF);
    let mut cx = wide(&book);
    press(&mut cx, "approval-waiting-3");
    press(&mut cx, "approval-verb-0");
    assert!(
        cx.has_text("Needs someone else"),
        "its row: {:?}",
        cx.texts()
    );
    press(&mut cx, "approval-waiting-5");
    press(&mut cx, "approval-waiting-3");
    assert!(!shows(&cx, "approval-stopped"), "{:?}", cx.texts());
    book.relent(3);
    press(&mut cx, "approval-verb-0");
    assert!(shows(&cx, "approval-signature"), "{:?}", cx.texts());
}

#[test]
fn one_of_many_that_needs_somebody_else_is_passed_on_where_it_stands() {
    let book = needs(two(), 5, NEEDS_CHIEF);
    let mut cx = wide(&book);
    press(&mut cx, "approval-tick-3");
    press(&mut cx, "approval-tick-5");
    press(&mut cx, "approval-approve-all");
    let texts = cx.texts();
    for said in [
        "1 approved, 1 needs someone else",
        say!(needs_someone_elses_approval_and),
    ] {
        assert!(cx.has_text(said), "{said}: {texts:?}");
    }
    assert!(!shows(&cx, "approval-approve-5"), "{texts:?}");
    press(&mut cx, "approval-pass-on-5");
    assert_eq!(cx.host().requests::<NamedSubmit>(), [passed_on(5)]);
    let title = "1 approved, 1 passed on";
    assert!(cx.has_text(title), "{:?}", cx.texts());
    assert!(cx.has_text("Waits for chief"), "{:?}", cx.texts());
}
