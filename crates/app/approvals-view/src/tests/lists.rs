//! The reader's lists against a fake host: what waits and what they answered, a row opening its
//! request and Back returning, a link's card alone, and the lists read again as approvals moves.
use std::cell::RefCell;
use std::cmp::Reverse;
use std::rc::Rc;

use approvals::{Answer, Answered, AnsweredRequest, Approval, Query, Reply, State, Target};
use view::methods::{Changes, HostRoute};
use view::prelude::{Query as Asked, Submit};
use view::testing::TestAppContext;

use super::{ASKER, ORTHORY, answer, answering, answers_of, archive, page, sign_in};

const EDDY: u64 = 18;

#[derive(Clone, Default)]
struct Book(Rc<RefCell<Vec<Approval>>>);

impl Book {
    fn of(requests: Vec<Approval>) -> Book {
        Book(Rc::new(RefCell::new(requests)))
    }

    fn ask(&self, request: Approval) {
        self.0.borrow_mut().push(request);
    }

    fn ran(&self, n: u64, height: u64) {
        let mut requests = self.0.borrow_mut();
        let request = requests.iter_mut().find(|it| it.n == n);
        let request = request.expect("a request the book holds");
        request.state = State::Closed;
        request.answers.push(by_orthory(height, Answered::Ran));
    }

    fn answer(&self, query: Query) -> Result<Reply, view::prelude::Error> {
        let requests = self.0.borrow();
        let named = match &query {
            Query::Waiting { signer, .. } => {
                return Ok(Reply::Approvals(page(waiting_for(&requests, *signer))));
            }
            Query::History { signer, .. } => {
                return Ok(Reply::History(page(answered_by(&requests, *signer))));
            }
            Query::Approval { n } => Some(*n),
            Query::LinkPreview { path, .. } => number(path),
            Query::LinkStatus { path } => number(path),
            Query::LinkActions { path, .. } => number(path),
            other => panic!("unexpected approvals query: {other:?}"),
        };
        let held = requests.iter().find(|it| Some(it.n) == named);
        let held = held.expect("a request the book holds").clone();
        answer(&Rc::new(RefCell::new(held)), query)
    }
}

fn number(path: &[String]) -> Option<u64> {
    path.first().and_then(|n| n.parse().ok())
}

fn waiting_for(requests: &[Approval], signer: u64) -> Vec<Approval> {
    let mut waiting = Vec::new();
    for request in requests {
        let open = request.state == State::Open;
        let waits = open && request.signers.contains(&signer);
        if waits {
            waiting.push(request.clone());
        }
    }
    waiting
}

fn answered_by(requests: &[Approval], signer: u64) -> Vec<AnsweredRequest> {
    let mut rows = Vec::new();
    for request in requests {
        rows.extend(answers_of(request, signer));
    }
    rows.sort_by_key(|row| (Reverse(row.height), Reverse(row.n)));
    rows
}

fn asked(n: u64, why: &str, signer: u64, answers: Vec<Answer>) -> Approval {
    let state = match answers.is_empty() {
        true => State::Open,
        false => State::Closed,
    };
    Approval {
        n,
        asker: ASKER,
        target: Target::Op {
            program: ::chat::PROGRAM.into(),
            payload: archive(),
        },
        why: why.into(),
        signers: vec![signer],
        height: 1,
        state,
        answers,
    }
}

fn by_orthory(height: u64, answered: Answered) -> Answer {
    Answer {
        by: ORTHORY,
        height,
        answered,
    }
}

fn book() -> Book {
    let declined = by_orthory(1204, Answered::Declined);
    let sent = by_orthory(900, Answered::Sent);
    let applied = by_orthory(950, Answered::Applied { height: 950 });
    let eddy_ran = Answer {
        by: EDDY,
        height: 1300,
        answered: Answered::Ran,
    };
    Book::of(vec![
        asked(1, "Raise the upload limit", ORTHORY, vec![sent, applied]),
        asked(2, "Pin the launch notes", ORTHORY, vec![declined]),
        asked(3, "Archive the old build room", ORTHORY, Vec::new()),
        asked(4, "Open the door to residents", EDDY, Vec::new()),
        asked(5, "Rename the release room", ORTHORY, Vec::new()),
        asked(6, "Close the old door", EDDY, vec![eddy_ran]),
    ])
}

fn alone(book: &Book) -> TestAppContext {
    let read = book.clone();
    let mut cx = answering(move |query| read.answer(query));
    cx.open::<crate::Requests>();
    sign_in(&cx, ORTHORY);
    cx.run_until_parked();
    cx
}

fn shows(cx: &TestAppContext, key: &str) -> bool {
    cx.find(key).is_some()
}

