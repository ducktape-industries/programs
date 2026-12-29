//! What a trait's crate holds its recorded versions to: each reads the bytes of the one before it,
//! and the newest is the types as they stand.
use std::path::Path;

use borsh::schema::BorshSchemaContainer;
use protocol::{baseline, from_baseline, versions};

use crate::Change;

pub fn hold(records: &[&[u8]], current: &BorshSchemaContainer, dir: &Path) {
    let current = baseline(current).unwrap();
    let mut written = records.to_vec();
    written.push(&current);
    for pair in written.windows(2) {
        let [old, new] = [pair[0], pair[1]].map(|record| from_baseline(record).unwrap());
        let breaking: Vec<_> = crate::protocol(&old, &new)
            .into_iter()
            .filter(|difference| !matches!(difference.change, Change::Appended | Change::Grown))
            .collect();
        assert!(
            breaking.is_empty(),
            "a version reads its elder's bytes otherwise: {breaking:?}"
        );
    }
    if records.last() == Some(&current.as_slice()) {
        return;
    }
    let writing = std::env::var_os("RECORDS_WRITE").is_some();
    assert!(
        writing,
        "the types are no recorded version: write them with RECORDS_WRITE=1 as the next record"
    );
    std::fs::write(versions::next_name(dir).unwrap(), &current).unwrap();
}
