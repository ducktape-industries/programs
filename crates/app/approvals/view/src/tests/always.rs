//! An agent approved for good from its request: what the third press names and sends, what the card says
//! after it, and what stands where the app's own question about it is turned down.
use approvals::{LinkAction, LinkOp, ProgramOp, Response as Answered, Subject as Target};
use identity_role::Op as Identity;
use view::design;
use view::methods::{
    BulkStep, Call, Changes, GuardHere, LinkPlace, LinkVisit, NamedSubmit, OpBulk, PersonCheck,
    WatchGuard, refusal,
};
use view::testing::TestAppContext;

use super::{
    Book, ORTHORY, PEOPLE, Requests, TECH, archive, asked, builds, hosting, opened, press, ran,
    rename, shows, sign_in, step,
};

const ALWAYS: &str = "approval-verb-2";
const AGREED: &str = "approval-agreed";
/// The program that asks for votes, by its own account.
const VOTES: u64 = 900;

fn agrees() -> ProgramOp {
    ProgramOp {
        program: PEOPLE.into(),
        payload: abi::encode(&Identity::AgreeAheadTo { by: TECH }),
    }
}

fn knows_tech(book: Book) -> Book {
    book.offers_always.set(true);
    book
}

fn calls(steps: impl IntoIterator<Item = BulkStep>) -> Vec<Call> {
    let calls = steps.into_iter().map(|step| Call {
        target: step.target,
        body: step.body,
    });
    calls.collect()
}

fn says_it_is_on(cx: &TestAppContext) -> bool {
    cx.has_text("tech's requests go through without asking you from now on.")
}

#[test]
fn one_press_approves_this_and_whatever_the_agent_asks_next_and_says_where_it_is_turned_off() {
    let mut cx = opened(&knows_tech(builds()), 3);
    assert!(
        cx.has_text("Always approve tech's requests"),
        "{:?}",
        cx.texts()
    );
    press(&mut cx, ALWAYS);
    let frame = vec![step(agrees()), step(archive("builds", true)), ran(3)];
    assert_eq!(cx.host().requests::<OpBulk>(), [frame]);
    assert!(shows(&cx, "approval-badge"), "{:?}", cx.texts());
    assert!(says_it_is_on(&cx), "{:?}", cx.texts());
    cx.host().handle::<LinkVisit>(|_| Ok(()));
    press(&mut cx, "approval-agreed-settings");
    let settings = "duck://example-0a1b2c3d/people/approvals";
    assert_eq!(cx.host().visited(LinkPlace::Here), [settings]);
}

#[test]
fn the_card_says_it_no_more_once_it_is_turned_off() {
    let book = knows_tech(builds());
    let mut cx = opened(&book, 3);
    let changes = cx.host().stream::<Changes<approvals::Approvals>>();
    press(&mut cx, ALWAYS);
    assert!(says_it_is_on(&cx), "{:?}", cx.texts());
    book.agreed.borrow_mut().clear();
    changes.send(None);
    cx.run_until_parked();
    assert!(!shows(&cx, AGREED), "{:?}", cx.texts());
    assert!(shows(&cx, "approval-badge"), "{:?}", cx.texts());
}

#[test]
fn a_plain_yes_agrees_to_nothing_more() {
    let mut cx = opened(&knows_tech(builds()), 3);
    press(&mut cx, "approval-verb-0");
    let frame = vec![step(archive("builds", true)), ran(3)];
    assert_eq!(cx.host().requests::<OpBulk>(), [frame]);
    assert!(!shows(&cx, AGREED), "{:?}", cx.texts());
}

#[test]
fn under_a_finger_the_card_keeps_the_room_of_three_answers_once_one_is_given() {
    let mut cx = opened(&knows_tech(builds()), 3);
    cx.simulate_touch(true);
    cx.run_until_parked();
    let ladder = design::TOUCH;
    let three = ladder.control * 3. + design::space::SM * 2.;
    let room = |cx: &TestAppContext| cx.style("approval-answer").min_size.height;
    assert_eq!(room(&cx), Some(three.into()));
    press(&mut cx, "approval-verb-0");
    assert_eq!(room(&cx), Some(three.into()));
}

