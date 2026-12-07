//! Tasks' notifier against a fake host: the titles it tells the sidebar's asks, as each task's tab
//! names it, and again as task's blocks move them.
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

fn notifier(tasks: &Tasks, asked: &Rc<RefCell<Vec<u32>>>) -> TestNotifier<TaskTitles> {
    let mut notifier = TestNotifier::new();
    let (tasks, asked) = (tasks.clone(), asked.clone());
    notifier
        .host()
        .handle::<Asked<::task::Task>>(move |query| match query {
            Query::Task { task } => {
                asked.borrow_mut().push(task);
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

fn task_moved(notifier: &mut TestNotifier<TaskTitles>) {
    notifier
        .host()
        .stream::<Changes<::task::Task>>()
        .send(Some(Change {
            height: 2,
            keys: Vec::new(),
        }));
    notifier.run_until_parked();
}

#[test]
fn an_ask_is_told_each_task_as_its_tab_names_it_and_again_as_it_moves() {
    let tasks: Tasks = Rc::new(RefCell::new(vec![task(
        1275,
        "Sidebar titles",
        Status::Todo,
    )]));
    let asked = Rc::new(RefCell::new(Vec::new()));
    let mut notifier = notifier(&tasks, &asked);
    let asks = notifier.host().stream::<WatchTitleAsks>();
    asks.send(TitleAsked::Open {
        ask: 1,
        items: vec!["1275".into(), "9999".into(), "not-a-task".into()],
    });
    notifier.run_until_parked();
    assert_eq!(
        told(&notifier),
        [TitleAnswer {
            ask: 1,
            rows: vec![row("1275", "📝 T-1275 · Sidebar titles")],
        }],
        "a task is titled as its pane's tab is; a task the program does not hold and an item that names no task are not told"
    );
    tasks.borrow_mut()[0].status = Status::Active;
    task_moved(&mut notifier);
    assert_eq!(
        told(&notifier).last(),
        Some(&TitleAnswer {
            ask: 1,
            rows: vec![row("1275", "🛠️ T-1275 · Sidebar titles")],
        }),
        "a status move is told again with its mark"
    );
    let told_before = told(&notifier).len();
    task_moved(&mut notifier);
    assert_eq!(
        told(&notifier).len(),
        told_before,
        "a block that leaves the title as it was tells nothing"
    );
}

#[test]
fn with_no_ask_open_a_block_of_task_reads_nothing() {
    let tasks: Tasks = Rc::new(RefCell::new(vec![task(
        1275,
        "Sidebar titles",
        Status::Todo,
    )]));
    let asked = Rc::new(RefCell::new(Vec::new()));
    let mut notifier = notifier(&tasks, &asked);
    task_moved(&mut notifier);
    assert!(asked.borrow().is_empty(), "no ask, no read");
    let asks = notifier.host().stream::<WatchTitleAsks>();
    asks.send(TitleAsked::Open {
        ask: 1,
        items: vec!["1275".into()],
    });
    notifier.run_until_parked();
    asks.send(TitleAsked::Closed { ask: 1 });
    notifier.run_until_parked();
    let reads = asked.borrow().len();
    task_moved(&mut notifier);
    assert_eq!(asked.borrow().len(), reads, "a closed ask is read no more");
}