#[test]
fn opened_alone_it_lists_the_requests_that_wait_for_the_reader() {
    let cx = alone(&book());
    assert!(shows(&cx, "approval-waiting-3"), "{:?}", cx.texts());
    assert!(shows(&cx, "approval-waiting-5"));
    assert!(!shows(&cx, "approval-waiting-4"));
    assert!(!shows(&cx, "approval-waiting-2"));
    assert!(cx.has_text("Archive the old build room"));
    assert!(cx.has_text("Asked by account 21"));
    assert!(!shows(&cx, "approval"));
}

#[test]
fn history_lists_the_readers_own_answers_newest_first_with_what_each_was() {
    let mut cx = alone(&book());
    cx.simulate_click("approval-tab-history");
    cx.run_until_parked();
    let texts = cx.texts();
    let at = |text: &str| texts.iter().position(|shown| shown == text);
    let newest = at("Pin the launch notes");
    let older = at("Raise the upload limit");
    assert!(newest.is_some(), "{texts:?}");
    assert!(newest < older, "{texts:?}");
    assert!(shows(&cx, "approval-answered-2-at-1204"));
    assert!(shows(&cx, "approval-answered-1-at-950"));
    assert!(shows(&cx, "approval-answered-1-at-900"));
    assert!(!shows(&cx, "approval-answered-6-at-1300"));
    assert!(!shows(&cx, "approval-waiting-3"));
    assert!(cx.has_text("Declined"));
    assert!(cx.has_text("Applied"));
    assert!(cx.has_text("Sent"));
    assert!(cx.has_text("Asked by account 21 · block 1,204"));
}

#[test]
fn a_row_opens_its_request_and_back_returns_to_the_list_it_came_from() {
    let mut cx = alone(&book());
    cx.simulate_click("approval-tab-history");
    cx.run_until_parked();
    cx.simulate_click("approval-answered-2-at-1204");
    cx.run_until_parked();
    assert!(shows(&cx, "approval"), "{:?}", cx.texts());
    assert!(shows(&cx, "approval-page-back"));
    assert!(!shows(&cx, "approval-tabs"));
    assert!(cx.has_text("Pin the launch notes"));
    cx.simulate_click("approval-page-back");
    cx.run_until_parked();
    assert!(!shows(&cx, "approval"));
    assert!(shows(&cx, "approval-answered-2-at-1204"));
}

#[test]
fn the_phones_back_leaves_a_picked_request_and_the_lists_have_nowhere_back() {
    let mut cx = alone(&book());
    cx.simulate_touch(true);
    cx.run_until_parked();
    assert_eq!(cx.back_handler(), None);
    cx.simulate_click("approval-waiting-3");
    cx.run_until_parked();
    assert!(shows(&cx, "approval-verb-0"), "{:?}", cx.texts());
    cx.simulate_back();
    cx.run_until_parked();
    assert!(shows(&cx, "approval-waiting-3"));
    assert_eq!(cx.back_handler(), None);
}

#[test]
fn a_requests_link_shows_its_card_alone_and_reads_no_list() {
    let read = book();
    let mut cx = answering(move |query| read.answer(query));
    cx.open::<crate::Requests>();
    cx.host().stream::<HostRoute>().send("3".into());
    cx.run_until_parked();
    sign_in(&cx, ORTHORY);
    cx.run_until_parked();
    assert!(shows(&cx, "approval-verb-0"), "{:?}", cx.texts());
    assert!(!shows(&cx, "approval-page"));
    assert!(!shows(&cx, "approval-tabs"));
    assert_eq!(cx.back_handler(), None);
    let asked = cx.host().requests::<Asked<approvals::Approvals>>();
    let listed = |query: &Query| matches!(query, Query::Waiting { .. } | Query::History { .. });
    assert!(!asked.iter().any(listed));
}

#[test]
fn a_list_with_nothing_in_it_says_so() {
    let mut cx = alone(&Book::default());
    assert!(cx.has_text("Nothing waits for you"), "{:?}", cx.texts());
    cx.simulate_click("approval-tab-history");
    cx.run_until_parked();
    assert!(cx.has_text("No answers yet"), "{:?}", cx.texts());
}

#[test]
fn a_refused_list_says_why_and_retry_reads_it_again() {
    let book = book();
    let read = book.clone();
    let mut cx = answering(move |query| match query {
        Query::Waiting { .. } => Err(view::host::Error::new(
            "unavailable",
            "approvals is not answering",
        )),
        other => read.answer(other),
    });
    cx.open::<crate::Requests>();
    sign_in(&cx, ORTHORY);
    cx.run_until_parked();
    assert!(cx.has_text("approvals is not answering"));
    assert!(!shows(&cx, "approval-waiting-3"));
    cx.host()
        .handle::<Asked<approvals::Approvals>>(move |query| book.answer(query));
    cx.simulate_click("approval-waiting-retry");
    cx.run_until_parked();
    assert!(shows(&cx, "approval-waiting-3"), "{:?}", cx.texts());
}

