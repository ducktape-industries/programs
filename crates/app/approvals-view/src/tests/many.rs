//! Many requests answered at once: which stand as one row, what the gathering writes out above its
//! verbs, what each press sends, and what stays when one is refused.
use approvals::{Request as Approval, Response as Answered, Subject as Target};
use view::host::Error;
use view::methods::{
    BulkStep, Bulked, ChainHeads, ChainTx, Changes, Haptic, Head, HostHaptic, HostSession, Located,
    NamedChanges, NamedSubmit, OpBulk, Outcome, Receipt, Submitted, Tx, refusal,
};
use view::testing::TestAppContext;
use view::testing::laid::{Place, laid};
use view::wire::Node;

use super::{
    Book, CHIEF, EDDY, ProgramOp, archive, asked, hosting, one, press, ran, rename, shows, sign_in,
    step,
};
use crate::Requests;

const ORTHORY: u64 = super::ORTHORY;

fn archiving(n: u64, room: &str) -> Approval {
    let why = format!("{room} 방을 보관합니다");
    asked(n, &why, one(archive(room, true)))
}

fn renaming(n: u64) -> Approval {
    let op = one(rename("releases", "ships"));
    asked(n, "Rename the release room", op)
}

pub(super) fn wide(book: &Book) -> TestAppContext {
    let mut cx = hosting(book);
    cx.open::<Requests>();
    cx.simulate_resize(1000., 700.);
    sign_in(&cx, ORTHORY);
    cx.run_until_parked();
    cx
}

pub(super) fn three() -> Book {
    Book::of(vec![
        archiving(3, "alpha"),
        archiving(4, "beta"),
        renaming(5),
        archiving(6, "gamma"),
    ])
}

pub(super) fn frame(n: u64, op: ProgramOp) -> Vec<BulkStep> {
    vec![step(op), ran(n)]
}

fn place(texts: &[String], said: &str) -> usize {
    let at = texts.iter().rposition(|text| text == said);
    at.unwrap_or_else(|| panic!("{said}: {texts:?}"))
}

#[test]
fn alike_requests_are_one_row_that_says_what_tells_them_apart() {
    let cx = wide(&three());
    let texts = cx.texts();
    assert!(shows(&cx, "approval-alike-3"), "{texts:?}");
    for n in [3, 4, 6] {
        assert!(!shows(&cx, &format!("approval-waiting-{n}")));
    }
    assert!(shows(&cx, "approval-waiting-5"));
    assert!(cx.has_text("3 alike"));
    assert!(cx.has_text("alpha, beta, gamma"), "{texts:?}");
    assert!(cx.has_text("… 방을 보관합니다"), "{texts:?}");
}

#[test]
fn a_difference_the_programs_words_leave_out_stands_alone() {
    let hidden = one(archive("gamma", false));
    let hidden = asked(6, "gamma 방을 보관합니다", hidden);
    let book = Book::of(vec![archiving(3, "alpha"), archiving(4, "beta"), hidden]);
    let cx = wide(&book);
    assert!(cx.has_text("2 alike"), "{:?}", cx.texts());
    assert!(shows(&cx, "approval-waiting-6"));
}

#[test]
fn another_askers_and_an_unexplained_sentence_stand_alone() {
    let of_chief = Approval {
        asker: CHIEF,
        ..archiving(5, "gamma")
    };
    let warns = asked(
        6,
        "delta 방을 보관하고 기록을 지웁니다",
        one(archive("delta", true)),
    );
    let book = Book::of(vec![
        archiving(3, "alpha"),
        archiving(4, "beta"),
        of_chief,
        warns,
    ]);
    let cx = wide(&book);
    assert!(cx.has_text("2 alike"), "{:?}", cx.texts());
    assert!(shows(&cx, "approval-waiting-5"));
    assert!(shows(&cx, "approval-waiting-6"));
}

