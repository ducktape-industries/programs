//! Tasks' notifier against a fake host: the titles it tells the sidebar's asks, as each task's tab
//! names it, read once when asked and again only for the tasks a block of task writes.
use std::cell::RefCell;
use std::rc::Rc;

use ::task::{Query, Reply, Stamp, Status, TaskRow};
use view::methods::{
    AnswerList, Change, ItemOf, ListAnswer, ListAsked, ListPage, ListRow, Listing, TitleAnswer,
    TitleAsked,
};
use view::prelude::Query as Asked;
use view::testing::TestNotifier;

use super::*;

fn stamp() -> Stamp {
    Stamp {
        by: 17,
        height: 1,
        time: 1,
    }
}

fn task(id: u32, title: &str, status: Status) -> TaskRow {
    TaskRow {
        id,
        title: title.into(),
        status,
        owner: Some(21),
        requester: Some(15),
        now: String::new(),
        created: stamp(),
        updated: stamp(),
        finished: None,
        steps: 1,
    }
}

fn row(item: &str, title: &str) -> ListRow {
    ListRow {
        item: item.into(),
        title: title.into(),
    }
}

type Tasks = Rc<RefCell<Vec<TaskRow>>>;
type Reads = Rc<RefCell<Vec<u32>>>;

fn notifier(tasks: &Tasks, reads: &Reads) -> TestNotifier<TaskTitles> {
    let mut notifier = TestNotifier::new();
    let (tasks, reads) = (tasks.clone(), reads.clone());
    notifier
        .host()
        .handle::<Asked<::task::Task>>(move |query| match query {
            Query::Task { task } => {
                reads.borrow_mut().push(task);
                let found = tasks.borrow().iter().find(|row| row.id == task).cloned();
                Ok(Reply::Task(found))
            }
            other => panic!("unexpected task query: {other:?}"),
        });
    notifier.start();
    notifier.run_until_parked();
    notifier
}

fn told(notifier: &TestNotifier<TaskTitles>) -> Vec<TitleAnswer> {
    notifier.host().requests::<AnswerTitles>()
}

fn block(notifier: &mut TestNotifier<TaskTitles>, change: Option<Vec<u32>>) {
    let change = change.map(|written| Change {
        height: 2,
        keys: (written.iter())
            .map(|task| ::task::tables::TASKS.key(task))
            .collect(),
    });
    notifier
        .host()
        .stream::<Changes<::task::Task>>()
        .send(change);
    notifier.run_until_parked();
}

fn open(notifier: &mut TestNotifier<TaskTitles>, ask: u64, items: &[&str]) {
    let asks = notifier.host().stream::<WatchTitleAsks>();
    asks.send(TitleAsked::Open {
        ask,
        items: items.iter().map(|item| item.to_string()).collect(),
    });
    notifier.run_until_parked();
}

#[test]
fn an_ask_is_told_each_task_as_its_tab_names_it_and_again_as_its_row_moves() {
    let tasks: Tasks = Rc::new(RefCell::new(vec![
        task(1275, "Sidebar titles", Status::Todo),
        task(1276, "Another", Status::Todo),
    ]));
    let reads = Reads::default();
    let mut notifier = notifier(&tasks, &reads);
    open(&mut notifier, 1, &["1275", "9999", "not-a-task"]);
    assert_eq!(
        told(&notifier),
        [TitleAnswer {
            ask: 1,
            rows: vec![row("1275", "📝 T-1275 · Sidebar titles")],
        }],
        "a task is titled as its pane's tab is; a task the program does not hold and an item that names no task are not told"
    );
    tasks.borrow_mut()[0].status = Status::Active;
    block(&mut notifier, Some(vec![1275]));
    assert_eq!(
        told(&notifier).last(),
        Some(&TitleAnswer {
            ask: 1,
            rows: vec![row("1275", "🛠️ T-1275 · Sidebar titles")],
        }),
        "a block writing the task's row tells its new mark"
    );
    let told_before = told(&notifier).len();
    block(&mut notifier, Some(vec![1275]));
    assert_eq!(
        told(&notifier).len(),
        told_before,
        "a write that leaves the title as it was tells nothing"
    );
}

#[test]
fn only_the_asked_tasks_a_block_writes_are_read_again() {
    let tasks: Tasks = Rc::new(RefCell::new(vec![
        task(1275, "Sidebar titles", Status::Todo),
        task(1276, "Another", Status::Todo),
    ]));
    let reads = Reads::default();
    let mut notifier = notifier(&tasks, &reads);
    block(&mut notifier, Some(vec![1275]));
    assert!(reads.borrow().is_empty(), "no ask, no read");
    open(&mut notifier, 1, &["1275", "1276"]);
    assert_eq!(
        *reads.borrow(),
        [1275, 1276],
        "an ask reads each of its tasks once"
    );
    block(&mut notifier, Some(vec![1276, 1300]));
    assert_eq!(
        *reads.borrow(),
        [1275, 1276, 1276],
        "a block reads again only the asked tasks whose rows it wrote"
    );
    block(&mut notifier, Some(Vec::new()));
    assert_eq!(
        reads.borrow().len(),
        3,
        "a block writing no task row reads nothing"
    );
    open(&mut notifier, 2, &["1275"]);
    assert_eq!(
        reads.borrow().len(),
        3,
        "a task already read for one ask is told to another unread"
    );
    assert_eq!(
        told(&notifier).last(),
        Some(&TitleAnswer {
            ask: 2,
            rows: vec![row("1275", "📝 T-1275 · Sidebar titles")],
        })
    );
    block(&mut notifier, None);
    assert_eq!(
        reads.borrow()[3..],
        [1275, 1276],
        "a reopened link reads every asked task again"
    );
    let asks = notifier.host().stream::<WatchTitleAsks>();
    asks.send(TitleAsked::Closed { ask: 1 });
    asks.send(TitleAsked::Closed { ask: 2 });
    notifier.run_until_parked();
    let read_before = reads.borrow().len();
    block(&mut notifier, Some(vec![1275, 1276]));
    assert_eq!(
        reads.borrow().len(),
        read_before,
        "a closed ask is read no more"
    );
}

