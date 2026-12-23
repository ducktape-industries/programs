//! Each recorded version of the messaging protocol against the one before it and the current types.
use std::path::Path;

use pack::Change;
use protocol::{Protocol, baseline, from_baseline, record, versions};

use crate::Messaging;

#[test]
fn each_version_grows_only_at_its_end_and_the_newest_is_the_wire() {
    let current = baseline(&record::<Messaging>()).unwrap();
    let mut written: Vec<&[u8]> = Messaging::records().to_vec();
    written.push(current.as_slice());
    for pair in written.windows(2) {
        let (old, new) = (
            from_baseline(pair[0]).unwrap(),
            from_baseline(pair[1]).unwrap(),
        );
        let breaking: Vec<_> = pack::protocol(&old, &new)
            .into_iter()
            .filter(|difference| !matches!(difference.change, Change::Appended | Change::Grown))
            .collect();
        assert!(
            breaking.is_empty(),
            "a version reads its elder's bytes otherwise: {breaking:?}"
        );
    }
    let records = Messaging::records();
    let newest_is_current = records
        .last()
        .is_some_and(|newest| *newest == current.as_slice());
    if newest_is_current {
        return;
    }
    let writing = std::env::var_os("RECORDS_WRITE").is_some();
    if writing {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("versions");
        let next = versions::next_name(&dir).unwrap();
        std::fs::write(&next, &current).unwrap();
        return;
    }
    panic!("the wire is no recorded version: write it with RECORDS_WRITE=1 as the next record");
}
