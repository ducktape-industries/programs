//! The list of a network with thousands of tasks: which rows a draw builds, where its reader stands
//! as tasks come and go and a page is read on, and what the arrows walk.
use super::list::comes_in;
use super::making::takes_as;
use super::unseen::{holds_the_keys, is_met, keys};
use super::*;

const LINES: &str = "tasks-lines";
const FIRST: u32 = 2_001;
const PAGED: usize = crate::PAGE as usize;

/// The tasks a network holds, each status newest first.
#[derive(Clone, Default)]
struct Held {
    active: Vec<u32>,
    waiting: Vec<u32>,
}

impl Held {
    fn of(active: u32, waiting: u32) -> Self {
        let after = FIRST + active;
        Self {
            active: (FIRST..after).collect(),
            waiting: (after..after + waiting).collect(),
        }
    }

    fn tasks(&self, status: Status) -> &[u32] {
        match status {
            Status::Active => &self.active,
            Status::Waiting => &self.waiting,
            Status::Todo | Status::Done | Status::Cancelled => &[],
        }
    }

    fn counts(&self) -> Reply {
        let held = [Status::Active, Status::Waiting];
        let counts = held.map(|status| (status, self.tasks(status).len() as u64));
        Reply::Counts(counts.to_vec())
    }

    fn page(&self, status: Status, after: Option<Vec<u8>>) -> Reply {
        let tasks = self.tasks(status);
        let is_last = |after: &Vec<u8>| tasks.iter().position(|id| id.to_be_bytes() == after[..]);
        let from = after.as_ref().and_then(is_last).map_or(0, |at| at + 1);
        let shown = &tasks[from..tasks.len().min(from + PAGED)];
        let goes_on = from + PAGED < tasks.len();
        let row = |id: &u32| row(*id, &format!("task {id}"), status, "", 90 * DAY);
        Reply::Tasks(PageResponse {
            height: 140,
            items: shown.iter().map(row).collect(),
            next: shown
                .last()
                .filter(|_| goes_on)
                .map(|id| id.to_be_bytes().to_vec()),
        })
    }
}

fn answers(cx: &TestAppContext, held: Held) {
    cx.host()
        .handle::<Asked<::task::Task>>(move |query| match query {
            Query::NewestInStatus { status, page } => Ok(held.page(status, page.after)),
            Query::Counts => Ok(held.counts()),
            Query::Task { task } => {
                let task = row(task, &format!("task {task}"), Status::Active, "", 90 * DAY);
                Ok(Reply::Task(Some(task)))
            }
            Query::Waits { .. } => Ok(Reply::Waits(page(Vec::new()))),
            Query::FinishedBetween { .. } => Ok(Reply::FinishedAt(page(Vec::new()))),
            query => answer(query, false),
        });
}

fn listing(held: Held, touch: bool) -> TestAppContext {
    let mut cx = hosted(false);
    answers(&cx, held);
    cx.open::<Tasks>();
    if touch {
        cx.simulate_resize(390., 844.);
    }
    in_session(&mut cx, touch);
    cx
}

fn becomes(cx: &mut TestAppContext, held: Held) {
    answers(cx, held);
    parts::a_block_moved_it(cx);
}

fn drawn(cx: &TestAppContext, section: &str) -> Vec<u32> {
    let named = format!("line-{section}-");
    let lines = cx.node(LINES).children().iter().filter_map(Node::key);
    lines
        .filter_map(|line| line.strip_prefix(&named)?.parse().ok())
        .collect()
}

fn show_more(cx: &mut TestAppContext, listed: usize) {
    let at = listed + 2;
    cx.simulate_range(LINES, at - 10..at + 1);
    cx.simulate_click("more-active");
    cx.run_until_parked();
}

fn with_pages(read: usize, touch: bool) -> TestAppContext {
    let mut cx = listing(Held::of(400, 2), touch);
    (1..read).for_each(|pages| show_more(&mut cx, pages * PAGED));
    cx
}

