//! The day's close over a fake host that keeps tasks and requests: what its line says, what a
//! press of it opens, how each section ends when it is answered, empty or refused, and that the
//! card is read only while it is open.
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use approvals::{Approval, State, Target};
use task::{Stamp, Status, TaskRow, Wait, WaitState};
use view::methods::{ChainStatus, HostRoute, HostVisible, LinkOpen, NodeStatus};
use view::prelude::Query as Asked;
use view::testing::TestAppContext;
use view::wire::Node as Drawn;

use super::{Openings, READER, Tree, network_running, now_running, opened, seated, shared};

const DAY: u64 = 86_400_000;
const NOON: u64 = 100 * DAY + DAY / 2;
const TECH: u64 = 21;
const HONK: u64 = 96;
const EDDY: u64 = 18;
const BOTH: &[&str] = &[task::PROGRAM, approvals::PROGRAM];

#[derive(Clone, Default)]
struct Book {
    now: Rc<Cell<u64>>,
    tasks: Rc<RefCell<Vec<TaskRow>>>,
    waits: Rc<RefCell<Vec<(u32, Wait)>>>,
    requests: Rc<RefCell<Vec<Approval>>>,
    asked: Rc<RefCell<Vec<task::Query>>>,
    refuses: Rc<RefCell<Option<&'static str>>>,
}

fn at(time: u64) -> Stamp {
    Stamp {
        by: TECH,
        height: time / 1000,
        time,
    }
}

fn row(id: u32, title: &str, status: Status, moved: u64) -> TaskRow {
    TaskRow {
        id,
        title: title.into(),
        status,
        owner: Some(TECH),
        requester: Some(READER),
        now: "Going on".into(),
        created: at(0),
        updated: at(moved),
        finished: status.is_finished().then(|| at(moved)),
        steps: 2,
    }
}

fn request(n: u64, why: &str) -> Approval {
    Approval {
        n,
        asker: TECH,
        target: Target::Op {
            program: "files".into(),
            payload: vec![1],
        },
        why: why.into(),
        signers: vec![READER],
        height: 1,
        state: State::Open,
        answers: Vec::new(),
    }
}

fn waits_at(link: &str) -> Wait {
    Wait {
        link: link.into(),
        awaited: Some(READER),
        state: WaitState::Waiting,
        at: at(NOON),
    }
}

fn paged<T>(items: Vec<T>) -> task::PageResponse<T> {
    task::PageResponse {
        height: 1,
        items,
        next: None,
    }
}

impl Book {
    fn with(tasks: Vec<TaskRow>, requests: Vec<Approval>) -> Self {
        Self {
            now: Rc::new(Cell::new(NOON)),
            tasks: Rc::new(RefCell::new(tasks)),
            requests: Rc::new(RefCell::new(requests)),
            ..Self::default()
        }
    }

    fn awaits(&self, task: u32, link: &str) {
        self.waits.borrow_mut().push((task, waits_at(link)));
    }

    fn picked(&self, holds: impl Fn(&TaskRow) -> bool) -> task::PageResponse<TaskRow> {
        let tasks = self.tasks.borrow();
        paged(tasks.iter().filter(|task| holds(task)).cloned().collect())
    }

    fn answer(&self, query: task::Query) -> Result<task::Reply, view::prelude::Error> {
        self.asked.borrow_mut().push(query.clone());
        let refused = *self.refuses.borrow();
        let is_refused = matches!(
            (&query, refused),
            (task::Query::Finished { .. }, Some("finished"))
                | (task::Query::AwaitedBy { .. }, Some("waiting"))
                | (task::Query::Involved { .. }, Some("carrying"))
        );
        if is_refused {
            return Err(view::prelude::Error::new(
                "unavailable",
                "The node is behind.",
            ));
        }
        Ok(match query {
            task::Query::Finished { since, .. } => task::Reply::Tasks(self.picked(|task| {
                (task.finished.as_ref()).is_some_and(|finished| finished.time >= since)
            })),
            task::Query::Involved { .. } => {
                task::Reply::Tasks(self.picked(|task| !task.status.is_finished()))
            }
            task::Query::AwaitedBy { .. } => {
                let waits = self.waits.borrow();
                let held = |task: &TaskRow| waits.iter().any(|(id, _)| *id == task.id);
                task::Reply::Tasks(self.picked(held))
            }
            task::Query::Waits { tasks, .. } => {
                let waits = self.waits.borrow();
                let asked = waits.iter().filter(|(id, _)| tasks.contains(id));
                task::Reply::Waits(paged(asked.cloned().collect()))
            }
            other => panic!("the day's close asked task {other:?}"),
        })
    }