#[test]
fn one_press_approves_every_alike_request_each_on_its_own_oldest_first() {
    let mut cx = wide(&three());
    press(&mut cx, "approval-alike-3");
    let texts = cx.texts();
    assert!(cx.has_text("3 selected"), "{texts:?}");
    for said in ["alpha", "beta", "gamma"] {
        assert!(cx.has_text(said), "{said}: {texts:?}");
    }
    press(&mut cx, "approval-approve-all");
    let sent = cx.host().requests::<OpBulk>();
    let expected = [
        frame(3, archive("alpha", true)),
        frame(4, archive("beta", true)),
        frame(6, archive("gamma", true)),
    ];
    assert_eq!(sent, expected);
    assert!(cx.has_text("3 approved"), "{:?}", cx.texts());
    assert_eq!(
        cx.host().requests::<HostHaptic>(),
        [Haptic::Done],
        "once for them all"
    );
    assert!(!shows(&cx, "approval-alike-3"));
    assert!(shows(&cx, "approval-waiting-5"));
    press(&mut cx, "approval-done");
    assert!(!shows(&cx, "approval-gathered"));
}

#[test]
fn unlike_requests_are_written_out_first_and_an_unticked_one_is_not_sent() {
    let mut cx = wide(&three());
    press(&mut cx, "approval-tick-3");
    press(&mut cx, "approval-tick-5");
    let texts = cx.texts();
    assert!(cx.has_text("4 selected"), "{texts:?}");
    let unlike = place(&texts, "Unlike the others");
    assert!(unlike < place(&texts, "Rename a room"), "{texts:?}");
    assert!(place(&texts, "Rename a room") < place(&texts, "3 alike"));
    assert!(place(&texts, "3 alike") < place(&texts, "Approve 4"));
    press(&mut cx, "approval-chosen-4");
    assert!(cx.has_text("Approve 3"), "{:?}", cx.texts());
    press(&mut cx, "approval-approve-all");
    let expected = [
        frame(3, archive("alpha", true)),
        frame(5, rename("releases", "ships")),
        frame(6, archive("gamma", true)),
    ];
    assert_eq!(cx.host().requests::<OpBulk>(), expected);
    assert!(shows(&cx, "approval-waiting-4"), "{:?}", cx.texts());
}

fn stands(cx: &TestAppContext, says: &str) -> Place {
    let laid = laid(cx.node("approval-gathered"), cx.styles(), 390.);
    let said = laid.said();
    let said = said.iter().find(|said| said.says == says);
    said.unwrap_or_else(|| panic!("{says}: {:?}", cx.texts()))
        .drawn
}

#[test]
fn an_answer_leaves_what_is_read_where_it_stood() {
    for verb in ["approval-approve-all", "approval-decline-all"] {
        let mut cx = wide(&three());
        press(&mut cx, "approval-tick-3");
        press(&mut cx, "approval-tick-5");
        let read = ["Rename the release room", "alpha", "beta", "gamma"];
        let stood = read.map(|says| stands(&cx, says));
        press(&mut cx, verb);
        assert_eq!(read.map(|says| stands(&cx, says)), stood, "{verb}");
    }
}

#[test]
fn one_refused_leaves_the_others_approved_and_waits_with_its_reason() {
    let book = three();
    book.refuse(4, 0, "unauthorized", "step 0: only the room's owner");
    let mut cx = wide(&book);
    press(&mut cx, "approval-alike-3");
    press(&mut cx, "approval-approve-all");
    let texts = cx.texts();
    assert!(cx.has_text("2 approved, 1 refused"), "{texts:?}");
    assert!(shows(&cx, "approval-refusal-4"));
    assert!(shows(&cx, "approval-waiting-4"));
    assert!(shows(&cx, "approval-waiting-refused-4"), "{texts:?}");
    book.relent(4);
    press(&mut cx, "approval-approve-4");
    let sent = cx.host().requests::<OpBulk>();
    assert_eq!(sent.len(), 4);
    assert_eq!(sent[3], frame(4, archive("beta", true)));
    assert!(cx.has_text("3 approved"), "{:?}", cx.texts());
}