#[test]
fn several_ops_and_the_agreement_are_one_frame() {
    let ops = vec![archive("alpha", true), rename("builds", "ships")];
    let request = asked(3, "Tidy the rooms", Target::Ops(ops.clone()));
    let mut cx = super::many::wide(&knows_tech(Book::of(vec![request])));
    press(&mut cx, "approval-waiting-3");
    press(&mut cx, ALWAYS);
    let [first, second] = ops.try_into().expect("two ops");
    let frame = vec![step(agrees()), step(first), step(second), ran(3)];
    assert_eq!(cx.host().requests::<OpBulk>(), [frame]);
    assert!(says_it_is_on(&cx), "{:?}", cx.texts());
}

#[test]
fn a_choice_is_answered_with_the_agreement_before_its_programs_op() {
    let op = archive("builds", true);
    let choice = Target::Choice {
        program: op.program.clone(),
        key: "7".into(),
        approve: op.payload.clone(),
        decline: vec![0],
    };
    let mut request = asked(3, "Vote for the new chat", choice);
    request.asker = VOTES;
    let mut cx = opened(&knows_tech(Book::of(vec![request])), 3);
    assert!(
        cx.has_text("Always approve tech's requests"),
        "it names whom the program asks for: {:?}",
        cx.texts()
    );
    press(&mut cx, ALWAYS);
    let frame = vec![step(agrees()), step(op)];
    assert_eq!(cx.host().requests::<OpBulk>(), [frame]);
    assert!(says_it_is_on(&cx), "{:?}", cx.texts());
}

#[test]
fn a_no_on_the_apps_question_leaves_the_request_and_the_agreement_alone() {
    let book = knows_tech(builds());
    let mut cx = opened(&book, 3);
    let stood = cx.texts();
    cx.host()
        .refuse::<OpBulk>(refusal::CONSENT_REFUSED, "the person did not confirm");
    press(&mut cx, ALWAYS);
    assert_eq!(cx.texts(), stood);
    assert!(cx.host().requests::<NamedSubmit>().is_empty());
}

#[test]
fn where_the_ops_go_in_turn_agreeing_goes_first_and_a_no_to_it_sends_nothing_more() {
    let book = knows_tech(builds());
    book.refuse(3, 1, error::code::UNSUPPORTED, "step 1 waits");
    let mut cx = opened(&book, 3);
    cx.host()
        .refuse::<NamedSubmit>(refusal::CONSENT_REFUSED, "the person did not confirm");
    press(&mut cx, ALWAYS);
    let sent = cx.host().requests::<NamedSubmit>();
    assert_eq!(sent, calls([step(agrees())]));
    assert!(!shows(&cx, AGREED), "{:?}", cx.texts());
    assert!(shows(&cx, "approval-verb-0"), "{:?}", cx.texts());

    let sent = book.clone();
    cx.host()
        .handle::<NamedSubmit>(move |call| Ok(sent.runs_alone(&call)));
    press(&mut cx, ALWAYS);
    let all = [step(agrees()), step(archive("builds", true)), ran(3)];
    let sent = cx.host().requests::<NamedSubmit>();
    assert_eq!(sent[1..], calls(all));
    assert!(says_it_is_on(&cx), "{:?}", cx.texts());
}

#[test]
fn an_op_refused_after_the_agreement_landed_says_both() {
    let book = knows_tech(builds());
    book.refuse(3, 1, error::code::UNSUPPORTED, "step 1 waits");
    let mut cx = opened(&book, 3);
    let sent = book.clone();
    cx.host().handle::<NamedSubmit>(move |call| {
        Ok(match call.target == ::chat::PROGRAM {
            true => view::methods::Submitted::Refused {
                frame: [1; 32],
                until: 9,
                refusal: view::host::Error::new("unavailable", "no node serves it"),
            },
            false => sent.runs_alone(&call),
        })
    });
    press(&mut cx, ALWAYS);
    assert!(shows(&cx, "approval-stopped"), "{:?}", cx.texts());
    assert!(shows(&cx, "approval-verb-0"), "{:?}", cx.texts());
    assert!(says_it_is_on(&cx), "{:?}", cx.texts());
}

