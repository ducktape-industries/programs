//! An account whose approvals ask for its person: many go out at one card on a device that can, and a
//! device that can't leaves Approve out and names the keys that do.
use approvals::{Called, Op};
use view::host::Error;
use view::methods::{
    ALL, BulkStep, EachEnd, GuardHere, HostMethods, Hosted, Method as _, NamedSubmit, NewGuard,
    OpBulk, OpSubmitEach, PersonCheck, ProgramDescribe, Submitted, WatchGuard, refusal,
};
use view::testing::TestAppContext;

use super::many::{frame, three};
use super::{Book, ORTHORY, archive, hosting, items, press, ran, rename, shows, sign_in};
use crate::Requests;

const FACE: &[u8] = &[0xfa, 0xce];

fn guard(key: &[u8], label: &str) -> identity_role::Key {
    identity_role::Key {
        scheme: abi::Scheme::MlDsa65,
        key: key.to_vec(),
        label: Some(label.into()),
        added_at: 1,
    }
}

fn guards() -> [identity_role::Key; 2] {
    [
        guard(FACE, "iPhone (Face ID)"),
        guard(&[0x0d], identity_role::RECOVERY_KEY_LABEL),
    ]
}

fn faced() -> GuardHere {
    GuardHere {
        check: Some(PersonCheck::Face),
        key: Some(FACE.to_vec()),
    }
}

/// orthory's requests on a device that checks him as `here` says.
fn on(book: &Book, here: GuardHere) -> TestAppContext {
    let mut cx = hosting(book);
    opens(&mut cx, book, here);
    cx
}

fn opens(cx: &mut TestAppContext, book: &Book, here: GuardHere) {
    let sent = book.clone();
    cx.host().handle::<OpSubmitEach>(move |acts| {
        let each = acts.into_iter().map(|steps| EachEnd {
            answer: Some(Ok(sent.run(steps))),
        });
        Ok(each.collect())
    });
    cx.open::<Requests>();
    cx.simulate_resize(1000., 700.);
    cx.host().stream::<WatchGuard>().hold(here);
    sign_in(cx, ORTHORY);
    cx.run_until_parked();
}

fn guarded() -> Book {
    guarding(three())
}

pub(super) fn guarding(book: Book) -> Book {
    *book.guards.borrow_mut() = guards().to_vec();
    book
}

fn sent(cx: &TestAppContext) -> Vec<Vec<Vec<BulkStep>>> {
    cx.host().requests::<OpSubmitEach>()
}

#[test]
fn many_are_approved_after_one_check_each_a_frame_of_its_own() {
    let mut cx = on(&guarded(), faced());
    press(&mut cx, "approval-alike-3");
    press(&mut cx, "approval-approve-all");
    let each = vec![
        frame(3, archive("alpha", true)),
        frame(4, archive("beta", true)),
        frame(6, archive("gamma", true)),
    ];
    assert_eq!(sent(&cx), [each]);
    assert!(cx.host().requests::<OpBulk>().is_empty());
    assert!(cx.has_text("3 approved"), "{:?}", cx.texts());
}

#[test]
fn one_refused_leaves_the_others_of_the_same_check_approved() {
    let book = guarded();
    book.refuse(4, 0, "unauthorized", "step 0: only the room's owner");
    let mut cx = on(&book, faced());
    press(&mut cx, "approval-alike-3");
    press(&mut cx, "approval-approve-all");
    let texts = cx.texts();
    assert!(cx.has_text("2 approved, 1 refused"), "{texts:?}");
    assert!(shows(&cx, "approval-refusal-4"));
    book.relent(4);
    press(&mut cx, "approval-approve-4");
    let again = cx.host().requests::<OpBulk>();
    assert_eq!(again, [frame(4, archive("beta", true))]);
    assert!(cx.has_text("3 approved"), "{:?}", cx.texts());
}

#[test]
fn a_check_that_is_put_off_approves_none_and_each_waits_on() {
    let mut cx = on(&guarded(), faced());
    cx.host()
        .handle::<OpSubmitEach>(|_| Err(Error::new(refusal::CONSENT_REFUSED, "Not approved.")));
    press(&mut cx, "approval-alike-3");
    press(&mut cx, "approval-approve-all");
    assert_eq!(sent(&cx).len(), 1, "asked once, not once a request");
    for n in [3, 4, 6] {
        assert!(shows(&cx, &format!("approval-approve-{n}")), "{n}");
    }
}