#[test]
fn a_refused_one_can_be_declined_where_it_is_told() {
    let book = three();
    book.refuse(4, 0, "unauthorized", "step 0: only the room's owner");
    let mut cx = wide(&book);
    press(&mut cx, "approval-alike-3");
    press(&mut cx, "approval-approve-all");
    assert_eq!(cx.host().requests::<HostHaptic>(), [Haptic::Failed]);
    press(&mut cx, "approval-decline-4");
    assert!(cx.has_text("2 approved, 1 declined"), "{:?}", cx.texts());
    assert!(!shows(&cx, "approval-waiting-4"));
}

#[test]
fn decline_records_each_and_sends_no_op_of_theirs() {
    let mut cx = wide(&three());
    press(&mut cx, "approval-alike-3");
    press(&mut cx, "approval-decline-all");
    assert!(cx.host().requests::<OpBulk>().is_empty());
    assert!(cx.host().requests::<HostHaptic>().is_empty());
    let sent = cx.host().requests::<NamedSubmit>();
    let declined = [3, 4, 6].map(|n| super::here(approvals::Op::Decline { n }).op);
    let bodies: Vec<Vec<u8>> = sent.into_iter().map(|call| call.body).collect();
    assert_eq!(bodies, declined);
    assert!(cx.has_text("3 declined"), "{:?}", cx.texts());
}

fn marked(cx: &TestAppContext, mark: &str) -> Option<String> {
    let mark = cx.find(mark)?.interactivity()?;
    mark.aria.label.as_ref().map(ToString::to_string)
}

#[test]
fn a_declined_request_never_wears_the_mark_of_an_approved_one() {
    let mut cx = wide(&three());
    press(&mut cx, "approval-alike-3");
    press(&mut cx, "approval-decline-all");
    for n in [3, 4, 6] {
        let declined = marked(&cx, &format!("approval-declined-{n}"));
        assert_eq!(declined.as_deref(), Some(say!(declined_in_text)), "{n}");
        assert!(!shows(&cx, &format!("approval-landed-{n}")), "{n}");
    }
    let mut cx = wide(&three());
    press(&mut cx, "approval-alike-3");
    press(&mut cx, "approval-approve-all");
    let approved = marked(&cx, "approval-landed-3");
    assert_eq!(approved.as_deref(), Some(say!(approved_in_text)));
}

#[test]
fn why_one_was_refused_is_said_once_where_it_is_answered_again() {
    let why = "only the room's owner";
    let says_why = |cx: &TestAppContext| {
        let texts = cx.texts().into_iter();
        texts
            .filter(|text| text.to_lowercase().contains(why))
            .count()
    };
    let book = three();
    book.refuse(5, 0, "unauthorized", "step 0: only the room's owner");
    let mut cx = wide(&book);
    press(&mut cx, "approval-waiting-5");
    press(&mut cx, "approval-verb-0");
    assert!(shows(&cx, "approval-stopped"), "{:?}", cx.texts());
    assert!(cx.has_text("Refused"), "its row: {:?}", cx.texts());
    assert_eq!(says_why(&cx), 1, "on its card: {:?}", cx.texts());
    press(&mut cx, "approval-tick-5");
    assert!(shows(&cx, "approval-refusal-5"), "{:?}", cx.texts());
    assert_eq!(says_why(&cx), 1, "gathered: {:?}", cx.texts());
}

#[test]
fn a_row_of_alike_requests_says_how_many_of_them_were_refused() {
    let book = three();
    book.refuse(4, 0, "unauthorized", "step 0: only the room's owner");
    book.refuse(6, 0, "unauthorized", "step 0: only the room's owner");
    let mut cx = wide(&book);
    press(&mut cx, "approval-alike-3");
    press(&mut cx, "approval-tick-5");
    press(&mut cx, "approval-approve-all");
    assert!(cx.has_text("2 of 2 refused"), "{:?}", cx.texts());
}

