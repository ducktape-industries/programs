use super::*;
use crate::words;
use node_wire::storage::{BlobLog, Disk};

fn page(key: u8, at_ms: u64, free: u64, segment_bytes: u64) -> Page {
    Page {
        node_key: vec![key],
        observed_at_ms: at_ms,
        tip_height: 1,
        disk: Some(Disk {
            total_bytes: 1000,
            free_bytes: free,
            available_bytes: free - 100,
        }),
        workspace: vec![WorkspaceEntry {
            name: "state".into(),
            allocated_bytes: Some(1000 - free),
        }],
        blobs: BlobLog {
            segment_bytes,
            ..BlobLog::default()
        },
        namespaces: NamespacePage {
            total: 3,
            rows: vec![],
            next: None,
        },
    }
}

fn observed(pages: impl IntoIterator<Item = Page>) -> Observed {
    let next = |before, page| Some(Observed::next(before, page, observing(None)));
    pages.into_iter().fold(None, next).expect("a page")
}

fn counting(after: Option<&str>) -> Ask {
    Ask {
        namespace_after: after.map(str::to_owned),
        namespace_limit: ROWS,
        ..Ask::default()
    }
}

fn observing(after: Option<&str>) -> Ask {
    Ask {
        namespace_after: after.map(str::to_owned),
        without_workspace: Later(true),
        ..Ask::default()
    }
}

#[test]
fn one_observation_has_no_growth() {
    assert_eq!(observed([page(1, 1000, 600, 10)]).growth(), None);
}

#[test]
fn growth_is_the_change_since_the_first_observation_and_a_rate_once_an_hour_was_seen() {
    let first = [
        page(1, 1000, 600, 10),
        page(1, 2000, 590, 4),
        page(1, 11_000, 500, 30),
    ];
    let seconds = observed(first.clone()).growth().unwrap();
    assert_eq!(
        seconds,
        Growth {
            since_ms: 1000,
            elapsed_ms: 10_000,
            used: Some(100),
            blob_store: 20,
            hourly: None,
            available_lasts_ms: None,
        }
    );
    let (figure, note) = words::grown(&seconds);
    assert_eq!(figure, "+100 B");
    assert!(!note.contains("full in"), "{note}");

    let later = page(1, 1000 + 2 * HOUR_MS, 400, 30);
    let hours = observed(first.into_iter().chain([later]));
    let hours = hours.growth().unwrap();
    assert_eq!(hours.used, Some(200));
    assert_eq!(hours.hourly, Some(100));
    assert_eq!(hours.available_lasts_ms, Some(3 * HOUR_MS));
    let (figure, note) = words::grown(&hours);
    assert_eq!(figure, "+100 B / h");
    assert!(note.ends_with(" · full in 3 hours at that rate"), "{note}");
}

#[test]
fn shrinking_or_unknown_use_forecasts_nothing() {
    let freed = [page(1, 1000, 500, 0), page(1, 1000 + HOUR_MS, 600, 0)];
    let growth = observed(freed.clone()).growth().unwrap();
    assert_eq!((growth.used, growth.hourly), (Some(-100), Some(-100)));
    assert_eq!(growth.available_lasts_ms, None);
    let mut unknown = page(1, 1000 + 2 * HOUR_MS, 400, 0);
    unknown.disk = None;
    let growth = observed(freed.into_iter().chain([unknown]))
        .growth()
        .unwrap();
    assert_eq!(growth.used, None);
    assert_eq!(growth.available_lasts_ms, None);
}

#[test]
fn another_node_starts_its_own_observations_and_drops_the_old_rows() {
    let first = Observed::next(None, page(1, 1000, 600, 0), counting(None));
    assert!(first.counted.is_some());
    let other = Observed::next(Some(first), page(2, 5000, 500, 0), observing(None));
    assert_eq!(other.growth(), None);
    assert_eq!(other.counted, None);
    let later = Observed::next(Some(other), page(2, 6000, 400, 0), observing(None));
    assert_eq!(later.growth().unwrap().since_ms, 5000);
}

#[test]
fn a_count_answers_its_own_cursor_and_no_other() {
    let counted = Observed::next(None, page(1, 1000, 600, 0), counting(None));
    let mut storage = Storage {
        observed: Reread::from(Loadable::Ready(counted)),
        shown: Shown::Pane,
        ..Storage::default()
    };
    assert_eq!(storage.ask(), observing(None));
    storage.after = Some("chat".into());
    assert_eq!(storage.ask(), counting(Some("chat")));
    storage.shown = Shown::Meter;
    assert_eq!(storage.ask(), observing(Some("chat")));
}

#[test]
fn what_was_counted_stays_while_later_reads_leave_it_out() {
    let counted = Observed::next(None, page(1, 1000, 600, 0), counting(None));
    let mut lean = page(1, 2000, 500, 0);
    lean.workspace.clear();
    let later = Observed::next(Some(counted.clone()), lean, observing(None));
    assert_eq!(later.counted, counted.counted);
    let from_an_older_node = page(1, 3000, 400, 0);
    let later = Observed::next(Some(later), from_an_older_node, observing(None));
    assert_eq!(
        later.counted, counted.counted,
        "with the time it was counted at"
    );
}