fn listing(tasks: &Tasks, reads: &Reads) -> TestNotifier<TaskTitles> {
    let mut notifier = TestNotifier::new();
    let (tasks, reads) = (tasks.clone(), reads.clone());
    notifier
        .host()
        .handle::<Asked<::task::Task>>(move |query| match query {
            Query::NewestInStatus { status, page } => {
                reads.borrow_mut().push(0);
                let mut found: Vec<TaskRow> = (tasks.borrow().iter())
                    .filter(|row| row.status == status)
                    .cloned()
                    .collect();
                found.sort_by_key(|row| std::cmp::Reverse(row.id));
                found.truncate(page.limit.unwrap_or(20) as usize);
                Ok(Reply::Tasks(::task::PageResponse {
                    items: found,
                    next: None,
                    height: 1,
                }))
            }
            other => panic!("unexpected task query: {other:?}"),
        });
    notifier.start();
    notifier.run_until_parked();
    notifier
}

fn listed(notifier: &TestNotifier<TaskTitles>) -> Option<ListAnswer> {
    notifier.host().requests::<AnswerList>().last().cloned()
}

fn written(notifier: &mut TestNotifier<TaskTitles>, tasks: &[u32], counted: bool) {
    let rows = tasks.iter().map(|task| ::task::tables::TASKS.key(task));
    let counts = counted.then(|| ::task::tables::COUNTS.key(&0u8));
    let change = Change {
        height: 2,
        keys: rows.chain(counts).collect(),
    };
    notifier
        .host()
        .stream::<Changes<::task::Task>>()
        .send(Some(change));
    notifier.run_until_parked();
}

#[test]
fn the_open_tasks_are_listed_newest_first_and_read_again_as_one_changes_status() {
    let tasks: Tasks = Rc::new(RefCell::new(vec![
        task(10, "Ten", Status::Todo),
        task(11, "Eleven", Status::Done),
        task(12, "Twelve", Status::Active),
        task(13, "Thirteen", Status::Waiting),
        task(14, "Fourteen", Status::Cancelled),
    ]));
    let reads = Reads::default();
    let mut notifier = listing(&tasks, &reads);
    assert!(reads.borrow().is_empty(), "no ask, no read");
    let asks = notifier.host().stream::<WatchListAsks>();
    asks.send(ListAsked::Open { ask: 1, limit: 3 });
    notifier.run_until_parked();
    let page = |rows: Vec<ListRow>, more: bool| ListAnswer {
        ask: 1,
        listing: Listing::Page(ListPage { rows, more }),
    };
    assert_eq!(
        listed(&notifier),
        Some(page(
            vec![
                row("13", "⏳ T-13 · Thirteen"),
                row("12", "🛠️ T-12 · Twelve"),
                row("10", "📝 T-10 · Ten"),
            ],
            false,
        )),
        "active, waiting and to-do tasks are listed newest first, titled as their tabs are; done and cancelled ones are not"
    );
    let read_before = reads.borrow().len();
    written(&mut notifier, &[11], false);
    assert_eq!(
        reads.borrow().len(),
        read_before,
        "a write to an unlisted task's row that moves no status reads nothing"
    );
    tasks.borrow_mut()[1].status = Status::Active;
    written(&mut notifier, &[11], true);
    assert_eq!(
        listed(&notifier),
        Some(page(
            vec![
                row("13", "⏳ T-13 · Thirteen"),
                row("12", "🛠️ T-12 · Twelve"),
                row("11", "🛠️ T-11 · Eleven"),
            ],
            true,
        )),
        "a task reopened joins the list, and the ask is told there are more than it shows"
    );
    tasks.borrow_mut()[2].title = "Twelve, renamed".into();
    written(&mut notifier, &[12], false);
    assert_eq!(
        listed(&notifier).map(|answer| answer.listing),
        Some(Listing::Page(ListPage {
            rows: vec![
                row("13", "⏳ T-13 · Thirteen"),
                row("12", "🛠️ T-12 · Twelve, renamed"),
                row("11", "🛠️ T-11 · Eleven"),
            ],
            more: true,
        })),
        "a listed task's row written is read again"
    );
    asks.send(ListAsked::Closed { ask: 1 });
    notifier.run_until_parked();
    let read_before = reads.borrow().len();
    written(&mut notifier, &[12], true);
    assert_eq!(
        reads.borrow().len(),
        read_before,
        "a closed ask is read no more"
    );
}

#[test]
fn an_items_of_ask_is_told_the_task_each_address_belongs_to_and_none_for_what_is_no_task() {
    let mut notifier = notifier(&Tasks::default(), &Reads::default());
    let asks = notifier.host().stream::<WatchItemsOfAsks>();
    asks.send(TitleAsked::Open {
        ask: 3,
        items: vec!["1566".into(), "1566/27".into(), "channel-1".into()],
    });
    notifier.run_until_parked();
    let belongs = |address: &str, item: &str| ItemOf {
        address: address.into(),
        item: item.into(),
    };
    assert_eq!(
        notifier.host().requests::<AnswerItemsOf>(),
        [ItemsOfAnswer {
            ask: 3,
            rows: vec![
                belongs("1566", "1566"),
                belongs("1566/27", "1566"),
                belongs("channel-1", ""),
            ],
        }]
    );
}