#[test]
fn one_answered_elsewhere_before_its_turn_is_not_sent() {
    let book = three();
    let mut cx = wide(&book);
    press(&mut cx, "approval-alike-3");
    book.close(4, Answered::Ran);
    press(&mut cx, "approval-approve-all");
    assert_eq!(cx.host().requests::<OpBulk>().len(), 2);
    let title = "2 approved, 1 over already";
    assert!(cx.has_text(title), "{:?}", cx.texts());
}

#[test]
fn while_they_are_sent_nothing_else_starts_and_each_shows_where_it_stands() {
    let mut cx = wide(&three());
    cx.host().never::<OpBulk>();
    press(&mut cx, "approval-alike-3");
    press(&mut cx, "approval-approve-all");
    let texts = cx.texts();
    assert!(cx.has_text("Approving 3"), "{texts:?}");
    assert!(cx.has_text("0 of 3 approved"), "{texts:?}");
    assert!(shows(&cx, "approval-sending-3"));
    assert!(shows(&cx, "approval-next-4"));
    let idle = cx.interactivity("approval-tick-5").on_click.is_none();
    assert!(idle, "no tick while they are sent");
    press(&mut cx, "approval-waiting-5");
    let idle = cx.interactivity("approval-verb-0").on_click.is_none();
    assert!(idle, "no verb of another request while they are sent");
    assert_eq!(cx.host().requests::<OpBulk>().len(), 1);
}

#[test]
fn an_alike_group_pressed_while_one_request_is_sent_is_gathered_and_waits_for_it() {
    let mut cx = wide(&three());
    cx.host().never::<OpBulk>();
    press(&mut cx, "approval-waiting-5");
    press(&mut cx, "approval-verb-0");
    press(&mut cx, "approval-alike-3");
    let idle = cx.interactivity("approval-approve-all").on_click.is_none();
    assert!(idle, "one send is out at a time");
    assert_eq!(cx.host().requests::<OpBulk>().len(), 1);
}

fn is_closing(mark: &Node) -> bool {
    let motion = mark.interactivity().and_then(|mark| mark.motion.as_ref());
    motion.is_some_and(|motion| motion.enter.is_some()) || mark.children().iter().any(is_closing)
}

#[test]
fn each_ring_closes_into_a_check_as_its_request_lands() {
    let book = three();
    let mut cx = wide(&book);
    cx.host().never::<OpBulk>();
    press(&mut cx, "approval-alike-3");
    press(&mut cx, "approval-approve-all");
    assert!(shows(&cx, "approval-sending-3") && shows(&cx, "approval-next-6"));
    let sent = book.clone();
    cx.host().handle::<OpBulk>(move |steps| Ok(sent.run(steps)));
    cx.host().answer_held::<OpBulk>();
    cx.run_until_parked();
    assert!(cx.has_text("3 approved"), "{:?}", cx.texts());
    for n in [3, 4, 6] {
        let mark = format!("approval-landed-{n}");
        assert!(is_closing(cx.node(&mark)), "{n}");
    }
}

#[test]
fn a_narrow_window_gathers_under_the_list_and_reviews_on_its_own_screen() {
    let mut cx = hosting(&three());
    cx.open::<Requests>();
    cx.simulate_resize(390., 800.);
    cx.simulate_touch(true);
    sign_in(&cx, ORTHORY);
    cx.run_until_parked();
    assert!(!shows(&cx, "approval-gathered-bar"));
    press(&mut cx, "approval-tick-5");
    assert!(cx.has_text("1 selected"), "{:?}", cx.texts());
    assert!(
        !shows(&cx, "approval-approve-all"),
        "nothing to press unread"
    );
    press(&mut cx, "approval-review");
    assert!(cx.has_text("Rename a room"), "{:?}", cx.texts());
    assert!(shows(&cx, "approval-approve-all"));
    cx.simulate_back();
    cx.run_until_parked();
    assert!(cx.has_text("1 selected"));
    press(&mut cx, "approval-clear");
    assert!(!shows(&cx, "approval-gathered-bar"));
}

