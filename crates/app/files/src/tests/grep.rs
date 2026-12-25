//! A grep for several patterns: each hit names the patterns its line holds, ASCII letters fold on
//! ask, patterns spanning different line counts give a hit each in line order up to the last line,
//! and pages resume inside a file, or past a commit made between them, losing and repeating no hit.
use super::*;

fn grep_any(
    host: &MockHost,
    patterns: &[&str],
    fold: Fold,
    page: PageRequest,
) -> PageResponse<PatternHit> {
    let query = Query::GrepAny {
        patterns: patterns.iter().map(|pattern| pattern.to_string()).collect(),
        fold,
        prefix: "/shared/".into(),
        at: None,
        page,
    };
    let Reply::Found { hits, .. } = ask(host, query).unwrap() else {
        panic!("a grep for patterns answers Found")
    };
    hits
}

fn grep_files(
    host: &MockHost,
    patterns: &[&str],
    count: bool,
    page: PageRequest,
) -> PageResponse<crate::Matched> {
    let query = Query::GrepFiles {
        patterns: patterns.iter().map(|pattern| pattern.to_string()).collect(),
        fold: Fold::Exact,
        prefix: "/shared/".into(),
        at: None,
        count,
        page,
    };
    let Reply::Matched { files, .. } = ask(host, query).unwrap() else {
        panic!("a grep for files answers Matched")
    };
    files
}

type Seen = (String, u64, String, Vec<u32>);

fn seen(hits: Vec<PatternHit>) -> Vec<Seen> {
    hits.into_iter()
        .map(|hit| (hit.path, hit.line, hit.text, hit.patterns))
        .collect()
}

fn hit(path: &str, line: u64, text: &str, patterns: &[u32]) -> Seen {
    (path.to_owned(), line, text.to_owned(), patterns.to_vec())
}

#[test]
fn each_hit_names_the_patterns_its_line_holds_and_ascii_letters_fold_on_ask() {
    let host = host();
    let text = "Alpha beta\nGAMMA\nalpha and gamma\nÄRGER\n";
    commit(&host, ada(), None, vec![put(&host, "/shared/a.md", text)]).unwrap();
    let patterns = ["alpha", "gamma", "ärger"];
    let exact = grep_any(&host, &patterns, Fold::Exact, PageRequest::first(10));
    let both = hit("/shared/a.md", 3, "alpha and gamma", &[0, 1]);
    assert_eq!(seen(exact.items), std::slice::from_ref(&both));
    let folded = grep_any(&host, &patterns, Fold::Ascii, PageRequest::first(10));
    assert_eq!(
        seen(folded.items),
        [
            hit("/shared/a.md", 1, "Alpha beta", &[0]),
            hit("/shared/a.md", 2, "GAMMA", &[1]),
            both,
        ]
    );
}

#[test]
fn patterns_spanning_different_line_counts_give_a_hit_each_in_line_order_up_to_the_last_line() {
    let host = host();
    let call = "foo(\n  Bar)\nend bar";
    commit(
        &host,
        ada(),
        None,
        vec![put(&host, "/shared/call.rs", call)],
    )
    .unwrap();
    let patterns = ["bar", "FOO(\n  bar)", "foo"];
    let found = grep_any(&host, &patterns, Fold::Ascii, PageRequest::first(10));
    assert_eq!(
        seen(found.items),
        [
            hit("/shared/call.rs", 1, "foo(", &[2]),
            hit("/shared/call.rs", 1, "foo(\n  Bar)", &[1]),
            hit("/shared/call.rs", 2, "  Bar)", &[0]),
            hit("/shared/call.rs", 3, "end bar", &[0]),
        ]
    );
}

#[test]
fn a_grep_for_no_pattern_or_an_empty_one_is_refused() {
    let host = host();
    for patterns in [Vec::new(), vec!["x".to_owned(), String::new()]] {
        let query = Query::GrepAny {
            patterns,
            fold: Fold::Exact,
            prefix: "/".into(),
            at: None,
            page: PageRequest::first(1),
        };
        assert_eq!(ask(&host, query).unwrap_err().code, code::INVALID_INPUT);
    }
}

