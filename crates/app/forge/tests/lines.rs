//! A batch of file line reads by path at a commit: each range cut at its file's end, null where
//! the file is not there, no lines over `Bounds.blob_bytes`, and pages of at most that many bytes.
use crate::common;
use common::*;
use forge::{Content, FileLines, LineRead};

type Answered = Vec<(LineRead, Option<FileLines>)>;

fn seeded(content: &[u8], blob_bytes: u64) -> (MemorySandbox, Oid) {
    let mut store = MemoryObjects::new(Hash::Sha1);
    let head = file_commit(&mut store, &[], 1, &[("notes", content)]);
    let sandbox = MemorySandbox::default();
    let narrow = Bounds {
        blob_bytes,
        ..bounds()
    };
    sandbox.chain.init(forge::PROGRAM, &narrow).unwrap();
    create(&sandbox, "project", HashKind::Sha1);
    let refs = [(Hash::Sha1.zero(), head, "refs/heads/main")];
    let pack = pack_of(&store, &all_ids(&store));
    push(&sandbox, OWNER, "project", &refs, &pack).unwrap();
    (sandbox, head)
}

fn read_of(head: Oid, path: &str, first: u64, last: u64) -> LineRead {
    LineRead {
        repo: "project".into(),
        at: head.to_hex(),
        path: path.as_bytes().to_vec(),
        first,
        last,
    }
}

fn ask_lines(
    sandbox: &MemorySandbox,
    reads: &[LineRead],
    after: Option<Vec<u8>>,
) -> (Answered, Option<Vec<u8>>) {
    let query = Query::Lines {
        reads: reads.to_vec(),
        page: PageRequest {
            after,
            limit: Some(20),
        },
    };
    match abi::decode(&ask(sandbox, &query).unwrap()).unwrap() {
        Reply::Lines { page, .. } => (page.items, page.next),
        other => panic!("{other:?}"),
    }
}

fn lines_of(answered: &Answered, at: usize) -> Vec<String> {
    answered[at].1.as_ref().unwrap().lines.clone()
}

#[test]
fn each_read_answers_its_lines_cut_at_the_end_in_read_order() {
    let (sandbox, head) = seeded(b"one\ntwo\r\nthree\nfour\n", 1024);
    let reads = [
        read_of(head, "notes", 5, 9),
        read_of(head, "notes", 2, 3),
        read_of(head, "notes", 4, 9),
        read_of(head, "notes", 2, 3),
    ];
    let (answered, next) = ask_lines(&sandbox, &reads, None);
    assert_eq!(next, None);
    assert_eq!(answered.len(), 3, "sorted and deduplicated");
    let middle = answered[0].1.as_ref().unwrap();
    assert_eq!(
        (middle.content, middle.total, middle.first),
        (Content::Text, 4, 2)
    );
    assert_eq!(lines_of(&answered, 0), ["two", "three"]);
    assert_eq!(lines_of(&answered, 1), ["four"]);
    assert!(lines_of(&answered, 2).is_empty());
}

#[test]
fn a_file_over_blob_bytes_answers_oversize_with_no_lines() {
    let (sandbox, head) = seeded(&b"line\n".repeat(20), 64);
    let (answered, _) = ask_lines(&sandbox, &[read_of(head, "notes", 1, 2)], None);
    let over = answered[0].1.as_ref().unwrap();
    assert_eq!(over.content, Content::Oversize);
    assert!(over.lines.is_empty());
}

#[test]
fn a_read_from_zero_backwards_or_off_a_file_answers_null() {
    let (sandbox, head) = seeded(b"one\n", 1024);
    let reads = [
        read_of(head, "notes", 0, 1),
        read_of(head, "notes", 3, 2),
        read_of(head, "gone", 1, 1),
    ];
    let (answered, _) = ask_lines(&sandbox, &reads, None);
    assert_eq!(answered.len(), 3);
    assert!(answered.iter().all(|(_, lines)| lines.is_none()));
}

#[test]
fn a_page_stops_before_blob_bytes_of_lines_and_next_resumes() {
    let (sandbox, head) = seeded(&b"aaaaaaaaaa\n".repeat(5), 64);
    let reads = [
        read_of(head, "notes", 1, 5),
        read_of(head, "notes", 1, 4),
        read_of(head, "notes", 2, 2),
    ];
    let (first, next) = ask_lines(&sandbox, &reads, None);
    assert_eq!(first.len(), 1, "40 bytes, and 50 more would pass 64");
    assert_eq!(lines_of(&first, 0).len(), 4);
    let (rest, next) = ask_lines(&sandbox, &reads, next);
    assert_eq!(next, None);
    assert_eq!(rest.len(), 2);
    assert_eq!(lines_of(&rest, 0).len(), 5);
    assert_eq!(lines_of(&rest, 1).len(), 1);
}

#[test]
fn a_code_links_preview_is_its_lines_from_its_first_at_most_as_many_as_asked() {
    use program::preview::PreviewBody;
    let (sandbox, head) = seeded(b"one\ntwo\nthree\nfour\n", 1024);
    let preview = |file: &str, lines: u64| {
        let path = ["project", "blob", &head.to_hex(), file, "L2-L4"]
            .iter()
            .map(|segment| segment.to_string())
            .collect();
        let query = Query::LinkPreview { path, lines };
        match abi::decode(&ask(&sandbox, &query).unwrap()).unwrap() {
            Reply::LinkPreview(preview) => preview,
            other => panic!("{other:?}"),
        }
    };
    let shown = preview("notes", 2).unwrap();
    assert_eq!(shown.title, "notes · L2-L4");
    let lines = vec!["two".to_owned(), "three".to_owned()];
    assert_eq!(shown.body, PreviewBody::Lines { first: 2, lines });
    let whole = preview("notes", 9).unwrap();
    assert!(matches!(whole.body, PreviewBody::Lines { ref lines, .. } if lines.len() == 3));
    assert!(preview("missing", 2).is_none());
}