#[test]
fn one_request_alone_has_nothing_to_tick() {
    let cx = wide(&Book::of(vec![renaming(5)]));
    assert!(shows(&cx, "approval-waiting-5"));
    assert!(!shows(&cx, "approval-tick-5"));
}

#[test]
fn a_request_of_several_ops_is_never_gathered_with_a_like_one() {
    let ops = |room: &str| Target::Ops(vec![archive(room, true), rename(room, "old")]);
    let book = Book::of(vec![
        asked(3, "Tidy the rooms", ops("alpha")),
        asked(4, "Tidy the rooms", ops("beta")),
    ]);
    let mut cx = wide(&book);
    assert!(shows(&cx, "approval-waiting-3"), "{:?}", cx.texts());
    assert!(shows(&cx, "approval-waiting-4"));
    press(&mut cx, "approval-tick-3");
    let texts = cx.texts();
    assert!(
        cx.has_text("All 2 go through together, or none of them does."),
        "{texts:?}"
    );
    assert!(cx.has_text("Archive a room"), "{texts:?}");
    assert!(cx.has_text("Rename a room"), "{texts:?}");
}

#[test]
fn alike_answers_are_one_row_of_history_that_opens_each() {
    let book = three();
    for n in [3, 4, 6] {
        book.close(n, Answered::Ran);
    }
    let mut cx = wide(&book);
    press(&mut cx, "approval-tab-history");
    assert!(cx.has_text("3 approved"), "{:?}", cx.texts());
    assert!(cx.has_text("gamma, beta, alpha"), "{:?}", cx.texts());
    press(&mut cx, "approval-answered-6-at-46");
    press(&mut cx, "approval-open-4");
    assert!(shows(&cx, "approval-badge"), "{:?}", cx.texts());
    assert!(cx.has_text("beta 방을 보관합니다"), "{:?}", cx.texts());
}

#[test]
fn an_open_group_of_answers_drawn_alone_is_read_again_by_the_view_that_replaces_this_one() {
    let book = three();
    for n in [3, 4, 6] {
        book.close(n, Answered::Ran);
    }
    let mut cx = wide(&book);
    cx.simulate_resize(480., 700.);
    cx.run_until_parked();
    press(&mut cx, "approval-tab-history");
    press(&mut cx, "approval-answered-6-at-46");
    assert!(shows(&cx, "approval-open-4"), "{:?}", cx.texts());
    let snapshot = cx.snapshot().unwrap();
    let mut again = hosting(&book);
    let restored = again.restore::<Requests>(&snapshot);
    assert!(restored.is_ok());
    again.simulate_resize(480., 700.);
    sign_in(&again, ORTHORY);
    again.run_until_parked();
    assert!(shows(&again, "approval-open-4"), "{:?}", again.texts());
}

#[test]
fn ticked_requests_drawn_alone_give_way_to_the_lists_once_nothing_is_ticked() {
    let book = three();
    let mut cx = wide(&book);
    cx.simulate_resize(480., 700.);
    cx.run_until_parked();
    press(&mut cx, "approval-tick-5");
    press(&mut cx, "approval-review");
    assert!(!shows(&cx, "approval-tabs"), "{:?}", cx.texts());
    let snapshot = cx.snapshot().unwrap();
    sign_in(&cx, EDDY);
    cx.run_until_parked();
    assert!(shows(&cx, "approval-tabs"), "{:?}", cx.texts());
    let mut again = hosting(&book);
    let restored = again.restore::<Requests>(&snapshot);
    assert!(restored.is_ok());
    again.simulate_resize(480., 700.);
    sign_in(&again, ORTHORY);
    again.run_until_parked();
    assert!(shows(&again, "approval-tabs"), "{:?}", again.texts());
}

