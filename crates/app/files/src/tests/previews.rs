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
    let demo = vec!["shared".to_owned(), "demo.txt".to_owned()];
    let missing = vec!["shared".to_owned(), "missing".to_owned()];
    let paths = [missing.clone(), demo.clone()];
    for limit in [1, 20] {
        assert_eq!(
            conformance::labels::read::<Files>(&host, MockHost::env(PROGRAM), &paths, limit),
            vec![
                (demo.clone(), Some("demo.txt · 3 bytes".to_owned())),
                (missing.clone(), None),
            ]
        );
    }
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
