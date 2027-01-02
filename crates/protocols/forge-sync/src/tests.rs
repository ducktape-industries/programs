//! Each recorded version of the forge-sync protocol against the one before it and the current types.
use std::path::Path;

use pack::Change;
use protocol::{Protocol, baseline, from_baseline, record, versions};

use crate::{Op, PAGE, asks_whole_packs};

#[test]
fn each_version_grows_only_at_its_end_and_the_newest_is_the_wire() {
    let current = baseline(&record::<Op>()).unwrap();
    let mut written: Vec<&[u8]> = Op::records().to_vec();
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
    let records = Op::records();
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

#[test]
fn the_page_every_recorded_version_was_written_with_is_theirs_for_good() {
    let written_with_a_page_of_64 = 4;
    assert_eq!(Op::VERSIONS.len(), written_with_a_page_of_64);
    assert_eq!(
        PAGE, 64,
        "a network that speaks a recorded version refuses more ids than its page: a wider page is a new version's"
    );
}

#[test]
fn only_the_first_version_asks_a_pack_as_one_blob() {
    let whole: Vec<bool> = Op::VERSIONS.iter().map(asks_whole_packs).collect();
    assert_eq!(whole, [true, false, false, false]);
}
