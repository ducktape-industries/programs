//! A Diff page is bounded inside one file: with a path its limit counts that file's lines,
//! every page stops at `Bounds.blob_bytes` line bytes, and the pages join back into the whole diff.
use crate::common;
use common::*;
use forge::{DiffLine, FileDiff, join_diff_pages};

const WHOLE: u64 = 1 << 20;
const TIGHT: u64 = 4096;

fn repository(blob_bytes: u64) -> (MemorySandbox, Oid, Oid) {
    let sandbox = MemorySandbox::default();
    Forge::init(
        &sandbox.exec(1),
        &abi::encode(&Bounds {
            blob_bytes,
            ..bounds()
        }),
    )
    .unwrap();
    create(&sandbox, "project", HashKind::Sha1);
    let mut source = MemoryObjects::new(Hash::Sha1);
    let lines =
        |range: std::ops::Range<usize>| range.map(|n| format!("line {n}\n")).collect::<String>();
    let edited = (0..300)
        .map(|n| match n % 4 {
            0 => format!("edited {n}\n"),
            _ => format!("line {n}\n"),
        })
        .collect::<String>();
    let c1 = file_commit(
        &mut source,
        &[],
        1,
        &[
            ("big", lines(0..300).as_bytes()),
            ("gone", lines(0..40).as_bytes()),
            ("small", b"a\n"),
        ],
    );
    let c2 = file_commit(
        &mut source,
        &[c1],
        2,
        &[
            ("added", lines(0..120).as_bytes()),
            ("big", edited.as_bytes()),
            ("small", b"b\n"),
        ],
    );
    push(
        &sandbox,
        OWNER,
        "project",
        &[(Hash::Sha1.zero(), c2, "refs/heads/main")],
        &pack_of(&source, &all_ids(&source)),
    )
    .unwrap();
    (sandbox, c1, c2)
}

fn page(
    sandbox: &MemorySandbox,
    (base, head): (Oid, Oid),
    path: Option<&str>,
    page: PageRequest,
) -> (Vec<FileDiff>, Option<Vec<u8>>) {
    let query = Query::Diff {
        repo: "project".into(),
        base: Some(base.to_hex()),
        head: head.to_hex(),
        path: path.map(|path| path.as_bytes().to_vec()),
        page,
    };
    let Reply::Diff { page, .. } = abi::decode(&ask(sandbox, &query).unwrap()).unwrap() else {
        panic!("a diff answers Diff");
    };
    (page.items, page.next)
}

fn pages(
    sandbox: &MemorySandbox,
    between: (Oid, Oid),
    path: Option<&str>,
    limit: u64,
) -> Vec<Vec<FileDiff>> {
    let mut pages = Vec::new();
    let mut after = None;
    loop {
        let (files, next) = page(sandbox, between, path, PageRequest::resume(after, limit));
        pages.push(files);
        let Some(next) = next else {
            return pages;
        };
        after = Some(next);
    }
}

fn joined(pages: Vec<Vec<FileDiff>>) -> Vec<FileDiff> {
    let mut files = Vec::new();
    for page in pages {
        join_diff_pages(&mut files, page);
    }
    files
}

fn lines_of(files: &[FileDiff]) -> impl Iterator<Item = &DiffLine> {
    files.iter().flat_map(|f| &f.hunks).flat_map(|h| &h.lines)
}

fn whole_diff() -> Vec<FileDiff> {
    let (sandbox, base, head) = repository(WHOLE);
    let mut whole = pages(&sandbox, (base, head), None, 128);
    assert_eq!(whole.len(), 1);
    whole.remove(0)
}

#[test]
fn pages_stop_at_blob_bytes_of_lines_and_join_back_into_the_whole_diff() {
    let whole = whole_diff();
    let (sandbox, base, head) = repository(TIGHT);
    let pages = pages(&sandbox, (base, head), None, 128);
    assert!(pages.len() > 1);
    for page in &pages {
        let line_bytes: usize = lines_of(page).map(|line| line.text.bytes().len()).sum();
        assert!(line_bytes as u64 <= TIGHT);
    }
    let cut_inside_a_file = pages
        .windows(2)
        .any(|pair| pair[0].last().map(|f| &f.new_path) == pair[1].first().map(|f| &f.new_path));
    assert!(cut_inside_a_file);
    assert_eq!(joined(pages), whole);
}

#[test]
fn a_diff_goes_on_across_forge_writes() {
    let whole = whole_diff();
    let (sandbox, base, head) = repository(TIGHT);
    let mut read = Vec::new();
    let mut after = None;
    loop {
        let (files, next) = page(
            &sandbox,
            (base, head),
            None,
            PageRequest::resume(after, 128),
        );
        read.push(files);
        let Some(next) = next else {
            break;
        };
        create(&sandbox, &format!("another-{}", read.len()), HashKind::Sha1);
        after = Some(next);
    }
    assert!(read.len() > 1);
    assert_eq!(joined(read), whole);
}

#[test]
fn with_a_path_the_limit_counts_lines_and_every_slice_joins_back() {
    let whole = whole_diff();
    let big = whole
        .iter()
        .find(|f| f.new_path.as_deref() == Some(&b"big"[..]))
        .unwrap();
    assert_eq!(big.hunks.len(), 1);
    let (sandbox, base, head) = repository(WHOLE);
    for limit in [1, 7, 64] {
        let pages = pages(&sandbox, (base, head), Some("big"), limit);
        for page in &pages {
            assert_eq!(page.len(), 1);
            assert!(lines_of(page).count() as u64 <= limit);
            assert_eq!((page[0].additions, page[0].deletions), (75, 75));
        }
        assert_eq!(joined(pages), vec![big.clone()]);
    }
}

#[test]
fn diff_stat_answers_each_file_once_whatever_its_size() {
    let (sandbox, base, head) = repository(TIGHT);
    let query = Query::DiffStat {
        repo: "project".into(),
        base: Some(base.to_hex()),
        head: head.to_hex(),
        page: PageRequest::first(128),
    };
    let Reply::DiffStat {
        total_files, page, ..
    } = abi::decode(&ask(&sandbox, &query).unwrap()).unwrap()
    else {
        panic!("a diff stat answers DiffStat");
    };
    let paths: Vec<_> = page.items.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(paths, ["added", "big", "gone", "small"]);
    assert_eq!((total_files, page.next), (4, None));
}
