use super::*;
use view::methods::storage::{BlobLog, Disk, WorkspaceEntry};

fn page(key: u8, at_ms: u64, free: u64, segment_bytes: u64) -> StoragePage {
    StoragePage {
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

fn observed(pages: impl IntoIterator<Item = StoragePage>) -> Observed {
    let next = |before, page| Some(Observed::next(before, page, StorageAsk::default()));
    pages.into_iter().fold(None, next).expect("a page")
}

fn counting(after: Option<&str>) -> StorageAsk {
    StorageAsk {
        namespace_after: after.map(str::to_owned),
        namespace_limit: ROWS,
    }
}

#[test]
fn one_observation_has_no_growth() {
    assert_eq!(observed([page(1, 1000, 600, 10)]).growth(), None);
}

#[test]
fn growth_is_the_change_since_the_first_observation_and_forecasts_available_at_that_rate() {
    let observed = observed([
        page(1, 1000, 600, 10),
        page(1, 2000, 590, 4),
        page(1, 11_000, 500, 30),
    ]);
    assert_eq!(
        observed.growth(),
        Some(Growth {
            since_ms: 1000,
            elapsed_ms: 10_000,
            used: Some(100),
            workspace: Some(100),
            blob_store: 20,
            available_lasts_ms: Some(40_000),
        })
    );
}

#[test]
fn shrinking_or_unknown_use_forecasts_nothing() {
    let freed = [page(1, 1000, 500, 0), page(1, 5000, 600, 0)];
    let growth = observed(freed.clone()).growth().unwrap();
    assert_eq!(growth.used, Some(-100));
    assert_eq!(growth.available_lasts_ms, None);
    let mut unknown = page(1, 9000, 400, 0);
    unknown.disk = None;
    unknown.workspace[0].allocated_bytes = None;
    let growth = observed(freed.into_iter().chain([unknown]))
        .growth()
        .unwrap();
    assert_eq!((growth.used, growth.workspace), (None, None));
    assert_eq!(growth.available_lasts_ms, None);
}

#[test]
fn another_node_starts_its_own_observations_and_drops_the_old_rows() {
    let first = Observed::next(None, page(1, 1000, 600, 0), counting(None));
    assert!(first.counted.is_some());
    let other = Observed::next(Some(first), page(2, 5000, 500, 0), StorageAsk::default());
    assert_eq!(other.growth(), None);
    assert_eq!(other.counted, None);
    let later = Observed::next(Some(other), page(2, 6000, 400, 0), StorageAsk::default());
    assert_eq!(later.growth().unwrap().since_ms, 5000);
}

#[test]
fn a_count_answers_its_own_cursor_and_no_other() {
    let counted = Observed::next(None, page(1, 1000, 600, 0), counting(None));
    let mut storage = Storage {
        observed: Reread::from(Loadable::Ready(counted)),
        ..Storage::default()
    };
    assert_eq!(storage.ask(), StorageAsk::default());
    storage.after = Some("chat".into());
    assert_eq!(storage.ask(), counting(Some("chat")));
}
