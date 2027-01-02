//! Links and copies made from Files' own screens, under a pointer and a finger: where each goes unless
//! another path is typed, how a link looks and what it opens, what one that leads nowhere says, and
//! that nothing is ever written over.
use files::NodeRow;

use super::desktop::{held, items, right_press};
use super::*;
use crate::words;

const HOME: &str = "/home/dev";
const NOTES_AT: &str = "/home/dev/notes.txt";

fn press(cx: &mut TestAppContext, id: &str) {
    cx.simulate_click(id);
    cx.run_until_parked();
}

fn at_home(net: &Network) -> TestAppContext {
    let mut cx = linked(net);
    press(&mut cx, "files/place/home");
    cx
}

fn from_the_row(cx: &mut TestAppContext, name: &str, item: &str) {
    right_press(cx, &format!("files/entry/{name}"));
    press(cx, &format!("files/menu/{item}"));
}

pub(super) fn hold(cx: &mut TestAppContext, name: &str) {
    cx.simulate_aux_click(&format!("files/entry/{name}"));
    cx.run_until_parked();
}

fn row_at(net: &Network, folder: &str, path: &str) -> Option<NodeRow> {
    let asked = files::Query::Listing {
        path: folder.into(),
        page: files::PageRequest::every(),
    };
    let Ok(files::Reply::Rows(page)) = net.query(files::PROGRAM, &asked) else {
        panic!("files lists {folder}")
    };
    let mut rows = page.items.into_iter();
    rows.find(|row| row.path == path).map(|row| row.node)
}

fn links(net: &Network, folder: &str, path: &str) -> Option<String> {
    match row_at(net, folder, path)? {
        NodeRow::Symlink { target } => Some(target),
        other => panic!("{path} is no link: {other:?}"),
    }
}

pub(super) fn link(path: &str, target: &str) -> Change {
    Change::Symlink {
        path: path.into(),
        target: target.into(),
    }
}

#[test]
fn a_link_to_a_file_is_made_from_its_row_reads_as_one_and_opens_the_file() {
    let net = seeded();
    let mut cx = at_home(&net);
    from_the_row(&mut cx, "notes.txt", "make-link");
    assert!(cx.has_text("Make a link to notes.txt"), "{:?}", cx.texts());
    press(&mut cx, "files/write/submit");
    let made = links(&net, HOME, "/home/dev/notes link.txt");
    assert_eq!(made.as_deref(), Some(NOTES_AT));
    let said = "Done: Link /home/dev/notes link.txt to /home/dev/notes.txt";
    assert!(cx.has_text(said), "{:?}", cx.texts());
    let row = cx.interactivity("files/entry/notes link.txt");
    let aloud = row.aria.label.as_ref().map(ToString::to_string);
    let aloud = aloud.unwrap_or_default();
    assert!(aloud.contains("Link to /home/dev/notes.txt"), "{aloud}");
    assert!(shows(&cx, "notes link.txt → /home/dev/notes.txt"));
    assert!(cx.has_text("Link"), "its kind: {:?}", cx.texts());
    press(&mut cx, "files/entry/notes link.txt");
    assert!(cx.has_text(NOTES), "{:?}", cx.texts());
}

#[test]
fn a_link_to_a_folder_is_made_from_its_row_and_opens_the_folder() {
    let net = seeded();
    let mut cx = at_home(&net);
    from_the_row(&mut cx, "docs", "make-link");
    press(&mut cx, "files/write/submit");
    let made = links(&net, HOME, "/home/dev/docs link");
    assert_eq!(made.as_deref(), Some("/home/dev/docs"));
    press(&mut cx, "files/entry/docs link");
    assert!(cx.has_text("plan.md"), "{:?}", cx.texts());
}

#[test]
fn a_finger_makes_a_link_from_the_files_page_and_deletes_it_from_its_row() {
    let net = seeded();
    let mut cx = phone(&net);
    press(&mut cx, "files/place/home");
    press(&mut cx, "files/entry/notes.txt");
    press(&mut cx, "files/actions");
    press(&mut cx, "files/begin/make-link");
    press(&mut cx, "files/write/submit");
    let path = "/home/dev/notes link.txt";
    assert_eq!(links(&net, HOME, path).as_deref(), Some(NOTES_AT));
    cx.simulate_back();
    cx.run_until_parked();
    assert!(
        cx.has_text("Link to /home/dev/notes.txt"),
        "{:?}",
        cx.texts()
    );
    hold(&mut cx, "notes link.txt");
    assert!(cx.find("files/menu/make-link").is_none(), "of a link");
    press(&mut cx, "files/menu/remove");
    let only_the_link = words::removes(path, crate::write::Thing::Link);
    assert!(cx.has_text(&only_the_link), "{:?}", cx.texts());
    press(&mut cx, "files/write/submit");
    assert_eq!(row_at(&net, HOME, path), None);
    assert_eq!(held(&net, NOTES_AT), NOTES.as_bytes());
}