    fn asked_what_carries(&self) -> usize {
        let asked = self.asked.borrow();
        let involved = |query: &&task::Query| matches!(query, task::Query::Involved { .. });
        asked.iter().filter(involved).count()
    }
}

fn person(number: u64, name: &str) -> identity::Account {
    let control = match number {
        TECH | HONK => identity::Control::Program {
            manager: EDDY,
            category: identity::Category::Agent,
            script: None,
            life: identity::Life::Active { keys: Vec::new() },
        },
        _ => identity::Control::User { keys: Vec::new() },
    };
    identity::Account {
        number,
        card: identity::Card {
            name: name.into(),
            avatar: None,
            bio: None,
            updated_at: 0,
        },
        control,
    }
}

fn day_host(cx: &TestAppContext, book: &Book) {
    shared(cx, &Rc::new(Tree::default()));
    network_running(cx, BOTH);
    cx.host().never::<Asked<attribution::Attribution>>();
    let now = book.now.clone();
    cx.host().handle::<ChainStatus>(move |()| {
        Ok(NodeStatus {
            time: now.get(),
            ..NodeStatus::default()
        })
    });
    cx.host()
        .handle::<Asked<identity::Identity>>(|query| match query {
            identity::Query::Get { number } => {
                let name = match number {
                    TECH => "tech",
                    HONK => "honk",
                    _ => "eddy",
                };
                Ok(identity::Reply::Account(Some(person(number, name))))
            }
            other => panic!("the day's close asked identity {other:?}"),
        });
    let tasks = book.clone();
    cx.host()
        .handle::<Asked<task::Task>>(move |query| tasks.answer(query));
    let requests = book.requests.clone();
    cx.host()
        .handle::<Asked<approvals::Approvals>>(move |query| match query {
            approvals::Query::Waiting { signer: READER, .. } => Ok(approvals::Reply::Approvals(
                paged(requests.borrow().clone()),
            )),
            other => panic!("the day's close asked approvals {other:?}"),
        });
}

fn desk_of(cx: &mut TestAppContext, book: &Book) -> Openings {
    day_host(cx, book);
    let openings = seated(cx);
    openings.send(opened(0, "programs", "a", "Roster"));
    cx.run_until_parked();
    openings
}

fn under_a_finger(cx: &mut TestAppContext) {
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
}

fn press_the_line(cx: &mut TestAppContext) {
    cx.simulate_click("desk-day");
    cx.run_until_parked();
}

fn framed(cx: &TestAppContext, request: u64) -> Option<String> {
    match cx.find(&format!("day-request-{request}"))? {
        Drawn::Embed { link, .. } => Some(link.clone()),
        other => panic!("a request is framed, not drawn as {other:?}"),
    }
}

fn links_opened(cx: &TestAppContext) -> usize {
    cx.host().requests::<LinkOpen>().len()
}

fn a_days_work() -> Book {
    Book::with(
        vec![
            row(1, "Sync drops on sleep", Status::Done, NOON - 1_000),
            row(2, "Release build", Status::Done, NOON - 2_000),
            row(3, "Tried and dropped", Status::Cancelled, NOON - 3_000),
            row(4, "Yesterday's fix", Status::Done, NOON - DAY),
            row(5, "Older work", Status::Active, NOON - 9_000),
            row(6, "Android pairing", Status::Active, NOON - 4_000),
        ],
        vec![
            request(7, "Ship the new chat"),
            request(8, "Let tech write a file"),
        ],
    )
}