#[test]
fn an_op_that_ran_unrecorded_offers_its_record_alone() {
    let book = knows_tech(builds());
    book.refuse(3, 1, error::code::UNSUPPORTED, "step 1 waits");
    let mut cx = opened(&book, 3);
    let sent = book.clone();
    cx.host().handle::<NamedSubmit>(move |call| {
        Ok(match call.target == approvals::PROGRAM {
            true => view::methods::Submitted::Refused {
                frame: [1; 32],
                until: 9,
                refusal: view::host::Error::new("unavailable", "the node is restarting"),
            },
            false => sent.runs_alone(&call),
        })
    });
    press(&mut cx, ALWAYS);
    assert!(cx.has_text("Record it"), "{:?}", cx.texts());
    for gone in ["approval-verb-1", ALWAYS] {
        assert!(!shows(&cx, gone), "{gone}: {:?}", cx.texts());
    }
}

#[test]
fn it_stands_only_where_this_device_approves() {
    let book = knows_tech(builds());
    *book.guards.borrow_mut() = vec![identity_role::Key {
        scheme: abi::Scheme::MlDsa65,
        key: vec![0xfa],
        label: Some("iPhone (Face ID)".into()),
        added_at: 1,
    }];
    for (check, approves) in [(None, false), (Some(PersonCheck::Face), true)] {
        let mut cx = hosting(&book);
        cx.open::<Requests>();
        cx.simulate_resize(1000., 700.);
        let key = check.is_some().then(|| vec![0xfa]);
        cx.host()
            .stream::<WatchGuard>()
            .hold(GuardHere { check, key });
        sign_in(&cx, ORTHORY);
        cx.run_until_parked();
        press(&mut cx, "approval-waiting-3");
        for verb in ["approval-verb-0", ALWAYS] {
            assert_eq!(shows(&cx, verb), approves, "{verb}: {:?}", cx.texts());
        }
        assert!(shows(&cx, "approval-verb-1"));
    }
}

#[test]
fn an_agent_nobody_offers_has_the_two_answers_alone() {
    let cx = opened(&builds(), 3);
    assert!(shows(&cx, "approval-verb-1") && !shows(&cx, ALWAYS));
}

#[test]
fn a_request_answered_elsewhere_under_the_press_is_told_as_it_ended() {
    let book = knows_tech(builds());
    let mut cx = opened(&book, 3);
    book.refuse(3, 2, error::code::WRONG_STATE, "step 2: it is over");
    book.answer_as(super::EDDY, 3, Answered::Ran);
    press(&mut cx, ALWAYS);
    assert!(!shows(&cx, "approval-stopped"), "{:?}", cx.texts());
    assert!(!shows(&cx, AGREED), "none of the frame landed");
}

/// approvals' third action for `request`, after what Approve sends there.
pub(super) fn third(approve: &LinkAction) -> LinkAction {
    let agrees = agrees();
    let sends = match approve.sends.as_slice() {
        [one] if one.program == abi::bulk::PROGRAM => {
            let bulk: abi::bulk::Bulk = abi::decode(&one.op).unwrap();
            let steps = bulk.steps.into_iter().map(|step| ProgramOp {
                program: step.target,
                payload: step.payload,
            });
            let (program, op) = approvals::as_one([agrees].into_iter().chain(steps));
            vec![LinkOp { program, op }]
        }
        sends => {
            let first = LinkOp {
                program: agrees.program,
                op: agrees.payload,
            };
            [&[first], sends].concat()
        }
    };
    LinkAction {
        label: approvals::ALWAYS_APPROVE.into(),
        sends,
    }
}
