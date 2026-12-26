//! Each recorded version of the release protocol against the one before it and the current types, and
//! a release's checksum against the sha256 of its text worked out by other means.
use std::path::Path;

use pack::Change;
use protocol::{Protocol, baseline, from_baseline, record, versions};

use abi::BlobId;

use crate::{Checksum, Code, Op, Params, Released, What};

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

const LINES: &str = "\
file 0707070707070707070707070707070707070707070707070707070707070707
network example-0a1b2c3d
validator aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa
validator bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb
source duck://example-0a1b2c3d/@example/forge/apps/commit/4f1c
";
const SHA256_OF_LINES: &str = "48038d7ad6357d76bee3139e9b8382e37bf75dca4a6770361ac24485ffe8bb74";

fn notes(source: Option<&str>) -> Released {
    Released {
        channel: "stable".into(),
        n: 1,
        what: What::Program {
            name: "example/notes".into(),
            code: Code {
                blob: BlobId::Sha256([7; 32]),
                len: 5,
            },
            params: Params::Kept,
        },
        note: String::new(),
        source: source.map(str::to_owned),
        tag: None,
    }
}

fn issued() -> Checksum {
    let source = "duck://example-0a1b2c3d/@example/forge/apps/commit/4f1c";
    let validators = vec![vec![0xbb; 32], vec![0xaa; 32]];
    Checksum::of(&notes(Some(source)), "example-0a1b2c3d", validators)
}

#[test]
fn a_checksum_is_the_sha256_of_the_lines_under_it() {
    let text = issued().text();
    assert_eq!(text, format!("checksum {SHA256_OF_LINES}\n{LINES}"));
}

#[test]
fn a_checksum_reads_back_as_it_was_issued_however_it_was_pasted() {
    let issued = issued();
    assert_eq!(Checksum::read(&issued.text()), Ok(issued.clone()));
    for joined in ["  \r\n\n\t", " "] {
        let pasted = issued.text().replace('\n', joined);
        assert_eq!(Checksum::read(&pasted), Ok(issued.clone()));
    }
}

#[test]
fn a_line_changed_on_the_way_works_out_to_another_checksum() {
    let text = issued().text();
    let changes = [
        ("file 07", "file 08"),
        ("network example-", "network another-"),
        ("validator aa", "validator ab"),
        ("commit/4f1c", "commit/4f1d"),
    ];
    for (was, now) in changes {
        let read = Checksum::read(&text.replacen(was, now, 1)).unwrap();
        assert_ne!(read.worked_out(), read.sum, "{now}");
    }
}

#[test]
fn a_source_of_several_lines_names_no_file_or_validator_of_its_own() {
    let forged = format!("x\nfile {}\nvalidator {}", "09".repeat(32), "cc".repeat(32));
    let issued = Checksum::of(&notes(Some(&forged)), "example-0a1b2c3d", Vec::new());
    let read = Checksum::read(&issued.text()).unwrap();
    assert_eq!(read.files, [BlobId::Sha256([7; 32])]);
    assert!(read.validators.is_empty());
}

#[test]
fn text_that_is_no_checksum_is_refused_saying_which_line() {
    let whole = issued().text();
    let twice = format!("network another-0a1b2c3d\n{whole}");
    let unread = [
        ("", "no checksum line"),
        ("hello there", "hello there"),
        ("checksum 12ab", "checksum 12ab"),
        (LINES, "no checksum line"),
        (&whole.replace("network ", "networks "), "networks"),
        (&twice, "network twice"),
    ];
    for (text, says) in unread {
        let refused = Checksum::read(text).unwrap_err();
        assert!(refused.contains(says), "{refused}");
    }
}