#[test]
fn the_line_says_what_finished_today_and_how_much_waits_and_opens_only_when_pressed() {
    let mut cx = TestAppContext::new();
    let book = a_days_work();
    desk_of(&mut cx, &book);
    assert!(
        cx.has_text("2 finished · 2 waiting for you"),
        "a cancelled task and yesterday's are left out: {:?}",
        cx.texts()
    );
    assert!(cx.find("day-card").is_none());
    assert_eq!(
        book.asked_what_carries(),
        0,
        "what agents carry on with is read only for an open card"
    );
    cx.host().stream::<HostVisible>().send(true);
    cx.run_until_parked();
    assert!(
        cx.find("day-card").is_none(),
        "coming back to the window opens nothing"
    );

    press_the_line(&mut cx);
    assert!(cx.find("day-card").is_some());
    for text in [
        "Finished today",
        "Sync drops on sleep",
        "Release build",
        "Waiting for you",
        "Ship the new chat",
        "tech · Approval",
        "In progress",
        "tech",
        "Android pairing",
        "1 more",
    ] {
        assert!(cx.has_text(text), "{text}: {:?}", cx.texts());
    }
    for text in ["Tried and dropped", "Yesterday's fix", "Older work"] {
        assert!(!cx.has_text(text), "{text}: {:?}", cx.texts());
    }
}

#[test]
fn a_request_is_answered_in_approvals_own_view_and_the_next_opens_once_it_is() {
    let mut cx = TestAppContext::new();
    let book = a_days_work();
    desk_of(&mut cx, &book);
    let node = cx.host().stand::<approvals::Approvals>();
    press_the_line(&mut cx);
    let first = framed(&cx, 7).expect("the first request is framed whole");
    assert!(
        first.ends_with("/@ducktape-industries/approvals/7"),
        "{first}"
    );
    assert_eq!(framed(&cx, 8), None, "the next waits folded");

    book.requests.borrow_mut().remove(0);
    node.moved();
    cx.run_until_parked();
    assert_eq!(framed(&cx, 7), None);
    assert!(framed(&cx, 8).is_some(), "{:?}", cx.texts());
    cx.simulate_click("day-request-8-unfold");
    cx.run_until_parked();
    assert_eq!(framed(&cx, 8), None, "a folded one stays folded");

    book.requests.borrow_mut().clear();
    node.moved();
    cx.run_until_parked();
    assert!(cx.has_text("No replies or approvals needed."));
    assert!(cx.has_text("2 finished · no replies or approvals needed"));
}

#[test]
fn a_task_waiting_on_the_reader_opens_where_the_answer_is_owed_and_none_shows_twice() {
    let mut cx = TestAppContext::new();
    let book = Book::with(
        vec![
            row(1, "Pick the duck", Status::Waiting, NOON),
            row(2, "Deploy forge", Status::Waiting, NOON),
        ],
        vec![request(7, "Deploy forge")],
    );
    let page = "duck://testnet-0a1b2c3d/@ducktape-industries/pages/1923000001";
    book.awaits(1, page);
    book.awaits(
        2,
        "duck://testnet-0a1b2c3d/@ducktape-industries/approvals/7",
    );
    desk_of(&mut cx, &book);
    assert!(cx.has_text("2 waiting for you"), "{:?}", cx.texts());
    press_the_line(&mut cx);
    assert!(cx.has_text("tech · Reply"));
    assert!(cx.find("day-reply-1").is_some());
    assert!(
        cx.find("day-reply-2").is_none(),
        "its wait is the request already listed"
    );
    cx.simulate_click("day-reply-1");
    cx.run_until_parked();
    let opened = cx.host().requests::<LinkOpen>();
    assert_eq!(opened.last().map(|open| open.as_str()), Some(page));
    assert!(cx.find("day-card").is_none(), "going there closes the card");
}

