//! What links_found answers of pages: every page named so before any that says so, of the reader's
//! own and the shared ones, and one kept in a Personal Workspace for its keeper alone.
use ::program::MockHost;

use crate::tests_kept::{ORTHORY, TECH, ask, beside_a_workspace, orthory_keeps_page_seven, send};
use crate::*;

fn page(host: &MockHost, page: PageId, of: (u64, Place), title: &str, text: &str) {
    page_with(host, page, of, title, (Kind::Paragraph, text));
}

fn page_with(host: &MockHost, page: PageId, of: (u64, Place), title: &str, block: (Kind, &str)) {
    let ((who, place), (kind, text)) = (of, block);
    let made = Op::CreatePage {
        page,
        place,
        parent: None,
        title: title.into(),
    };
    send(host, who, made).unwrap();
    let block = BlockEdit::Insert {
        block: 1,
        parent: None,
        after: None,
        kind,
        text: text.into(),
        marks: Vec::new(),
    };
    let written = Op::Edit {
        page,
        tag: 0,
        edits: vec![block],
    };
    send(host, who, written).unwrap();
}

fn links(host: &MockHost, who: u64, text: &str, limit: u64) -> Vec<[String; 3]> {
    let mut links = Vec::new();
    let mut after = None;
    loop {
        let asked = Query::LinksFound(::store::found::LinksFound {
            text: text.into(),
            page: PageRequest::resume(after, limit),
        });
        let Reply::LinksFound(page) = ask(host, who, asked).unwrap() else {
            panic!("LinksFound answers links");
        };
        let found = page.items.iter().map(|link| link.read().unwrap());
        links.extend(found.map(|link| [link.address, link.name, link.beside]));
        after = page.next;
        if after.is_none() {
            return links;
        }
    }
}

fn row(tail: &[&str], name: &str, beside: &str) -> [String; 3] {
    let address = ducklink::path(PROGRAM, tail).unwrap();
    [address, name.to_owned(), beside.to_owned()]
}

#[test]
fn every_page_named_so_comes_before_any_that_says_so_in_the_readers_own_and_the_shared() {
    let host = beside_a_workspace(orthory_keeps_page_seven);
    let (own, shared) = (Place::Home(TECH), Place::Shared);
    page(&host, 1, (TECH, own.clone()), "Launch plan", "nothing");
    page(&host, 2, (TECH, own), "Notes", "before the launch\nwe test");
    page(&host, 3, (TECH, shared.clone()), "Launch day", "the launch");
    page(&host, 4, (TECH, shared), "", "the launch itself");
    let theirs = Place::Home(ORTHORY);
    page(&host, 5, (ORTHORY, theirs), "Launch gifts", "nothing");
    let expected = [
        row(&["1"], "Launch plan", ""),
        row(&["3"], "Launch day", ""),
        row(&["2", "1"], "…launch we test", "Notes"),
        row(&["4", "1"], "…launch itself", UNTITLED),
    ];
    for limit in [1, 2, 20] {
        assert_eq!(links(&host, TECH, "launch", limit), expected, "{limit}");
    }
    assert!(links(&host, TECH, "->", 20).is_empty());
}

#[test]
fn a_page_found_by_what_a_screen_on_it_is_written_in_goes_by_its_title() {
    let host = beside_a_workspace(orthory_keeps_page_seven);
    let screen = r#"{"root":{"type":"Text","props":{"text":"the launch"}}}"#;
    let lang = "json-render".to_owned();
    let drawn = (Kind::Code { lang }, screen);
    page_with(&host, 1, (TECH, Place::Shared), "Countdown", drawn);
    let lang = "json".to_owned();
    let code = (Kind::Code { lang }, r#""launch": true"#);
    page_with(&host, 2, (TECH, Place::Shared), "Settings", code);
    let expected = [
        row(&["1", "1"], "Countdown", ""),
        row(&["2", "1"], "\"launch\": true", "Settings"),
    ];
    assert_eq!(links(&host, TECH, "launch", 20), expected);
}

#[test]
fn a_page_kept_in_a_personal_workspace_is_found_by_its_keeper_alone() {
    let host = beside_a_workspace(orthory_keeps_page_seven);
    page(&host, 7, (ORTHORY, Place::Shared), "Gifts", "for whom");
    let kept = [row(&["7"], "Gifts", "")];
    assert_eq!(links(&host, ORTHORY, "gift", 20), kept);
    assert!(links(&host, TECH, "gift", 20).is_empty());
    assert!(links(&host, TECH, "whom", 20).is_empty());
}
