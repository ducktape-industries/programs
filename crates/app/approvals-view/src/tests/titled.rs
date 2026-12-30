//! A request under a card that already wrote its title: what it leaves out, where it offers the
//! verbs, and where it only opens the whole.
use approvals::{Answered, Target};
use view::Given;
use view::methods::{FrameLayout, Framing, FramingGiven, LinkPlace, LinkVisit, OpBulk};
use view::testing::TestAppContext;

use super::{
    Book, REQUEST_3, archive, asked, builds, opened, opening, press, ran, rename, shows, step,
};

pub(super) fn titled(book: &Book, n: u64) -> TestAppContext {
    let mut cx = opened(book, n);
    is_told_of_the_card(&cx);
    cx.run_until_parked();
    cx
}

pub(super) fn is_told_of_the_card(cx: &TestAppContext) {
    let given = Given {
        inline: true,
        titled: true,
        ..Given::default()
    };
    cx.host().stream::<FramingGiven>().send(Framing {
        given: given.to_bytes(),
        hears: false,
        layout: FrameLayout::Flow,
    });
}

#[test]
fn it_opens_once_with_its_approve_in_whatever_order_its_answers_land() {
    for is_last_first in [false, true] {
        let mut cx = opening(&builds(), 3);
        is_told_of_the_card(&cx);
        cx.opens_in_one_move(is_last_first);
        assert!(shows(&cx, "approval-verb-0"), "{:?}", cx.texts());
    }
}

#[test]
fn it_leaves_out_its_title_and_answers_there() {
    let mut cx = titled(&builds(), 3);
    let texts = cx.texts();
    assert!(!cx.has_text("Archive the old build room"), "{texts:?}");
    assert!(cx.has_text("Asked by tech"), "{texts:?}");
    assert!(cx.has_text("Archive a room"), "{texts:?}");
    press(&mut cx, "approval-verb-0");
    let sent = cx.host().requests::<OpBulk>();
    assert_eq!(sent, [vec![step(archive("builds", true)), ran(3)]]);
    assert!(!shows(&cx, "approval-verb-0"));
    assert!(shows(&cx, "approval-op"), "it stays: {:?}", cx.texts());
    assert!(!shows(&cx, "approval-badge"), "its card says how it ended");
}

#[test]
fn several_ops_are_summed_up_with_no_approve_and_open_whole() {
    let ops = vec![
        archive("alpha", true),
        archive("beta", true),
        rename("releases", "ships"),
    ];
    let book = Book::of(vec![asked(3, "Tidy the rooms", Target::Ops(ops))]);
    let mut cx = titled(&book, 3);
    let texts = cx.texts();
    assert!(!shows(&cx, "approval-verb-0"), "{texts:?}");
    let chat = ::chat::PROGRAM;
    assert!(
        cx.has_text(&format!("2 × Archive a room · {chat}")),
        "{texts:?}"
    );
    assert!(cx.has_text("Review all 3"), "{texts:?}");
    cx.host().handle::<LinkVisit>(|_| Ok(()));
    press(&mut cx, "approval-review");
    assert_eq!(cx.host().visited(LinkPlace::Beside), [REQUEST_3]);
    assert!(cx.host().requests::<OpBulk>().is_empty());
}

#[test]
fn one_op_with_a_value_longer_than_a_digest_opens_whole_before_any_approve() {
    let digest = "d".repeat(64);
    let offers = |name: &str| {
        let target = super::one(rename("releases", name));
        let cx = titled(&Book::of(vec![asked(3, "Rename it", target)]), 3);
        let approve = shows(&cx, "approval-verb-0");
        (approve, shows(&cx, "approval-review"))
    };
    assert_eq!(offers(&digest), (true, false));
    assert_eq!(offers(&format!("{digest}d")), (false, true));
    assert_eq!(offers("two\nlines"), (false, true));
}

#[test]
fn one_another_signer_answered_says_who() {
    let book = builds();
    let closed = {
        let request = book.requests.borrow()[0].clone();
        super::answered(request, super::EDDY, 43, Answered::Declined)
    };
    book.requests.replace(vec![closed]);
    let cx = titled(&book, 3);
    assert!(
        cx.has_text("Asked by tech · declined by eddy"),
        "{:?}",
        cx.texts()
    );
    assert!(!shows(&cx, "approval-verb-0"));
}