#[test]
fn an_end_a_later_app_says_is_not_known_yet_and_the_others_stand() {
    let book = guarded();
    let mut cx = on(&book, faced());
    cx.host().handle::<OpSubmitEach>(move |acts| {
        let each = acts.into_iter().enumerate().map(|(at, steps)| EachEnd {
            answer: (at != 1).then(|| Ok(book.run(steps))),
        });
        Ok(each.collect())
    });
    press(&mut cx, "approval-alike-3");
    press(&mut cx, "approval-approve-all");
    let texts = cx.texts();
    assert!(cx.has_text("2 approved, 1 not known yet"), "{texts:?}");
}

#[test]
fn an_op_that_waits_on_another_program_goes_alone_and_its_record_after_it() {
    let book = guarded();
    book.refuse(4, 0, error::code::UNSUPPORTED, "step 0 waits");
    let mut cx = on(&book, faced());
    press(&mut cx, "approval-alike-3");
    press(&mut cx, "approval-approve-all");
    let calls = cx.host().requests::<NamedSubmit>();
    let alone: Vec<BulkStep> = calls
        .into_iter()
        .map(|call| BulkStep {
            target: call.target,
            body: call.body,
            fills: Vec::new(),
        })
        .collect();
    assert_eq!(alone, frame(4, archive("beta", true)));
    assert!(cx.has_text("3 approved"), "{:?}", cx.texts());
}

#[test]
fn each_of_many_is_recorded_with_what_it_names_as_the_reader_read_it() {
    let rooms = [(3, "alpha"), (4, "beta"), (5, "gamma")];
    let asks = rooms.map(|(n, room)| items::archiving(n, room));
    let book = guarding(Book::of(asks.into()));
    let mut cx = hosting(&book);
    cx.host()
        .handle::<ProgramDescribe>(|(_, bytes)| Ok(items::told(&bytes)));
    items::named_by_chat(&cx, |room| Some(format!("#{room} room")));
    opens(&mut cx, &book, faced());
    press(&mut cx, "approval-alike-3");
    press(&mut cx, "approval-approve-all");
    let frames = sent(&cx).remove(0);
    let recorded: Vec<Op> = frames
        .iter()
        .map(|steps| items::recorded(&steps[1].body))
        .collect();
    let named = rooms.map(|(n, room)| Op::RanAs {
        n,
        called: vec![Called {
            program: ::chat::PROGRAM.into(),
            path: vec![room.into()],
            name: format!("#{room} room"),
        }],
    });
    assert_eq!(recorded, named);
}

#[test]
fn one_that_ran_already_goes_as_its_record_alone_and_never_runs_again() {
    let book = guarded();
    book.refuse(4, 0, error::code::UNSUPPORTED, "step 0 waits");
    let mut cx = on(&book, faced());
    cx.host().handle::<NamedSubmit>(|call| {
        Ok(match call.target == approvals::PROGRAM {
            true => Submitted::Refused {
                frame: [1; 32],
                until: 9,
                refusal: Error::new("unavailable", "the node is restarting"),
            },
            false => view::testing::applied(Vec::new()),
        })
    });
    press(&mut cx, "approval-alike-3");
    press(&mut cx, "approval-approve-all");
    let texts = cx.texts();
    assert!(cx.has_text("2 approved, 1 ran, not recorded"), "{texts:?}");
    press(&mut cx, "approval-done");
    press(&mut cx, "approval-tick-4");
    press(&mut cx, "approval-tick-5");
    press(&mut cx, "approval-approve-all");
    let again = vec![vec![ran(4)], frame(5, rename("releases", "ships"))];
    assert_eq!(sent(&cx).pop(), Some(again));
    let texts = cx.texts();
    assert!(cx.has_text("1 approved, 1 ran, not recorded"), "{texts:?}");
    let calls = cx.host().requests::<NamedSubmit>().into_iter();
    let ran = calls.filter(|call| call.target == ::chat::PROGRAM);
    assert_eq!(ran.count(), 1);
}

