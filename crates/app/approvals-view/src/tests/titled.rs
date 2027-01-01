//! In a link card a signer can answer from the summary. Details open below the answer, not in its place.
use approvals::{ProgramOp, Response as Answered, Subject as Target};
use view::Given;
use view::methods::{
    BlobSection, Description, FrameLayout, Framing, FramingGiven, LinkVisit, NamedSubmit, OpBulk,
    ProgramDescribe, Value,
};
use view::testing::TestAppContext;
use view::testing::laid::{Place, laid};

use super::guarded::guarding;
use super::passed_on::{NEEDS_CHIEF, PASS_ON};
use super::{
    Book, CHIEF, EDDY, TECH, archive, asked, builds, field, one, opened, opening, press, ran,
    rename, seen_in, shows, sign_in, step,
};

const APPROVE: &str = "approval-verb-0";
const DECLINE: &str = "approval-verb-1";
const ALWAYS: &str = "approval-verb-2";
const DETAILS: &str = "approval-details";
const SIGNATURE: &str = "approval-signature";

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

fn tidy(ops: Vec<ProgramOp>) -> Book {
    Book::of(vec![asked(3, "Tidy the rooms", Target::Ops(ops))])
}

fn report_card(book: &Book) -> TestAppContext {
    let mut cx = opening(book, 3);
    cx.host().handle::<ProgramDescribe>(|(program, _)| {
        let (title, fields) = match program.as_str() {
            "accounts" => (
                "Set manager",
                vec![
                    field("Account", Value::Account(TECH)),
                    field("Manager", Value::Account(CHIEF)),
                ],
            ),
            "computers" => (
                "Let workspace-report start a command on a computer · nightly-job",
                vec![
                    field("Computer", Value::text("ab".repeat(32))),
                    field("Starts", Value::text("generate-report")),
                    field("With", Value::text("--format=html")),
                    field("Checksum", Value::Hash(vec![0xcd; 32])),
                    field("Writes", Value::text("reports")),
                    field("Reaches", Value::text("the internet at port 443")),
                ],
            ),
            _ => return Ok(None),
        };
        Ok(Some(Description {
            title: title.into(),
            fields,
        }))
    });
    is_told_of_the_card(&cx);
    cx.opens_in_one_move(true);
    cx
}

#[test]
fn two_ops_with_eight_fields_stand_whole_and_end_in_a_signature() {
    let ops = vec![
        ProgramOp {
            program: "accounts".into(),
            payload: vec![1],
        },
        ProgramOp {
            program: "computers".into(),
            payload: vec![2],
        },
    ];
    let book = Book::of(vec![asked(
        3,
        "Set up the nightly report",
        Target::Ops(ops),
    )]);
    let mut cx = report_card(&book);
    assert!(
        cx.has_text("Set manager") && cx.has_text(&"ab".repeat(32)),
        "{:?}",
        cx.texts()
    );
    assert!(shows(&cx, APPROVE) && shows(&cx, DECLINE));
    assert!(!shows(&cx, DETAILS) && !shows(&cx, "approval-review"));
    let room = cx.style("approval-answer-now").min_size.height;
    press(&mut cx, APPROVE);
    assert_eq!(cx.host().requests::<OpBulk>().len(), 1);
    assert_eq!(cx.style("approval-answer-now").min_size.height, room);
    for signed in [&cx, &report_card(&book)] {
        assert!(shows(signed, SIGNATURE));
        assert!(!shows(signed, APPROVE) && !shows(signed, "approval-review"));
    }
}

fn long_ops() -> Vec<ProgramOp> {
    vec![
        archive("alpha", true),
        archive("beta", true),
        rename("releases", &"s".repeat(65)),
    ]
}