#[test]
fn a_long_day_shows_three_and_the_rest_at_a_press() {
    let mut cx = TestAppContext::new();
    let done = (1..=5).map(|id| row(id, &format!("Task {id}"), Status::Done, NOON));
    let book = Book::with(done.collect(), Vec::new());
    desk_of(&mut cx, &book);
    press_the_line(&mut cx);
    assert!(cx.has_text("Task 3"));
    assert!(!cx.has_text("Task 4"));
    cx.simulate_click("day-done-more");
    cx.run_until_parked();
    assert!(cx.has_text("Task 5"), "{:?}", cx.texts());
    assert!(cx.find("day-done-more").is_none());
    assert!(
        !cx.has_text("In progress"),
        "a section with nothing in it is left out"
    );
}

#[test]
fn calling_it_a_day_escape_and_a_press_outside_each_close_the_card_and_open_nothing() {
    let mut cx = TestAppContext::new();
    let book = a_days_work();
    desk_of(&mut cx, &book);
    let before = links_opened(&cx);
    press_the_line(&mut cx);
    cx.simulate_click("day-ends");
    cx.run_until_parked();
    assert!(cx.find("day-card").is_none());
    assert!(cx.has_text("Before you go"), "the line stays");
    assert!(cx.find("nod-1").is_some(), "the duck on it nods");

    press_the_line(&mut cx);
    let read = book.asked_what_carries();
    cx.simulate_dismiss("sidebar-menu-overlay");
    cx.run_until_parked();
    assert!(cx.find("day-card").is_none());
    cx.host().stand::<task::Task>().moved();
    cx.run_until_parked();
    assert_eq!(
        book.asked_what_carries(),
        read,
        "a closed card's read is let go"
    );
    assert!(cx.find("nod-2").is_none(), "only calling the day nods");
    assert_eq!(links_opened(&cx), before);
}

#[test]
fn a_refused_read_never_says_nothing_waits_and_is_asked_again_at_a_press() {
    let mut cx = TestAppContext::new();
    let book = a_days_work();
    book.refuses.replace(Some("waiting"));
    desk_of(&mut cx, &book);
    assert!(cx.has_text("2 finished"), "{:?}", cx.texts());
    press_the_line(&mut cx);
    assert!(cx.has_text("The node is behind."), "{:?}", cx.texts());
    assert!(!cx.has_text("No replies or approvals needed."));
    book.refuses.replace(None);
    cx.simulate_click("day-waiting-retry");
    cx.run_until_parked();
    assert!(cx.has_text("Ship the new chat"), "{:?}", cx.texts());

    book.refuses.replace(Some("carrying"));
    cx.simulate_click("day-ends");
    cx.run_until_parked();
    press_the_line(&mut cx);
    assert!(cx.has_text("The node is behind."), "{:?}", cx.texts());
    book.refuses.replace(None);
    cx.simulate_click("day-carrying-retry");
    cx.run_until_parked();
    assert!(cx.has_text("Android pairing"), "{:?}", cx.texts());
}

#[test]
fn a_read_refused_over_an_earlier_answer_keeps_its_rows_and_no_longer_counts_them() {
    let mut cx = TestAppContext::new();
    let book = Book::with(vec![row(1, "Pick the duck", Status::Waiting, NOON)], vec![]);
    desk_of(&mut cx, &book);
    assert!(cx.has_text("No replies or approvals needed"));
    let node = cx.host().stand::<task::Task>();
    book.refuses.replace(Some("waiting"));
    node.moved();
    cx.run_until_parked();
    assert!(!cx.has_text("No replies or approvals needed"));
    assert!(cx.has_text("Before you go"), "the line stays to press");
    press_the_line(&mut cx);
    assert!(cx.has_text("The node is behind."), "{:?}", cx.texts());
    assert!(!cx.has_text("No replies or approvals needed."));

    let page = "duck://testnet-0a1b2c3d/@ducktape-industries/pages/1923000001";
    book.awaits(1, page);
    book.refuses.replace(None);
    cx.simulate_click("day-waiting-retry");
    cx.run_until_parked();
    assert!(cx.has_text("1 waiting for you"), "{:?}", cx.texts());
    book.refuses.replace(Some("waiting"));
    node.moved();
    cx.run_until_parked();
    assert!(!cx.has_text("1 waiting for you"), "{:?}", cx.texts());
    assert!(cx.find("day-reply-1").is_some());
    assert!(cx.has_text("The node is behind."));
}