#[test]
fn a_phone_makes_and_opens_a_link_to_a_folder_from_its_row() {
    let net = seeded();
    let mut cx = phone(&net);
    press(&mut cx, "files/place/home");
    hold(&mut cx, "docs");
    press(&mut cx, "files/menu/make-link");
    press(&mut cx, "files/write/submit");
    assert!(cx.has_text("Link to /home/dev/docs"), "{:?}", cx.texts());
    press(&mut cx, "files/entry/docs link");
    assert!(cx.has_text("plan.md"), "{:?}", cx.texts());
}

#[test]
fn a_held_row_offers_what_a_right_press_on_it_does_and_back_closes_it() {
    let net = seeded();
    let mut pointed = at_home(&net);
    right_press(&mut pointed, "files/entry/notes.txt");
    let offered = items(&pointed);
    let mut cx = opened_as(&net, on_a_chain(&net), true);
    press(&mut cx, "files/place/home");
    hold(&mut cx, "notes.txt");
    for item in offered {
        let item = format!("files/menu/{item}");
        assert!(cx.find(&item).is_some(), "{item}: {:?}", cx.texts());
    }
    cx.simulate_back();
    cx.run_until_parked();
    assert!(cx.find("files/menu/open").is_none(), "{:?}", cx.texts());
    assert!(cx.find("files/entry/notes.txt").is_some(), "the list stays");
}

#[test]
fn what_another_keeps_to_themselves_is_linked_and_copied_into_the_readers_home() {
    for (item, path) in [
        ("make-link", "/home/dev/diary.txt"),
        ("make-copy", "/home/dev/diary.txt"),
    ] {
        let net = seeded();
        let mut cx = linked(&net);
        press(&mut cx, "files/place/everything");
        press(&mut cx, "files/entry/home");
        press(&mut cx, "files/entry/ada");
        from_the_row(&mut cx, "diary.txt", item);
        press(&mut cx, "files/write/submit");
        assert_eq!(held(&net, path), b"dear diary", "{item}: {:?}", cx.texts());
    }
}

#[test]
fn a_copy_holds_what_the_file_holds_now_and_the_next_one_has_a_name_of_its_own() {
    let net = seeded();
    let mut cx = at_home(&net);
    from_the_row(&mut cx, "notes.txt", "make-copy");
    let newer = vec![put(&net, NOTES_AT, b"newer")];
    commit(&net, net.me(), "Write on", newer);
    press(&mut cx, "files/write/submit");
    assert_eq!(held(&net, "/home/dev/notes copy.txt"), b"newer");
    let said = "Done: Copy /home/dev/notes.txt to /home/dev/notes copy.txt";
    assert!(cx.has_text(said), "{:?}", cx.texts());
    from_the_row(&mut cx, "notes.txt", "make-copy");
    press(&mut cx, "files/write/submit");
    assert_eq!(held(&net, "/home/dev/notes copy 2.txt"), b"newer");
}

#[test]
fn an_empty_file_is_copied_too() {
    let net = seeded();
    let empty = vec![put(&net, "/home/dev/empty.txt", b"")];
    commit(&net, net.me(), "Nothing yet", empty);
    let mut cx = at_home(&net);
    from_the_row(&mut cx, "empty.txt", "make-copy");
    press(&mut cx, "files/write/submit");
    assert_eq!(held(&net, "/home/dev/empty copy.txt"), b"");
}

#[test]
fn what_went_meanwhile_is_neither_linked_nor_copied() {
    for item in ["make-link", "make-copy"] {
        let net = seeded();
        let mut cx = at_home(&net);
        from_the_row(&mut cx, "notes.txt", item);
        let gone = Change::Remove {
            path: NOTES_AT.into(),
        };
        let stood = commit(&net, net.me(), "Away", vec![gone]);
        press(&mut cx, "files/write/submit");
        let said = words::not_there(NOTES_AT);
        assert!(shows(&cx, &said), "{item}: {:?}", cx.texts());
        assert_eq!(head(&net), Some(stood), "{item}");
    }
}

#[test]
fn a_link_or_a_copy_never_goes_over_what_is_there_and_makes_the_folders_it_names() {
    for item in ["make-link", "make-copy"] {
        let net = seeded();
        let mut cx = at_home(&net);
        from_the_row(&mut cx, "notes.txt", item);
        let stood = head(&net);
        cx.simulate_input("files/write/name", "/home/dev/docs/plan.md");
        press(&mut cx, "files/write/submit");
        let taken = "A file of this name is here";
        assert!(cx.has_text(taken), "{item}: {:?}", cx.texts());
        cx.simulate_input("files/write/name", NOTES_AT);
        press(&mut cx, "files/write/submit");
        assert!(cx.has_text(say!(it_is_at_that_path)), "{item}");
        assert_eq!(head(&net), stood, "{item}");
        cx.simulate_input("files/write/name", "/home/dev/new/one.txt");
        press(&mut cx, "files/write/submit");
        assert_eq!(held(&net, "/home/dev/new/one.txt"), NOTES.as_bytes());
    }
}

