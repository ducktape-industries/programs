//! Tasks' notifier against a fake host: the titles it tells the sidebar's asks, as each task's tab
//! names it, read once when asked and again only for the tasks a block of task writes.
use std::cell::RefCell;
use std::rc::Rc;

use ::task::{Query, Reply, Stamp, Status, TaskRow};
use view::methods::{Change, ListRow, TitleAnswer, TitleAsked};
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
