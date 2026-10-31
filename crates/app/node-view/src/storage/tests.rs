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

fn totals() -> StorageAsk {
    StorageAsk::default()
}

#[test]
fn one_observation_has_no_growth() {
    let mut storage = Storage::default();
    storage.observed(page(1, 1000, 600, 10), &totals());
    assert_eq!(storage.growth(), None);
}

#[test]
fn growth_is_the_change_since_the_first_observation_and_forecasts_available_at_that_rate() {
    let mut storage = Storage::default();
    storage.observed(page(1, 1000, 600, 10), &totals());
    storage.observed(page(1, 2000, 590, 4), &totals());
    storage.observed(page(1, 11_000, 500, 30), &totals());
    assert_eq!(
        storage.growth(),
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
    let mut storage = Storage::default();
    storage.observed(page(1, 1000, 500, 0), &totals());
    storage.observed(page(1, 5000, 600, 0), &totals());
    let growth = storage.growth().unwrap();
    assert_eq!(growth.used, Some(-100));
    assert_eq!(growth.available_lasts_ms, None);
    let mut unknown = page(1, 9000, 400, 0);
    unknown.disk = None;
    unknown.workspace[0].allocated_bytes = None;
    storage.observed(unknown, &totals());
    let growth = storage.growth().unwrap();
    assert_eq!((growth.used, growth.workspace), (None, None));
    assert_eq!(growth.available_lasts_ms, None);
}

#[test]
fn another_node_starts_its_own_observations_and_drops_the_old_rows() {
    let mut storage = Storage::default();
    let rows = StorageAsk {
        namespace_after: None,
        namespace_limit: ROWS,
    };
    storage.observed(page(1, 1000, 600, 0), &rows);
    assert!(storage.rows.is_some());
    storage.observed(page(2, 5000, 500, 0), &totals());
    assert_eq!(storage.growth(), None);
    assert_eq!(storage.rows, None);
    storage.observed(page(2, 6000, 400, 0), &totals());
    assert_eq!(storage.growth().unwrap().since_ms, 5000);
}

#[test]
fn rows_for_a_cursor_no_longer_wanted_are_not_shown() {
    let mut storage = Storage::default();
    storage.observed(page(1, 1000, 600, 0), &totals());
    storage.after = Some("chat".into());
    storage.rows_wanted = false;
    storage.observed(
        page(1, 2000, 600, 0),
        &StorageAsk {
            namespace_after: None,
            namespace_limit: ROWS,
        },
    );
    assert_eq!(storage.rows, None);
    assert!(storage.rows_wanted);
}