#[test]
fn yesterdays_work_never_stands_as_todays_once_the_read_is_refused() {
    let mut cx = TestAppContext::new();
    let book = a_days_work();
    desk_of(&mut cx, &book);
    press_the_line(&mut cx);
    assert!(cx.has_text("2 finished · 2 waiting for you"));
    book.now.set(NOON + DAY);
    book.refuses.replace(Some("finished"));
    cx.host().stream::<HostVisible>().send(true);
    cx.run_until_parked();
    assert!(cx.has_text("2 waiting for you"), "{:?}", cx.texts());
    assert!(!cx.has_text("Sync drops on sleep"), "{:?}", cx.texts());
    assert!(cx.has_text("The node is behind."));
    book.refuses.replace(None);
    let morning = row(9, "Morning fix", Status::Done, NOON + DAY - 1_000);
    book.tasks.borrow_mut().push(morning);
    cx.simulate_click("day-today-retry");
    cx.run_until_parked();
    assert!(cx.has_text("Morning fix"), "{:?}", cx.texts());
    assert!(!cx.has_text("Sync drops on sleep"), "{:?}", cx.texts());
    assert!(cx.has_text("1 finished · 2 waiting for you"));

    book.refuses.replace(Some("carrying"));
    cx.host().stand::<task::Task>().moved();
    cx.run_until_parked();
    assert!(cx.has_text("Android pairing"), "{:?}", cx.texts());
    assert!(cx.has_text("The node is behind."));
}

#[test]
fn a_network_without_tasks_or_approvals_leaves_their_part_out() {
    let mut cx = TestAppContext::new();
    let book = a_days_work();
    desk_of(&mut cx, &book);
    now_running(&mut cx, &[approvals::PROGRAM]);
    assert!(cx.has_text("2 waiting for you"), "{:?}", cx.texts());
    press_the_line(&mut cx);
    assert!(!cx.has_text("Finished today"));
    assert!(!cx.has_text("In progress"));
    assert!(cx.has_text("Ship the new chat"));
    now_running(&mut cx, &[]);
    assert!(cx.find("day-card").is_none(), "{:?}", cx.texts());
    assert!(cx.find("desk-day").is_none(), "{:?}", cx.texts());
}

#[test]
fn a_reader_who_leaves_takes_the_days_close_along() {
    use view::methods::{HostSession, Session};
    let mut cx = TestAppContext::new();
    let book = a_days_work();
    desk_of(&mut cx, &book);
    press_the_line(&mut cx);
    cx.host().stream::<HostSession>().send(Session {
        chain_id: "testnet#0a1b2c3d".into(),
        account: None,
        connected: true,
        ..Session::default()
    });
    cx.run_until_parked();
    assert!(cx.find("day-card").is_none());
    assert!(cx.find("desk-day").is_none(), "{:?}", cx.texts());
}

#[test]
fn the_line_stands_under_a_desk_that_is_empty_or_folded() {
    let mut cx = TestAppContext::new();
    let book = a_days_work();
    day_host(&cx, &book);
    let openings = seated(&mut cx);
    cx.run_until_parked();
    assert!(cx.find("sidebar-desk-group").is_none());
    assert!(cx.find("desk-day").is_some(), "{:?}", cx.texts());
    openings.send(opened(0, "programs", "a", "Roster"));
    cx.run_until_parked();
    cx.simulate_click("desk-fold");
    cx.run_until_parked();
    assert!(cx.find("desk-day").is_some(), "{:?}", cx.texts());
    press_the_line(&mut cx);
    assert!(cx.find("day-card").is_some());
}