#[test]
fn pages_of_several_patterns_resume_inside_a_file_without_losing_or_repeating_a_hit() {
    let host = host();
    let hay = "hay hay hay hay\n";
    let lines_a_chunk = CHUNK_SIZE as usize / hay.len();
    let mut big = hay.repeat(lines_a_chunk - 2);
    big.push_str(&format!("{:>31}\n", "Alpha"));
    big.push_str("BETA\n");
    big.push_str(&hay.repeat(1000));
    big.push_str("a Needle past the first chunk\n");
    big.push_str(&hay.repeat(lines_a_chunk));
    big.push_str("needle\n");
    let mut last = hay.repeat(lines_a_chunk + 7);
    last.push_str("the NEEDLE at the end");
    let files = [
        ("/shared/big/a", big),
        ("/shared/big/b", "one needle\nalpha\nbeta\n".to_owned()),
        ("/shared/big/c", last),
        ("/shared/big/d", "ends in alpha".to_owned()),
        ("/shared/big/e", "beta opens the next file\n".to_owned()),
    ];
    let changes = files
        .iter()
        .map(|(path, text)| put(&host, path, text))
        .collect();
    commit(&host, ada(), None, changes).unwrap();
    let patterns = ["needle", "alpha\nbeta"];
    let mut expected = Vec::new();
    for (path, text) in &files {
        let lines: Vec<&str> = text.split('\n').collect();
        for start in 0..lines.len() {
            for span in [1, 2] {
                let Some(window) = lines.get(start..start + span) else {
                    continue;
                };
                let joined = window.join("\n");
                let lower = joined.to_ascii_lowercase();
                let held: Vec<u32> = (0..patterns.len() as u32)
                    .filter(|index| {
                        let pattern = patterns[*index as usize];
                        pattern.split('\n').count() == span && lower.contains(pattern)
                    })
                    .collect();
                if !held.is_empty() {
                    expected.push(hit(path, start as u64 + 1, &joined, &held));
                }
            }
        }
    }
    let mut found = Vec::new();
    let mut pages = Vec::new();
    let mut page = PageRequest::first(50);
    loop {
        let hits = grep_any(&host, &patterns, Fold::Ascii, page);
        pages.push(hits.items.len());
        found.extend(seen(hits.items));
        let Some(next) = hits.next else {
            break;
        };
        page = PageRequest::resume(Some(next), 50);
    }
    assert!(
        pages.len() > 2 && pages[0] < expected.len(),
        "pages of {pages:?} hits"
    );
    assert_eq!(found, expected);
}

#[test]
fn a_page_of_hits_stops_at_its_limit_inside_a_file_and_the_next_starts_at_the_hit_past_it() {
    let host = host();
    let changes = vec![
        put(&host, "/shared/a.md", "needle 1\nhay\nneedle 2\nneedle 3\n"),
        put(&host, "/shared/b.md", "needle 4\n"),
    ];
    commit(&host, ada(), None, changes).unwrap();
    let first = grep_any(&host, &["needle"], Fold::Exact, PageRequest::first(2));
    let (a, b) = ("/shared/a.md", "/shared/b.md");
    let held = [hit(a, 1, "needle 1", &[0]), hit(a, 3, "needle 2", &[0])];
    assert_eq!(seen(first.items), held);
    let rest = grep_any(
        &host,
        &["needle"],
        Fold::Exact,
        PageRequest::resume(first.next, 2),
    );
    let held = [hit(a, 4, "needle 3", &[0]), hit(b, 1, "needle 4", &[0])];
    assert_eq!(seen(rest.items), held);
    assert_eq!(rest.next, None);
}

fn commit_elsewhere(host: &MockHost, path: &str) {
    commit(host, ada(), None, vec![put(host, path, "hay\n")]).unwrap();
}