#[test]
fn another_account_signing_in_reads_its_own_lists() {
    let mut cx = alone(&book());
    sign_in(&cx, EDDY);
    cx.run_until_parked();
    assert!(shows(&cx, "approval-waiting-4"), "{:?}", cx.texts());
    assert!(!shows(&cx, "approval-waiting-3"));
}

#[test]
fn the_lists_are_read_again_when_approvals_changes() {
    let book = book();
    let mut cx = alone(&book);
    book.ask(asked(7, "Archive the lab room", ORTHORY, Vec::new()));
    let changes = cx.host().stream::<Changes<approvals::Approvals>>();
    changes.send(None);
    cx.run_until_parked();
    assert!(shows(&cx, "approval-waiting-7"), "{:?}", cx.texts());
}

#[test]
fn approving_a_picked_request_moves_it_from_waiting_to_history() {
    let book = book();
    let mut cx = alone(&book);
    cx.host()
        .handle::<Submit<::chat::Chat>>(|_| Ok(view::testing::applied(Vec::new())));
    let ran = book.clone();
    cx.host().handle::<Submit<approvals::Approvals>>(move |op| {
        match op {
            approvals::Op::Ran { n } => ran.ran(n, 40),
            other => panic!("unexpected approvals op: {other:?}"),
        }
        Ok(view::testing::applied(Vec::new()))
    });
    cx.simulate_click("approval-waiting-3");
    cx.run_until_parked();
    cx.simulate_click("approval-verb-0");
    cx.run_until_parked();
    assert!(shows(&cx, "approval-badge"), "{:?}", cx.texts());
    cx.simulate_click("approval-page-back");
    cx.run_until_parked();
    assert!(!shows(&cx, "approval-waiting-3"));
    assert!(shows(&cx, "approval-waiting-5"));
    cx.simulate_click("approval-tab-history");
    cx.run_until_parked();
    assert!(shows(&cx, "approval-answered-3-at-40"));
}

#[test]
fn a_send_still_out_stays_with_its_request_and_no_second_one_starts() {
    let mut cx = alone(&book());
    cx.host().never::<Submit<::chat::Chat>>();
    cx.simulate_click("approval-waiting-3");
    cx.run_until_parked();
    cx.simulate_click("approval-verb-0");
    cx.run_until_parked();
    cx.simulate_click("approval-page-back");
    cx.run_until_parked();
    cx.simulate_click("approval-waiting-5");
    cx.run_until_parked();
    cx.simulate_click("approval-verb-0");
    cx.run_until_parked();
    cx.simulate_click("approval-page-back");
    cx.run_until_parked();
    cx.simulate_click("approval-waiting-3");
    cx.run_until_parked();
    let busy = cx.interactivity("approval-verb-0").on_click.is_none();
    assert!(busy, "the verb sent for request 3 is still out");
    assert_eq!(cx.host().requests::<Submit<::chat::Chat>>().len(), 1);
}

#[test]
fn a_picked_request_is_restored_with_its_way_back() {
    let book = book();
    let mut cx = alone(&book);
    cx.simulate_click("approval-waiting-3");
    cx.run_until_parked();
    let snapshot = cx.snapshot().unwrap();
    let mut again = answering(move |query| book.answer(query));
    let restored = again.restore::<crate::Requests>(&snapshot);
    assert!(restored.is_ok());
    sign_in(&again, ORTHORY);
    again.run_until_parked();
    assert!(shows(&again, "approval-page-back"));
    assert!(shows(&again, "approval-verb-0"));
}

#[test]
fn a_picked_request_and_a_linked_one_are_places_of_the_windows_history() {
    use view::methods::{HostNavigate, HostReturn, Navigation};
    let mut cx = alone(&book());
    cx.simulate_touch(true);
    cx.run_until_parked();
    let last = |cx: &TestAppContext| cx.host().requests::<HostNavigate>().pop();
    assert_eq!(last(&cx), None, "the lists are the root, unnamed");
    cx.simulate_click("approval-waiting-3");
    cx.run_until_parked();
    assert_eq!(last(&cx), Some(Navigation::Visit(b"3/picked".to_vec())));
    cx.simulate_back();
    cx.run_until_parked();
    assert_eq!(last(&cx), Some(Navigation::Replace(Vec::new())));
    cx.host().stream::<HostRoute>().send("3".into());
    cx.run_until_parked();
    assert_eq!(last(&cx), Some(Navigation::Visit(b"3".to_vec())));
    cx.host().stream::<HostReturn>().send(b"3/picked".to_vec());
    cx.run_until_parked();
    let picked = Navigation::Replace(b"3/picked".to_vec());
    assert_eq!(last(&cx), Some(picked));
    assert!(shows(&cx, "approval-page-back"));
    assert_eq!(cx.back_handler(), None, "Back from there is the window's");
    cx.simulate_click("approval-page-back");
    cx.run_until_parked();
    assert_eq!(last(&cx), Some(Navigation::Back));
}