#[test]
fn on_a_phone_one_press_signs_every_op_without_opening_details() {
    let ops = long_ops();
    let book = tidy(ops.clone());
    book.offers_always.set(true);
    let mut cx = opening(&book, 3);
    cx.simulate_resize(390., 700.);
    cx.simulate_touch(true);
    is_told_of_the_card(&cx);
    cx.run_until_parked();
    let summary = seen_in(&cx, "approval-summed");
    assert!(summary.contains(&format!("2 × Archive a room · {}", ::chat::PROGRAM)));
    assert!(
        summary
            .iter()
            .any(|line| line.starts_with("1 × Rename a room"))
    );
    assert!(shows(&cx, DECLINE) && shows(&cx, ALWAYS) && shows(&cx, DETAILS));
    assert!(!shows(&cx, "approval-op"));
    let room = cx.style("approval-answer").min_size.height;
    press(&mut cx, APPROVE);
    let steps: Vec<_> = ops.into_iter().map(step).chain([ran(3)]).collect();
    assert_eq!(cx.host().requests::<OpBulk>(), [steps]);
    assert_eq!(room, cx.style("approval-answer").min_size.height);
    assert!(shows(&cx, SIGNATURE));
    for gone in [APPROVE, DECLINE, ALWAYS, "approval-review"] {
        assert!(!shows(&cx, gone));
    }
    press(&mut cx, DETAILS);
    for value in ["alpha", "beta", "releases", &"s".repeat(65)] {
        assert!(cx.has_text(value), "{:?}", cx.texts());
    }
    assert!(shows(&cx, SIGNATURE));
    assert!(cx.host().requests::<LinkVisit>().is_empty());
}

#[test]
fn a_long_list_of_short_ops_folds_without_dropping_any_group() {
    let ops = (0..15).map(|n| rename(&format!("old-{n}"), &format!("new-{n}")));
    let mut cx = titled(&tidy(ops.collect()), 3);
    let lines = seen_in(&cx, "approval-summary-lines");
    assert_eq!(lines.len(), 15);
    assert!(lines.last().unwrap().contains("new-14"));
    press(&mut cx, DETAILS);
    assert!(cx.has_text("old-0") && cx.has_text("new-14"));
    assert!(shows(&cx, APPROVE));
    press(&mut cx, DECLINE);
    assert!(shows(&cx, DETAILS) && !shows(&cx, APPROVE));
    assert!(!shows(&cx, SIGNATURE) && !shows(&cx, "approval-review"));
}

fn stands(cx: &TestAppContext, key: &str) -> Place {
    let laid = laid(cx.node("approval"), cx.styles(), 700.);
    laid.place(key)
        .unwrap_or_else(|| panic!("{key}: {:?}", cx.texts()))
}

#[test]
fn details_stands_beside_the_answers_and_the_signature_without_moving_the_card() {
    let mut cx = titled(&tidy(long_ops()), 3);
    let card = stands(&cx, "approval");
    let (details, approve) = (stands(&cx, DETAILS), stands(&cx, APPROVE));
    assert!(
        (details.top - approve.top).abs() < 1.,
        "{details:?} {approve:?}"
    );
    assert!(details.left > approve.right, "{details:?} {approve:?}");
    press(&mut cx, APPROVE);
    let (after, signature) = (stands(&cx, DETAILS), stands(&cx, SIGNATURE));
    assert!(signature.width() >= 256., "{signature:?}");
    assert!(after.left >= signature.right, "{after:?} {signature:?}");
    assert_eq!(after.top, details.top);
    assert_eq!(stands(&cx, "approval").height(), card.height());
}

#[test]
fn unfolded_details_do_not_say_the_summary_again() {
    let mut cx = titled(&tidy(long_ops()), 3);
    let said = crate::words::together(3);
    let times = |cx: &TestAppContext| cx.texts().iter().filter(|text| **text == said).count();
    assert_eq!(times(&cx), 1, "{:?}", cx.texts());
    press(&mut cx, DETAILS);
    assert!(cx.has_text("beta"));
    assert_eq!(times(&cx), 1, "{:?}", cx.texts());
}

