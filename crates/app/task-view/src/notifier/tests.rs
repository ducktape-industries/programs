//! Task's notifier against a fake host: the open tasks under the sidebar's Tasks row and the
//! titles asked.
use std::cell::RefCell;
use std::rc::Rc;

use super::*;
use ::task::{PageResponse, Query, Reply, Stamp, Status};
use view::methods::{
    self, FolderAsked, FolderListing, FolderPage, HostSession, Query as Ask, Session, TitleAnswer,
};
use view::testing::TestNotifier;

fn row(id: u32, title: &str) -> TaskRow {
    let at = Stamp {
        by: 17,
        height: 1,
        time: 0,
    };
    TaskRow {
        id,
        title: title.into(),
        status: Status::Active,
        owner: Some(21),
        requester: Some(15),
        now: String::new(),
        created: at,
        updated: at,
        finished: None,
        steps: 1,
    }
}

fn page<T>(items: Vec<T>) -> PageResponse<T> {
    PageResponse {
        height: 1,
        items,
        next: None,
    }
}

fn notifier(mine: Rc<RefCell<Vec<TaskRow>>>) -> TestNotifier<TaskNotices> {
    let mut notifier = TestNotifier::new();
    notifier
        .host()
        .handle::<Ask<::task::Task>>(move |query| match query {
            Query::Involved { account: 21, .. } => Ok(Reply::Tasks(page(mine.borrow().clone()))),
            Query::Involved { .. } => Ok(Reply::Tasks(page(Vec::new()))),
            Query::Task { task: 1112 } => Ok(Reply::Task(Some(row(1112, "halo light proof")))),
            Query::Task { .. } => Ok(Reply::Task(None)),
            other => panic!("unexpected task query: {other:?}"),
        });
    notifier.start();
    notifier.host().stream::<HostSession>().send(Session {
        account: Some(21),
        connected: true,
        ..Session::default()
    });
    notifier.run_until_parked();
    notifier
}

fn level(notifier: &TestNotifier<TaskNotices>, ask: u64) -> Option<FolderListing> {
    (notifier
        .host()
        .requests::<methods::AnswerFolderList>()
        .into_iter())
    .rev()
    .find(|answer| answer.ask == ask)
    .map(|answer| answer.listing)
}

fn item(item: &str, title: &str) -> FolderRow {
    FolderRow::Item(ListRow {
        item: item.into(),
        title: title.into(),
    })
}

fn ask_levels(notifier: &mut TestNotifier<TaskNotices>) {
    let asks = notifier.host().stream::<methods::WatchFolderAsks>();
    asks.send(FolderAsked::Open {
        ask: 1,
        folder: None,
        limit: 1,
    });
    asks.send(FolderAsked::Open {
        ask: 2,
        folder: None,
        limit: 10,
    });
    notifier.run_until_parked();
}

#[test]
fn the_top_level_is_the_readers_open_tasks_up_to_each_asks_limit() {
    let mine = Rc::new(RefCell::new(vec![
        row(1111, "Op cards"),
        row(1113, "rank output"),
    ]));
    let mut notifier = notifier(mine);
    ask_levels(&mut notifier);
    assert_eq!(
        level(&notifier, 1),
        Some(FolderListing::Page(FolderPage {
            rows: vec![item("1111", "T-1111 · Op cards")],
            more: true,
        }))
    );
    assert_eq!(
        level(&notifier, 2),
        Some(FolderListing::Page(FolderPage {
            rows: vec![
                item("1111", "T-1111 · Op cards"),
                item("1113", "T-1113 · rank output"),
            ],
            more: false,
        }))
    );
}

#[test]
fn no_open_task_lists_nothing() {
    let mut notifier = notifier(Rc::new(RefCell::new(Vec::new())));
    ask_levels(&mut notifier);
    assert_eq!(
        level(&notifier, 1),
        Some(FolderListing::Page(FolderPage::default()))
    );
}

#[test]
fn the_list_is_read_again_whenever_task_writes() {
    let mine = Rc::new(RefCell::new(vec![row(1111, "Op cards")]));
    let mut notifier = notifier(mine.clone());
    ask_levels(&mut notifier);
    mine.borrow_mut().push(row(1113, "rank output"));
    notifier.host().stream::<Changes<::task::Task>>().send(None);
    notifier.run_until_parked();
    assert_eq!(
        level(&notifier, 2),
        Some(FolderListing::Page(FolderPage {
            rows: vec![
                item("1111", "T-1111 · Op cards"),
                item("1113", "T-1113 · rank output"),
            ],
            more: false,
        }))
    );
}

#[test]
fn a_title_ask_is_told_each_tasks_number_and_title() {
    let mine = Rc::new(RefCell::new(vec![row(1111, "Op cards")]));
    let mut notifier = notifier(mine);
    let asks = notifier.host().stream::<methods::WatchTitleAsks>();
    asks.send(TitleAsked::Open {
        ask: 7,
        items: vec!["1111".into(), "1112".into(), "999".into()],
    });
    notifier.run_until_parked();
    let told: Vec<TitleAnswer> = notifier.host().requests::<methods::AnswerTitles>();
    let rows: Vec<ListRow> = (told.into_iter())
        .filter(|answer| answer.ask == 7)
        .flat_map(|answer| answer.rows)
        .collect();
    assert!(
        rows.contains(&ListRow {
            item: "1111".into(),
            title: "T-1111 · Op cards".into(),
        }),
        "{rows:?}"
    );
    assert!(
        rows.contains(&ListRow {
            item: "1112".into(),
            title: "T-1112 · halo light proof".into(),
        }),
        "{rows:?}"
    );
    assert!(rows.iter().all(|row| row.item != "999"), "{rows:?}");
}

#[test]
fn a_closed_title_ask_reads_its_tasks_no_more() {
    let mut notifier = notifier(Rc::new(RefCell::new(Vec::new())));
    let asks = notifier.host().stream::<methods::WatchTitleAsks>();
    asks.send(TitleAsked::Open {
        ask: 7,
        items: vec!["1112".into()],
    });
    notifier.run_until_parked();
    let title_reads = |notifier: &TestNotifier<TaskNotices>| {
        (notifier.host().requests::<Ask<::task::Task>>().into_iter())
            .filter(|query| matches!(query, Query::Task { task: 1112 }))
            .count()
    };
    assert_eq!(title_reads(&notifier), 1);
    notifier.host().stream::<Changes<::task::Task>>().send(None);
    notifier.run_until_parked();
    assert_eq!(
        title_reads(&notifier),
        2,
        "an open ask is read again on a write"
    );
    asks.send(TitleAsked::Closed { ask: 7 });
    notifier.host().stream::<Changes<::task::Task>>().send(None);
    notifier.run_until_parked();
    assert_eq!(title_reads(&notifier), 2);
}