#[test]
fn a_check_that_ended_without_the_person_is_told_and_the_request_can_be_approved_still() {
    let mut cx = on(&guarded(), faced());
    press(&mut cx, "approval-waiting-5");
    let told = "You weren’t checked, so nothing was signed.";
    cx.host().refuse::<OpBulk>(refusal::NO_CHECK, told);
    cx.host().refuse::<NamedSubmit>(refusal::NO_CHECK, told);
    press(&mut cx, "approval-verb-0");
    assert!(cx.has_text(told), "{:?}", cx.texts());
    assert!(shows(&cx, "approval-verb-0"));
}

#[test]
fn declining_many_asks_for_nobody() {
    let mut cx = on(&guarded(), faced());
    press(&mut cx, "approval-alike-3");
    press(&mut cx, "approval-decline-all");
    assert!(sent(&cx).is_empty());
    assert!(cx.has_text("3 declined"), "{:?}", cx.texts());
}

#[test]
fn a_device_that_cant_check_leaves_approve_out_and_names_what_does() {
    let mut cx = on(&guarded(), GuardHere::default());
    press(&mut cx, "approval-alike-3");
    assert!(!shows(&cx, "approval-approve-all"), "{:?}", cx.texts());
    assert!(shows(&cx, "approval-decline-all"));
    let keys = "iPhone (Face ID)";
    assert!(cx.has_text(&say!(this_device_cant_check_you, keys)));
}

#[test]
fn an_open_request_on_such_a_device_is_declined_there_or_approved_elsewhere() {
    let mut cx = on(&guarded(), GuardHere::default());
    press(&mut cx, "approval-waiting-5");
    assert!(shows(&cx, "approval-elsewhere"), "{:?}", cx.texts());
    assert!(!shows(&cx, "approval-verb-0"));
    assert!(shows(&cx, "approval-verb-1"));
}

#[test]
fn a_device_that_could_check_says_where_it_is_let_in() {
    let could = GuardHere {
        key: None,
        ..faced()
    };
    let mut cx = on(&guarded(), could);
    press(&mut cx, "approval-alike-3");
    let keys = "iPhone (Face ID)";
    assert!(cx.has_text(&say!(this_device_doesnt_approve_yet, keys)));
}

#[test]
fn words_on_paper_are_named_where_nothing_else_is_left() {
    let book = three();
    *book.guards.borrow_mut() = guards()[1..].to_vec();
    let mut cx = on(&book, GuardHere::default());
    press(&mut cx, "approval-alike-3");
    let keys = identity_role::RECOVERY_KEY_LABEL;
    assert!(cx.has_text(&say!(this_device_cant_check_you, keys)));
}

#[test]
fn an_app_from_before_the_check_approves_as_ever_and_is_not_said_to_be_old() {
    let since = [WatchGuard::KIND, NewGuard::KIND, OpSubmitEach::KIND];
    let kinds = ALL.iter().filter(|kind| !since.contains(kind));
    let before = Hosted {
        level: WatchGuard::SINCE - 1,
        kinds: kinds.map(|kind| (*kind).to_owned()).collect(),
    };
    let mut cx = hosting(&three());
    cx.host().refuse_unlisted(&before);
    cx.host()
        .handle::<HostMethods>(move |()| Ok(before.clone()));
    cx.open::<Requests>();
    cx.simulate_resize(1000., 700.);
    sign_in(&cx, ORTHORY);
    cx.run_until_parked();
    assert!(cx.find("older-host").is_none(), "{:?}", cx.texts());
    press(&mut cx, "approval-alike-3");
    press(&mut cx, "approval-approve-all");
    assert_eq!(cx.host().requests::<OpBulk>().len(), 3);
    assert!(cx.find("older-host").is_none(), "{:?}", cx.texts());
}

#[test]
fn an_account_without_guards_sends_each_as_ever() {
    let mut cx = on(&three(), faced());
    press(&mut cx, "approval-alike-3");
    press(&mut cx, "approval-approve-all");
    assert!(sent(&cx).is_empty());
    assert_eq!(cx.host().requests::<OpBulk>().len(), 3);
}
