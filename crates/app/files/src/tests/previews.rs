//! File previews reflect current file metadata and retain missing references.
use store::things::Thing;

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

#[test]
fn a_label_says_a_size_and_a_count_as_files_own_screen_does() {
    let host = host();
    let recording = "a".repeat(35_104);
    let changes = vec![
        put(&host, "/shared/demos/copy.gif", &recording),
        put(&host, "/shared/plan.md", "one"),
    ];
    commit(&host, ada(), None, changes).unwrap();
    let said = |path: &[&str]| {
        let path: Vec<String> = path.iter().map(|segment| segment.to_string()).collect();
        let paths = [path];
        let mut labels =
            conformance::labels::read::<Files>(&host, MockHost::env(PROGRAM), &paths, 1);
        labels.remove(0).1.unwrap()
    };
    assert_eq!(said(&["shared", "demos", "copy.gif"]), "copy.gif · 34.3 KB");
    assert_eq!(said(&["shared", "demos"]), "shared/demos · 1 item");
    assert_eq!(said(&["shared"]), "shared · 2 items");
    assert_eq!(said(&["shared", "plan.md", "frame-1"]), "plan.md · 3 bytes");
    let captioned = |path: &[&str]| previewed(&host, path, 1).unwrap().caption;
    let recorded = captioned(&["shared", "demos", "copy.gif"]);
    assert_eq!(recorded, "/shared/demos/copy.gif · 34.3 KB");
    assert_eq!(captioned(&["shared", "demos"]), "Folder · 1 item");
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
    let inside = previewed(&host, &["shared", "notes.md", "frame-1"], 2).unwrap();
    assert_eq!(inside, text);
    assert!(previewed(&host, &["shared", "missing"], 2).is_none());
    assert!(previewed(&host, &["shared", "missing", "frame-1"], 2).is_none());
}

#[test]
fn a_link_is_called_by_what_stands_there_and_what_stood_there_and_is_gone_leaves_lists() {
    let host = host();
    let people = vec![profile(1, "ada"), profile(2, "bo")];
    host.identity(identity_contract::mock::Roster {
        keys: [(vec![2; 32], 2)].into(),
        ..people.into()
    });
    let changes = vec![
        put(&host, "/shared/board.html", "<title>Launch board</title>"),
        put(&host, "/shared/bare.html", "<p>hi</p>"),
        put(&host, "/shared/plan.canvas", "{}"),
        put(&host, "/shared/gone.md", "one"),
        put(&host, "/shared/drafts/one.md", "one"),
    ];
    let written = commit(&host, ada(), None, changes).unwrap();
    let remove = |path: &str| Change::Remove { path: path.into() };
    let gone = vec![remove("/shared/gone.md"), remove("/shared/drafts")];
    commit(&host, ada(), Some(written), gone).unwrap();
    let paths: [&[&str]; 9] = [
        &["shared", "board.html"],
        &["shared", "bare.html"],
        &["shared", "plan.canvas", "frame-1"],
        &["shared"],
        &["home", "bo"],
        &["shared", "gone.md"],
        &["shared", "drafts", "one.md"],
        &["shared", "coming.md"],
        &[],
    ];
    let named = |path: &[&str], title: &str| {
        Thing::named(path.iter().map(|step| step.to_string()).collect(), title)
    };
    let home = named(&["home", "bo"], "Home");
    let shared = named(&["shared"], "Shared").found();
    let expected = [
        Some(named(paths[0], "Launch board")),
        Some(named(paths[1], "bare.html").found()),
        Some(named(&["shared", "plan.canvas"], "plan.canvas").found()),
        Some(shared.clone()),
        Some(home.clone()),
        Some(named(paths[5], "gone.md").leaves_lists()),
        Some(named(paths[6], "one.md").leaves_lists()),
        None,
        Some(Thing::default()),
    ];
    let said = conformance::things::of::<Files>(&host, bo(), &paths);
    assert_eq!(said, expected);
    let listed = |reader| conformance::things::listed::<Files>(&host, reader, 1);
    assert_eq!(listed(bo()), [home, shared.clone()]);
    let nobody = MockHost::env(PROGRAM).signed(Vec::new(), None);
    assert_eq!(listed(nobody), [shared]);
}
