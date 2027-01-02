//! One request's card as the account that reads it changes, and as requests beside it do: nothing
//! offered to one account, told to it or begun by it passes to the next.
use approvals::{Query, Request as Approval, Response as Answered};
use view::methods::{Changes, HostSession, OpBulk, Session};
use view::prelude::Query as Asks;

use super::{
    Book, EDDY, ORTHORY, archive, asked, builds, numbered, one, opened, press, shows, sign_in,
};

type Approvals = Asks<approvals::Approvals>;

fn of_both() -> Book {
    let archive = one(archive("builds", true));
    Book::of(vec![Approval {
        signers: vec![ORTHORY, EDDY],
        ..asked(3, "Archive the old build room", archive)
    }])
}

#[test]
fn the_verbs_offered_to_one_account_are_gone_before_the_next_ones_are_read() {
    let book = builds();
    let mut cx = opened(&book, 3);
    assert!(shows(&cx, "approval-verb-0"));
    cx.host().never::<Approvals>();
    sign_in(&cx, EDDY);
    cx.run_until_parked();
    let texts = cx.texts();
    assert!(!shows(&cx, "approval-verb-0"), "eddy signs it: {texts:?}");
    cx.host()
        .handle::<Approvals>(move |query| book.answer(query));
    cx.host().answer_held::<Approvals>();
    cx.run_until_parked();
    let texts = cx.texts();
    assert!(cx.has_text("Archive the old build room"), "{texts:?}");
    assert!(!shows(&cx, "approval-verb-0"), "{texts:?}");
}

#[test]
fn why_one_accounts_send_stopped_is_not_told_to_the_next() {
    let book = of_both();
    book.refuse(3, 0, "unauthorized", "step 0: only the room's owner");
    let mut cx = opened(&book, 3);
    press(&mut cx, "approval-verb-0");
    assert!(shows(&cx, "approval-stopped"), "{:?}", cx.texts());
    sign_in(&cx, EDDY);
    cx.run_until_parked();
    assert!(shows(&cx, "approval-verb-0"), "{:?}", cx.texts());
    assert!(!shows(&cx, "approval-stopped"), "{:?}", cx.texts());
}

#[test]
fn why_a_send_stopped_is_still_told_once_its_account_is_told_again() {
    let book = of_both();
    book.refuse(3, 0, "unauthorized", "step 0: only the room's owner");
    let mut cx = opened(&book, 3);
    press(&mut cx, "approval-verb-0");
    cx.host().stream::<HostSession>().send(Session {
        chain_id: super::CHAIN.into(),
        ..Session::default()
    });
    cx.run_until_parked();
    sign_in(&cx, ORTHORY);
    cx.run_until_parked();
    assert!(shows(&cx, "approval-stopped"), "{:?}", cx.texts());
}

#[test]
fn a_send_of_one_account_still_out_does_not_hold_the_next_ones_verbs() {
    let book = of_both();
    let mut cx = opened(&book, 3);
    cx.host().never::<OpBulk>();
    press(&mut cx, "approval-verb-0");
    sign_in(&cx, EDDY);
    cx.run_until_parked();
    let sent = book.clone();
    cx.host().handle::<OpBulk>(move |steps| Ok(sent.run(steps)));
    press(&mut cx, "approval-verb-0");
    assert_eq!(cx.host().requests::<OpBulk>().len(), 2);
    assert!(shows(&cx, "approval-badge"), "{:?}", cx.texts());
}

#[test]
fn a_change_of_another_request_reads_nothing_of_an_open_card_again() {
    let book = builds();
    let mut cx = opened(&book, 3);
    let read = cx.host().requests::<Approvals>().len();
    let changes = cx.host().stream::<Changes<approvals::Approvals>>();
    book.ask(asked(7, "Archive the lab", one(archive("lab", true))));
    changes.send(None);
    cx.run_until_parked();
    let asked_again = cx.host().requests::<Approvals>().split_off(read);
    let of_the_card = |query: &Query| match query {
        Query::Request { n } => *n == 3,
        Query::LinkStatus { path } | Query::LinkActions { path, .. } => numbered(path) == 3,
        _ => false,
    };
    assert!(!asked_again.iter().any(of_the_card));
    book.close(3, Answered::Ran);
    changes.send(None);
    cx.run_until_parked();
    assert!(shows(&cx, "approval-badge"), "{:?}", cx.texts());
}