#[test]
fn a_walk_goes_on_past_a_commit_made_between_two_of_its_pages() {
    let host = host();
    let (a, b) = ("/shared/a.md", "/shared/b.md");
    let changes = vec![
        put(&host, a, "needle 1\nneedle 2\n"),
        put(&host, b, "needle 3\n"),
    ];
    commit(&host, ada(), None, changes).unwrap();

    let first = grep_any(&host, &["needle"], Fold::Exact, PageRequest::first(1));
    commit_elsewhere(&host, "/shared/c.md");
    let rest = PageRequest::resume(first.next, 5);
    let rest = grep_any(&host, &["needle"], Fold::Exact, rest);
    let held = [hit(a, 2, "needle 2", &[0]), hit(b, 1, "needle 3", &[0])];
    assert_eq!(seen(rest.items), held);

    let first = grep_files(&host, &["needle"], false, PageRequest::first(1));
    commit_elsewhere(&host, "/shared/d.md");
    let rest = PageRequest::resume(first.next, 5);
    let rest = grep_files(&host, &["needle"], false, rest);
    assert_eq!(
        rest.items
            .into_iter()
            .map(|file| file.path)
            .collect::<Vec<_>>(),
        [b]
    );

    type Walk = fn(PageRequest) -> Query;
    let list: Walk = |page| Query::List {
        path: "/shared".into(),
        at: None,
        page,
    };
    let find: Walk = |page| Query::Find {
        prefix: "/shared/".into(),
        at: None,
        page,
    };
    let walks = [
        (list, "/shared/2.md", "/shared/x.md"),
        (find, "/shared/1.md", "/shared/y.md"),
    ];
    for (walk, behind, ahead) in walks {
        let read = |page| {
            let Reply::Listing { snapshot, entries } = ask(&host, walk(page)).unwrap() else {
                panic!("a walk of paths answers Listing")
            };
            let paths: Vec<String> = entries.items.into_iter().map(|entry| entry.path).collect();
            (snapshot, paths, entries.next)
        };
        let (before, _, next) = read(PageRequest::first(3));
        commit_elsewhere(&host, behind);
        commit_elsewhere(&host, ahead);
        let (after, rest, _) = read(PageRequest::resume(next, 100));
        assert_ne!(before, after);
        assert!(rest.contains(&ahead.to_owned()), "{rest:?}");
        assert!(!rest.contains(&behind.to_owned()), "{rest:?}");
    }
}

#[test]
fn a_file_a_page_stopped_inside_is_read_again_from_its_start_once_it_holds_other_contents() {
    let host = host();
    let path = "/shared/a.md";
    let text = "needle 1\nneedle 2\n";
    let old = commit(&host, ada(), None, vec![put(&host, path, text)]).unwrap();
    let first = grep_any(&host, &["needle"], Fold::Exact, PageRequest::first(1));
    let text = "a line above\nneedle 1\nneedle 2\n";
    commit(&host, ada(), Some(old), vec![put(&host, path, text)]).unwrap();
    let rest = PageRequest::resume(first.next, 5);
    let rest = grep_any(&host, &["needle"], Fold::Exact, rest);
    let held = [
        hit(path, 2, "needle 1", &[0]),
        hit(path, 3, "needle 2", &[0]),
    ];
    assert_eq!(seen(rest.items), held);
}

#[test]
fn grep_files_answers_each_path_once_or_with_its_count_a_limit_of_files_a_page() {
    let host = host();
    let changes = vec![
        put(&host, "/shared/a.md", "needle\nneedle\n"),
        put(&host, "/shared/b.md", "hay\n"),
        put(&host, "/shared/c.md", "a needle\n"),
        put(&host, "/shared/d.md", "needle needle\nneedle\n"),
    ];
    commit(&host, ada(), None, changes).unwrap();
    let file = |path: &str, hits: Option<u64>| crate::Matched {
        path: path.to_owned(),
        hits,
    };
    let paths = grep_files(&host, &["needle"], false, PageRequest::first(2));
    let held = [file("/shared/a.md", None), file("/shared/c.md", None)];
    assert_eq!(paths.items, held);
    let rest = grep_files(
        &host,
        &["needle"],
        false,
        PageRequest::resume(paths.next, 2),
    );
    assert_eq!(rest.items, [file("/shared/d.md", None)]);
    assert_eq!(rest.next, None);
    let counts = grep_files(&host, &["needle"], true, PageRequest::first(10));
    let held = [
        file("/shared/a.md", Some(2)),
        file("/shared/c.md", Some(1)),
        file("/shared/d.md", Some(2)),
    ];
    assert_eq!(counts.items, held);
}