#[test]
fn details_belong_to_the_request_and_reader_not_the_drawing() {
    let book = tidy(long_ops());
    let mut cx = titled(&book, 3);
    let above = seen_in(&cx, "approval-summed");
    press(&mut cx, DETAILS);
    is_told_of_the_card(&cx);
    cx.simulate_resize(390., 700.);
    cx.run_until_parked();
    assert!(shows(&cx, APPROVE) && cx.has_text("beta"));
    assert_eq!(above, seen_in(&cx, "approval-summed"));
    assert!(cx.host().requests::<LinkVisit>().is_empty());
    assert!(cx.host().requests::<OpBulk>().is_empty());
    assert!(cx.host().requests::<NamedSubmit>().is_empty());
    press(&mut cx, DETAILS);
    assert!(!cx.has_text("beta"));
    press(&mut cx, DETAILS);
    sign_in(&cx, EDDY);
    cx.run_until_parked();
    assert!(shows(&cx, DETAILS) && !cx.has_text("beta"));
}

#[test]
fn a_folded_request_keeps_the_device_check() {
    let book = guarding(tidy(long_ops()));
    book.offers_always.set(true);
    let cx = titled(&book, 3);
    assert!(shows(&cx, "approval-elsewhere") && shows(&cx, DECLINE));
    assert!(!shows(&cx, APPROVE) && !shows(&cx, ALWAYS));
}

#[test]
fn a_refusal_can_be_passed_on_without_unfolding() {
    let book = tidy(vec![
        rename("builds", &"s".repeat(65)),
        archive("beta", true),
    ]);
    book.offers_always.set(true);
    book.refuse(3, 0, error::code::UNAUTHORIZED, NEEDS_CHIEF);
    let mut cx = titled(&book, 3);
    press(&mut cx, APPROVE);
    assert!(
        shows(&cx, PASS_ON) && shows(&cx, DETAILS),
        "{:?}",
        cx.texts()
    );
    assert!(!shows(&cx, APPROVE) && !shows(&cx, ALWAYS));
    press(&mut cx, PASS_ON);
    assert!(!shows(&cx, PASS_ON) && shows(&cx, DETAILS));
    assert_eq!(cx.host().requests::<OpBulk>().len(), 1);
}

#[test]
fn a_vote_and_an_unread_op_each_have_a_line_and_the_bytes_unfold() {
    let vote = valset::Op::Vote(valset::Motion::Door { open: false });
    let title = valset::describe(&vote).title;
    let ops = vec![
        ProgramOp {
            program: "votes".into(),
            payload: abi::encode(&vote),
        },
        archive("alpha", true),
    ];
    let book = tidy(ops);
    let mut cx = opening(&book, 3);
    let shown = title.clone();
    cx.host().handle::<ProgramDescribe>(move |(program, _)| {
        Ok((program == "votes").then(|| Description {
            title: shown.clone(),
            fields: Vec::new(),
        }))
    });
    cx.host().handle::<BlobSection>(|_| Ok(None));
    is_told_of_the_card(&cx);
    cx.run_until_parked();
    let lines = seen_in(&cx, "approval-summary-lines");
    assert!(lines.iter().any(|line| line.contains(&title)));
    assert!(
        lines
            .iter()
            .any(|line| line.contains(say!(ops_programs_code_is_not))
                && line.contains(::chat::PROGRAM)),
        "{lines:?}"
    );
    assert!(shows(&cx, APPROVE));
    press(&mut cx, DETAILS);
    assert!(cx.has_text(&abi::hex(&archive("alpha", true).payload)));
}

#[test]
fn approval_by_somebody_else_and_withdrawal_leave_details_but_no_action() {
    for signed in [true, false] {
        let book = tidy(long_ops());
        if signed {
            book.answer_as(EDDY, 3, Answered::Ran);
        } else {
            book.take_back(3);
        }
        let mut cx = titled(&book, 3);
        assert_eq!(shows(&cx, SIGNATURE), signed);
        assert!(!shows(&cx, APPROVE) && !shows(&cx, "approval-review"));
        press(&mut cx, DETAILS);
        assert!(cx.has_text("beta"));
    }
}

#[test]
fn one_long_field_folds_only_the_details() {
    let digest = "d".repeat(64);
    for (name, folds) in [
        (&digest[..], false),
        (&format!("{digest}d"), true),
        ("two\nlines", true),
    ] {
        let target = one(rename("releases", name));
        let cx = titled(&Book::of(vec![asked(3, "Rename it", target)]), 3);
        assert!(shows(&cx, APPROVE));
        assert_eq!(shows(&cx, DETAILS), folds);
    }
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