#[test]
fn the_line_takes_nothing_from_the_height_desk_was_dragged_to() {
    let mut cx = TestAppContext::new();
    let book = a_days_work();
    desk_of(&mut cx, &book);
    let desk = format!(
        "{:?}",
        cx.find("sidebar-desk-group").expect("Desk is drawn")
    );
    assert!(desk.contains("desk-head") & !desk.contains("desk-day"));
    cx.simulate_bounds("sidebar-desk-drawn", (0., 0.), (300., 300.));
    cx.simulate_bounds("sidebar-desk-head-drawn", (0., 8.), (300., 28.));
    cx.simulate_bounds("desk-day-drawn", (0., 308.), (300., 52.));
    cx.simulate_bounds("sidebar-modes-drawn", (0., 360.), (300., 40.));
    cx.simulate_drag("sidebar-desk-edge", 0., -1000.);
    let row = f32::from(view::design::POINTER.row.to_pixels(cx.rem_size()));
    assert_eq!(
        cx.style("sidebar-desk-group").size.height,
        Some(view::px(36. + row).into()),
        "Desk's own head and one row, as with no line"
    );
}

#[test]
fn under_a_finger_the_line_stands_on_desk_alone_and_opens_the_card_on_a_sheet() {
    let mut cx = TestAppContext::new();
    let book = a_days_work();
    desk_of(&mut cx, &book);
    under_a_finger(&mut cx);
    let before = links_opened(&cx);
    press_the_line(&mut cx);
    match cx.find("day-card") {
        Some(Drawn::Sheet { label, .. }) => assert_eq!(label.as_deref(), Some("Before you go")),
        other => panic!("under a finger the card is a sheet, not {other:?}"),
    }
    for part in ["Finished today", "Waiting for you", "In progress"] {
        assert!(cx.has_text(part), "{part}: {:?}", cx.texts());
    }
    assert!(framed(&cx, 7).is_some(), "a request is answered on it too");
    cx.simulate_click("day-ends");
    cx.run_until_parked();
    assert!(cx.find("day-card").is_none());
    assert!(cx.find("nod-1").is_some(), "{:?}", cx.texts());

    press_the_line(&mut cx);
    cx.simulate_back();
    cx.run_until_parked();
    assert!(cx.find("day-card").is_none(), "Back closes it");
    press_the_line(&mut cx);
    cx.simulate_dismiss("day-card");
    cx.run_until_parked();
    assert!(cx.find("day-card").is_none(), "and so does the scrim");
    assert_eq!(links_opened(&cx), before);

    press_the_line(&mut cx);
    cx.host().stream::<HostRoute>().send("workspace".to_owned());
    cx.run_until_parked();
    assert!(cx.find("day-card").is_none(), "another place closes it");
    assert!(cx.find("desk-day").is_none(), "the line is Desk's");
    cx.host().stream::<HostRoute>().send("desk".to_owned());
    cx.run_until_parked();
    assert!(cx.find("desk-day").is_some(), "{:?}", cx.texts());
    assert!(cx.find("day-card").is_none());
}

#[test]
fn under_a_finger_a_desk_with_nothing_on_it_keeps_the_line() {
    let mut cx = TestAppContext::new();
    let book = a_days_work();
    day_host(&cx, &book);
    seated(&mut cx);
    under_a_finger(&mut cx);
    assert!(cx.has_text("Nothing on Desk yet"), "{:?}", cx.texts());
    assert!(cx.find("desk-day").is_some(), "{:?}", cx.texts());
}

#[test]
fn a_line_shown_again_does_not_nod_again() {
    let mut cx = TestAppContext::new();
    let book = a_days_work();
    desk_of(&mut cx, &book);
    press_the_line(&mut cx);
    cx.simulate_click("day-ends");
    cx.run_until_parked();
    assert!(cx.find("nod-1").is_some());
    now_running(&mut cx, &[]);
    assert!(cx.find("desk-day").is_none());
    now_running(&mut cx, BOTH);
    assert!(cx.find("desk-day").is_some(), "{:?}", cx.texts());
    assert!(cx.find("nod-1").is_none());
}