#[test]
fn folding_hides_show_more_but_keeps_the_pages_already_read() {
    for touch in [false, true] {
        let mut cx = with_pages(3, touch);
        let read = status_reads(&cx, Status::Active);
        cx.simulate_range(LINES, 0..10);
        press(&mut cx, "section-active");
        cx.simulate_range(LINES, 0..10);
        assert!(drawn(&cx, "active").is_empty());
        assert!(cx.find("more-active").is_none());
        assert_eq!(drawn(&cx, "waiting").len(), 2);
        press(&mut cx, "section-active");
        let end = 3 * PAGED;
        cx.simulate_range(LINES, end - 5..end + 3);
        assert!(drawn(&cx, "active").contains(&(FIRST + end as u32 - 1)));
        assert!(cx.find("more-active").is_some());
        assert_eq!(status_reads(&cx, Status::Active), read);
    }
}

#[test]
fn a_task_moving_into_a_fold_moves_the_count_even_through_zero() {
    let mut cx = listing(Held::of(1, 1), false);
    press(&mut cx, "section-waiting");
    press(&mut cx, "section-active");
    becomes(&mut cx, Held::of(2, 0));
    has(&cx, &["2 under way"]);
    assert!(cx.find("section-waiting").is_none());
    assert!(drawn(&cx, "active").is_empty());
    becomes(&mut cx, Held::of(0, 2));
    has(&cx, &["Nothing is under way", "2 waiting"]);
    assert!(drawn(&cx, "waiting").is_empty());
    press(&mut cx, "section-waiting");
    assert_eq!(drawn(&cx, "waiting"), [FIRST, FIRST + 1]);
    assert!(!comes_in(&cx, &format!("task-{FIRST}")));
    becomes(&mut cx, Held::of(1, 1));
    has(&cx, &["1 under way", "1 waiting"]);
    assert!(drawn(&cx, "active").is_empty());
}

#[test]
fn show_more_draws_as_many_rows_however_many_are_listed() {
    for touch in [false, true] {
        let drawn = [4, 16].map(|read| drawn(&with_pages(read, touch), "active").len());
        assert_eq!(drawn[0], drawn[1], "touch {touch}");
        assert!(drawn[1] < 5 * PAGED, "{drawn:?}, touch {touch}");
    }
}

#[test]
fn show_more_reads_on_where_the_reader_stands_and_keeps_the_keyboard() {
    for touch in [false, true] {
        let mut cx = with_pages(3, touch);
        let read = FIRST + 3 * PAGED as u32;
        cx.simulate_focus("more-active");
        show_more(&mut cx, 3 * PAGED);
        assert_eq!(cx.focused().and_then(Node::key), Some("more-active"));
        let drawn = drawn(&cx, "active");
        let both = [read - 1, read].map(|task| drawn.contains(&task));
        assert_eq!(both, [true, true], "{drawn:?}, touch {touch}");
        assert!(!comes_in(&cx, &format!("task-{read}")), "it is read on");
    }
}

#[test]
fn a_task_that_comes_or_goes_elsewhere_moves_no_row_on_screen() {
    for touch in [false, true] {
        let mut cx = with_pages(5, touch);
        cx.simulate_range(LINES, 40..60);
        let before = drawn(&cx, "active");
        let shown = [FIRST + 2, FIRST + 45].map(|task| before.contains(&task));
        assert_eq!(shown, [false, true], "{before:?}, touch {touch}");
        let mut held = Held::of(400, 2);
        held.active.remove(2);
        held.active.splice(0..0, [3_001, 3_002]);
        becomes(&mut cx, held);
        assert_eq!(drawn(&cx, "active"), before, "touch {touch}");
    }
}

#[test]
fn back_from_a_task_on_a_phone_returns_to_where_the_list_was_left() {
    let mut cx = with_pages(5, true);
    cx.simulate_range(LINES, 40..60);
    cx.simulate_click(&format!("task-{}", FIRST + 45));
    cx.run_until_parked();
    assert!(cx.find(LINES).is_none(), "{:?}", cx.texts());
    cx.simulate_click("task-page-back");
    cx.run_until_parked();
    let drawn = drawn(&cx, "active");
    let shown = [FIRST + 2, FIRST + 45].map(|task| drawn.contains(&task));
    assert_eq!(shown, [false, true], "{drawn:?}");
}