#[test]
fn an_open_group_of_answers_stays_open_as_another_like_it_lands() {
    let book = three();
    for n in [3, 4] {
        book.close(n, Answered::Ran);
    }
    let mut cx = wide(&book);
    press(&mut cx, "approval-tab-history");
    press(&mut cx, "approval-answered-4-at-44");
    assert!(shows(&cx, "approval-open-3"), "{:?}", cx.texts());
    book.close(6, Answered::Ran);
    let changes = cx.host().stream::<Changes<approvals::Approvals>>();
    changes.send(None);
    cx.run_until_parked();
    for n in [3, 4, 6] {
        let key = format!("approval-open-{n}");
        assert!(shows(&cx, &key), "{n}: {:?}", cx.texts());
    }
}

#[test]
fn ops_the_app_asks_about_itself_wait_for_a_press_each() {
    let book = three();
    let mut cx = wide(&book);
    let sent = book.clone();
    cx.host()
        .handle::<OpBulk>(move |steps| match steps.last() == Some(&ran(3)) {
            true => Ok(sent.run(steps)),
            false => Err(Error::new(refusal::NEEDS_GESTURE, "needs a press or key")),
        });
    press(&mut cx, "approval-alike-3");
    press(&mut cx, "approval-approve-all");
    let texts = cx.texts();
    assert!(
        cx.has_text("1 approved, 2 waiting for your press"),
        "{texts:?}"
    );
    assert!(shows(&cx, "approval-needs-press"), "{texts:?}");
    assert!(!shows(&cx, "approval-refused"), "{texts:?}");
    let sent = book.clone();
    cx.host().handle::<OpBulk>(move |steps| Ok(sent.run(steps)));
    press(&mut cx, "approval-approve-4");
    let texts = cx.texts();
    assert!(
        cx.has_text("2 approved, 1 waiting for your press"),
        "{texts:?}"
    );
    press(&mut cx, "approval-approve-6");
    assert!(cx.has_text("3 approved"), "{:?}", cx.texts());
}

#[test]
fn one_turned_down_on_the_apps_own_question_waits_and_is_no_refusal() {
    let book = three();
    let mut cx = wide(&book);
    let sent = book.clone();
    cx.host()
        .handle::<OpBulk>(move |steps| match steps.last() == Some(&ran(4)) {
            true => Err(Error::new(refusal::CONSENT_REFUSED, "no")),
            false => Ok(sent.run(steps)),
        });
    press(&mut cx, "approval-alike-3");
    press(&mut cx, "approval-approve-all");
    let texts = cx.texts();
    assert!(
        cx.has_text("2 approved, 1 waiting for your press"),
        "{texts:?}"
    );
    assert!(!shows(&cx, "approval-refused"), "{texts:?}");
    assert!(!shows(&cx, "approval-refusal-4"), "{texts:?}");
    assert!(shows(&cx, "approval-waiting-4"), "{texts:?}");
    assert!(!shows(&cx, "approval-waiting-refused-4"), "{texts:?}");
    assert_eq!(cx.host().requests::<HostHaptic>(), [Haptic::Done]);
    let sent = book.clone();
    cx.host().handle::<OpBulk>(move |steps| Ok(sent.run(steps)));
    press(&mut cx, "approval-approve-4");
    assert!(cx.has_text("3 approved"), "{:?}", cx.texts());
}

#[test]
fn one_that_ran_without_its_record_is_told_apart_and_never_run_again() {
    let book = three();
    book.refuse(4, 0, error::code::UNSUPPORTED, "step 0 waits");
    let mut cx = wide(&book);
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
    assert!(cx.has_text("Record it"), "{texts:?}");
    assert!(!shows(&cx, "approval-decline-4"));
    let sent = book.clone();
    cx.host().handle::<NamedSubmit>(move |call| {
        assert_eq!(call.target, approvals::PROGRAM, "the op ran once");
        sent.record(&call.body);
        Ok(view::testing::applied(Vec::new()))
    });
    press(&mut cx, "approval-approve-4");
    assert!(cx.has_text("3 approved"), "{:?}", cx.texts());
}

fn in_doubt(until: u64) -> Bulked {
    let frame = [1; 32];
    Bulked::InDoubt { frame, until }
}