#[test]
fn a_link_that_leads_nowhere_says_so_in_its_row_and_on_its_page() {
    let net = seeded();
    let (path, target) = ("/home/dev/old", "/home/dev/gone.txt");
    commit(&net, net.me(), "Point", vec![link(path, target)]);
    let mut cx = at_home(&net);
    assert!(cx.has_text(say!(broken_link)), "{:?}", cx.texts());
    press(&mut cx, "files/entry/old");
    assert!(cx.has_text(target), "{:?}", cx.texts());
    assert!(cx.has_text(say!(nothing_is_there)), "{:?}", cx.texts());
    assert!(!shows(&cx, "bytes"), "a link has no size: {:?}", cx.texts());
    let mut cx = phone(&net);
    press(&mut cx, "files/place/home");
    let said = "Broken link to /home/dev/gone.txt";
    assert!(cx.has_text(said), "{:?}", cx.texts());
    commit(&net, net.me(), "Back", vec![put(&net, target, b"back")]);
    press(&mut cx, "files/entry/docs");
    cx.simulate_back();
    cx.run_until_parked();
    let said = "Link to /home/dev/gone.txt";
    assert!(cx.has_text(said), "{:?}", cx.texts());
}

#[test]
fn links_that_lead_in_a_circle_are_broken_and_the_folder_still_lists() {
    let net = seeded();
    let links = vec![
        link("/home/dev/one", "/home/dev/two"),
        link("/home/dev/two", "/home/dev/one"),
        link("/home/dev/three", NOTES_AT),
    ];
    commit(&net, net.me(), "Round and round", links);
    let mut cx = phone(&net);
    press(&mut cx, "files/place/home");
    for said in [
        "Broken link to /home/dev/two",
        "Broken link to /home/dev/one",
        "Link to /home/dev/notes.txt",
    ] {
        assert!(cx.has_text(said), "{said}: {:?}", cx.texts());
    }
}

#[test]
fn a_link_that_leads_in_a_circle_can_be_renamed_or_removed_without_following_it() {
    let (one, two) = ("/home/dev/one", "/home/dev/two");
    for item in ["rename", "remove"] {
        let net = seeded();
        let circle = vec![link(one, two), link(two, one)];
        commit(&net, net.me(), "Round and round", circle);
        let mut cx = at_home(&net);
        from_the_row(&mut cx, "one", item);
        let to = "/home/dev/tw";
        if item == "rename" {
            cx.simulate_input("files/write/name", two);
            press(&mut cx, "files/write/submit");
            assert!(
                cx.has_text(say!(link_of_this_name_is_here)),
                "{:?}",
                cx.texts()
            );
            cx.simulate_input("files/write/name", to);
        }
        press(&mut cx, "files/write/submit");
        assert_eq!(row_at(&net, HOME, one), None, "{item}: {:?}", cx.texts());
        assert_eq!(links(&net, HOME, two).as_deref(), Some(one));
        assert_eq!(
            links(&net, HOME, to).as_deref(),
            (item == "rename").then_some(two)
        );
    }
}

#[test]
fn a_link_changed_into_a_circle_during_delete_needs_a_second_press() {
    let net = seeded();
    let path = "/home/dev/one";
    commit(&net, net.me(), "Link", vec![link(path, NOTES_AT)]);
    let mut cx = at_home(&net);
    from_the_row(&mut cx, "one", "remove");
    let changed = commit(&net, net.me(), "Circle", vec![link(path, path)]);
    press(&mut cx, "files/write/submit");
    assert_eq!(head(&net), Some(changed));
    assert!(
        shows(&cx, "changed one after you opened this"),
        "{:?}",
        cx.texts()
    );
    press(&mut cx, "files/write/submit");
    assert_eq!(row_at(&net, HOME, path), None, "{:?}", cx.texts());
    assert_eq!(held(&net, NOTES_AT), NOTES.as_bytes());
}

#[test]
fn no_link_is_offered_to_a_link_or_to_what_the_network_started_with() {
    let net = seeded();
    let mut cx = linked(&net);
    press(&mut cx, "files/place/shared");
    assert!(cx.find("files/begin/make-link").is_none());
    right_press(&mut cx, "files/entry/latest");
    assert_eq!(items(&cx), ["open", "copy-link", "rename", "remove"]);
}

#[test]
fn a_files_page_says_who_changed_it_last() {
    let net = seeded();
    let mut cx = at_home(&net);
    press(&mut cx, "files/entry/notes.txt");
    assert!(shows(&cx, "Changed by dev, "), "{:?}", cx.texts());
    let mut cx = phone(&net);
    press(&mut cx, "files/place/shared");
    press(&mut cx, "files/entry/readme.txt");
    assert!(cx.has_text(say!(last_change)), "{:?}", cx.texts());
    assert!(shows(&cx, "ada · "), "{:?}", cx.texts());
}
