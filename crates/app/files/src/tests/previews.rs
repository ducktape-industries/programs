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
