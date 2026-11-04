//! File previews reflect current file metadata and retain missing references.
use super::*;

#[test]
fn link_previews_page_metadata_without_reading_file_contents() {
    let host = host();
    commit(
        &host,
        ada(),
        None,
        vec![put(&host, "/shared/demo.txt", "abc")],
    )
    .unwrap();
    let paths = vec![
        vec!["shared".into(), "demo.txt".into()],
        vec!["shared".into(), "missing".into()],
    ];
    let Reply::LinkPreviews(first) = ask(
        &host,
        Query::LinkPreviews {
            paths: paths.clone(),
            page: PageRequest::default(),
        },
    )
    .unwrap() else {
        panic!("preview")
    };
    assert_eq!(first.items[0].1.as_deref(), Some("demo.txt · 3 bytes"));
    let Reply::LinkPreviews(second) = ask(
        &host,
        Query::LinkPreviews {
            paths,
            page: PageRequest::resume(first.next, 1),
        },
    )
    .unwrap() else {
        panic!("preview")
    };
    assert!(second.items[0].1.is_none());
    assert!(second.next.is_none());
}

fn previewed(host: &MockHost, path: &[&str], lines: u64) -> Option<::program::preview::Preview> {
    let path = path.iter().map(|segment| segment.to_string()).collect();
    let Reply::LinkPreview(preview) = ask(host, Query::LinkPreview { path, lines }).unwrap() else {
        panic!("preview")
    };
    preview
}

#[test]
fn a_link_preview_is_a_page_for_html_the_first_lines_of_text_and_null_where_nothing_is() {
    use ::program::preview::PreviewBody;
    let host = host();
    let changes = vec![
        put(&host, "/shared/board.html", "<p>hi</p>"),
        put(&host, "/shared/notes.md", "one\ntwo\nthree\nfour"),
        put(&host, "/shared/raw.bin", "a\0b"),
    ];
    commit(&host, ada(), None, changes).unwrap();
    let page = previewed(&host, &["shared", "board.html"], 3).unwrap();
    assert_eq!(page.body, PreviewBody::Page);
    assert_eq!(page.title, "board.html");
    let text = previewed(&host, &["shared", "notes.md"], 2).unwrap();
    let lines = vec!["one".to_owned(), "two".to_owned()];
    assert_eq!(text.body, PreviewBody::Lines { first: 1, lines });
    let binary = previewed(&host, &["shared", "raw.bin"], 2).unwrap();
    assert_eq!(binary.body, PreviewBody::Nothing);
    let folder = previewed(&host, &["shared"], 2).unwrap();
    assert_eq!(folder.body, PreviewBody::Nothing);
    assert!(previewed(&host, &["shared", "missing"], 2).is_none());
}