fn applied() -> Located {
    let receipt = Receipt {
        program: approvals::PROGRAM.into(),
        outcome: Outcome::Applied { output: Vec::new() },
        events: Vec::new(),
        nested: Vec::new(),
    };
    Located {
        tx: Tx {
            receipt: Some(receipt),
            ..Tx::default()
        },
        ..Located::default()
    }
}

fn tip(height: u64) -> Head {
    Head {
        height,
        ..Head::default()
    }
}

#[test]
fn one_in_doubt_is_being_sent_until_a_block_tells_and_the_next_waits_for_it() {
    let book = three();
    let mut cx = wide(&book);
    let heads = cx.host().stream::<ChainHeads>();
    let _wrote = cx.host().stream::<NamedChanges>();
    cx.host().handle::<ChainTx>(|_| Ok(None));
    let sent = book.clone();
    cx.host().handle::<OpBulk>(move |steps| {
        Ok(match steps.last() == Some(&ran(3)) {
            true => in_doubt(9),
            false => sent.run(steps),
        })
    });
    press(&mut cx, "approval-alike-3");
    press(&mut cx, "approval-approve-all");
    let texts = cx.texts();
    assert!(shows(&cx, "approval-sending-3"), "{texts:?}");
    assert!(shows(&cx, "approval-next-4"), "{texts:?}");
    assert_eq!(cx.host().requests::<OpBulk>().len(), 1);
    book.close(3, Answered::Ran);
    cx.host().handle::<ChainTx>(|_| Ok(Some(applied())));
    heads.send(tip(10));
    cx.run_until_parked();
    assert!(cx.has_text("3 approved"), "{:?}", cx.texts());
}

#[test]
fn one_no_block_took_is_offered_again() {
    let book = three();
    let mut cx = wide(&book);
    let heads = cx.host().stream::<ChainHeads>();
    let _wrote = cx.host().stream::<NamedChanges>();
    cx.host().handle::<ChainTx>(|_| Ok(None));
    cx.host().handle::<OpBulk>(|_| Ok(in_doubt(9)));
    press(&mut cx, "approval-tick-5");
    press(&mut cx, "approval-approve-all");
    assert!(!shows(&cx, "approval-approve-5"), "a block may carry it");
    heads.send(tip(10));
    cx.run_until_parked();
    assert!(cx.has_text("1 refused"), "{:?}", cx.texts());
    let sent = book.clone();
    cx.host().handle::<OpBulk>(move |steps| Ok(sent.run(steps)));
    press(&mut cx, "approval-approve-5");
    assert!(cx.has_text("1 approved"), "{:?}", cx.texts());
}

#[test]
fn the_rest_of_a_batch_is_not_sent_by_the_account_signed_in_since() {
    let book = three();
    let mut cx = wide(&book);
    cx.host().never::<OpBulk>();
    press(&mut cx, "approval-alike-3");
    press(&mut cx, "approval-approve-all");
    sign_in(&cx, super::EDDY);
    cx.run_until_parked();
    let sent = book.clone();
    cx.host().handle::<OpBulk>(move |steps| Ok(sent.run(steps)));
    cx.host().answer_held::<OpBulk>();
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<OpBulk>().len(), 1);
    assert!(!shows(&cx, "approval-gathered"), "{:?}", cx.texts());
}

#[test]
fn one_whose_answer_is_lost_is_neither_refused_nor_offered_again_there() {
    let mut cx = wide(&three());
    cx.host().handle::<OpBulk>(|_| Ok(in_doubt(0)));
    press(&mut cx, "approval-tick-5");
    press(&mut cx, "approval-approve-all");
    assert!(cx.has_text("1 not known yet"), "{:?}", cx.texts());
    assert!(!shows(&cx, "approval-approve-5"));
}

#[test]
fn signing_out_leaves_nothing_ticked() {
    let mut cx = wide(&three());
    press(&mut cx, "approval-tick-5");
    cx.host()
        .stream::<HostSession>()
        .send(view::methods::Session::default());
    cx.run_until_parked();
    assert!(!shows(&cx, "approval-approve-all"), "{:?}", cx.texts());
}