#[test]
fn the_arrows_go_on_into_the_next_section_and_home_and_end_draw_no_row_between() {
    for touch in [false, true] {
        let mut cx = listing(Held::of(PAGED as u32, 2), touch);
        let first = FIRST + PAGED as u32;
        cx.simulate_focus("tasks-list");
        keys(&mut cx, "tasks-list", &["down"; PAGED]);
        assert!(is_met(&cx, "section-waiting"));
        keys(&mut cx, "tasks-list", &["down"]);
        assert!(is_met(&cx, &format!("task-{first}")), "touch {touch}");
        assert_eq!(holds_the_keys(&cx), Some("tasks-list"));

        let mut cx = with_pages(16, touch);
        cx.simulate_focus("tasks-list");
        let middle = FIRST + 8 * PAGED as u32;
        for (to, met) in [
            ("end", "section-cancelled"),
            ("home", "section-active"),
            ("end", "section-cancelled"),
        ] {
            keys(&mut cx, "tasks-list", &[to]);
            assert!(is_met(&cx, met), "{to}, touch {touch}");
            let drawn = drawn(&cx, "active");
            assert!(!drawn.contains(&middle), "{to}, touch {touch}: {drawn:?}");
        }
    }
}

#[test]
fn a_task_two_sections_hold_until_one_is_read_again_stands_in_both() {
    let mut cx = listing(Held::of(3, 2), false);
    let mut held = Held::of(3, 2);
    held.waiting.insert(0, FIRST);
    becomes(&mut cx, held);
    assert!(drawn(&cx, "active").contains(&FIRST));
    assert!(drawn(&cx, "waiting").contains(&FIRST));
}

fn listed_to_a_person(held: Held) -> TestAppContext {
    let mut cx = listing(held, false);
    cx.simulate_resize(1600., 900.);
    cx.host().stream::<HostSession>().send(Session {
        chain_id: "example#0a1b2c3d".into(),
        account: Some(15),
        ..Session::default()
    });
    cx.run_until_parked();
    cx
}

fn make_by_enter(cx: &mut TestAppContext, made: u32) {
    takes_as(cx, made);
    press(cx, "tasks-new");
    cx.simulate_input("task-new-title", "Book the ferry");
    cx.simulate_submit("task-new-title");
    cx.run_until_parked();
    let mut held = Held::of(3, 1);
    held.active.insert(1, made);
    becomes(cx, held);
}

#[test]
fn a_new_task_in_a_fold_leaves_the_keys_on_its_head() {
    let mut cx = listed_to_a_person(Held::of(3, 1));
    press(&mut cx, "section-active");
    make_by_enter(&mut cx, FIRST + 9);
    assert_eq!(holds_the_keys(&cx), Some("tasks-list"));
    assert!(is_met(&cx, "section-active"));
    assert!(drawn(&cx, "active").is_empty());
    has(&cx, &["4 under way"]);
}

#[test]
fn a_task_made_by_enter_takes_the_list_with_it_and_the_arrows_go_on_from_it() {
    let mut cx = listed_to_a_person(Held::of(3, 1));
    let made = FIRST + 9;
    make_by_enter(&mut cx, made);
    assert_eq!(holds_the_keys(&cx), Some("tasks-list"));
    assert!(is_met(&cx, &format!("task-{made}")));
    keys(&mut cx, "tasks-list", &["down"]);
    assert!(is_met(&cx, &format!("task-{}", FIRST + 1)));
}

#[test]
fn a_new_task_let_go_gives_the_keys_to_a_list_no_arrow_has_walked() {
    let mut cx = listed_to_a_person(Held::of(3, 1));
    cx.simulate_click("tasks-new");
    cx.run_until_parked();
    cx.simulate_click("task-new-cancel");
    cx.run_until_parked();
    assert_eq!(holds_the_keys(&cx), Some("tasks-list"));
}
