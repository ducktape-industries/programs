//! Finding by name as a person does it, typing in the field over the pages: what comes up, where it
//! looks, what Back and clearing the field return to, under a pointer and a finger alike.
use view::methods::{HostNavigate, HostReturn, Navigation};

use super::*;
use crate::finding::{Asked, FIELD};
use crate::state::{ROOT, Route};
use crate::words;

const SCREENS: &str = "/shared/screens";
pub(crate) const A_SHOT: &str = "files/found//shared/screens/Screenshot 20261224 0915.png";

fn shot(day: u32, minute: u32) -> String {
    format!("Screenshot 202612{day} 09{minute:02}.png")
}

pub(crate) fn with_shots() -> Network {
    let net = seeded();
    let picture = png_of(1280, 800);
    let mut shots: Vec<Change> = (1..60)
        .map(|at| shot(20 + at / 12, at % 12 * 5))
        .map(|name| put(&net, &format!("{SCREENS}/{name}"), &picture))
        .collect();
    let others = [
        "screens/phone/Home 1224.png",
        "screens/phone/Files 1224.png",
        "design/Files 1224.grida",
        "notes/meeting-1224.md",
    ];
    shots.extend(others.map(|path| put(&net, &format!("/shared/{path}"), &picture)));
    commit(&net, net.me(), "Keep the screenshots", shots);
    net
}

fn press(cx: &mut TestAppContext, id: &str) {
    cx.simulate_click(id);
    cx.run_until_parked();
}

fn types(cx: &mut TestAppContext, text: &str) {
    cx.simulate_input(FIELD, text);
    cx.run_until_parked();
}

fn window_history(cx: &TestAppContext) -> Vec<Vec<u8>> {
    let mut places = vec![Vec::new()];
    for step in cx.host().requests::<HostNavigate>() {
        match step {
            Navigation::Visit(place) => places.push(place),
            Navigation::Replace(place) => {
                let earlier = places.iter().position(|visit| *visit == place);
                places.truncate(earlier.unwrap_or(places.len() - 1));
                places.push(place);
            }
            Navigation::Back | Navigation::Done => panic!("Files only names places"),
        }
    }
    places
}

fn goes_back(cx: &mut TestAppContext, touch: bool) {
    match touch {
        true => cx.simulate_back(),
        false => {
            let mut places = window_history(cx);
            places.pop();
            returns_to(cx, places.pop().expect("a page before this one"));
        }
    }
    cx.run_until_parked();
}

fn returns_to(cx: &mut TestAppContext, place: Vec<u8>) {
    cx.host().stream::<HostReturn>().send(place);
    cx.run_until_parked();
}

fn stands_at(cx: &TestAppContext) -> Vec<u8> {
    window_history(cx).pop().expect("the page shown")
}

fn in_the_screens_folder(touch: bool) -> TestAppContext {
    let net = with_shots();
    let mut cx = opened_as(&net, net.session(), touch);
    if !touch {
        cx.simulate_resize(1280., 800.);
        cx.run_until_parked();
    }
    press(&mut cx, "files/place/shared");
    press(&mut cx, "files/entry/screens");
    cx
}

fn is_in_the_folder(cx: &TestAppContext) -> bool {
    cx.has_text(&shot(20, 5)) & !shows(cx, say!(everywhere))
}

#[test]
fn part_of_a_name_finds_it_in_the_folder_and_below_and_everywhere_finds_the_rest() {
    for touch in [false, true] {
        let mut cx = in_the_screens_folder(touch);
        types(&mut cx, "1224");
        assert!(cx.has_text("Home 1224.png"), "{:?}", cx.texts());
        assert!(!cx.has_text(&shot(20, 5)), "{:?}", cx.texts());
        assert!(!cx.has_text("meeting-1224.md"), "it is in another folder");
        press(&mut cx, "files/find/everywhere");
        assert!(cx.has_text("meeting-1224.md"), "{:?}", cx.texts());
        assert!(cx.has_text("Home 1224.png"));
        press(&mut cx, "files/find/here");
        assert!(!cx.has_text("meeting-1224.md"), "{:?}", cx.texts());
    }
}

#[test]
fn from_the_places_it_looks_everywhere_and_offers_no_folder() {
    for touch in [false, true] {
        let net = with_shots();
        let mut cx = opened_as(&net, net.session(), touch);
        types(&mut cx, "eeting");
        assert!(cx.has_text("meeting-1224.md"), "{:?}", cx.texts());
        assert!(!cx.has_text(say!(everywhere)));
    }
}

#[test]
fn back_returns_to_the_folder_however_many_letters_were_typed() {
    for touch in [false, true] {
        let mut cx = in_the_screens_folder(touch);
        for text in ["1", "12", "122", "1224"] {
            types(&mut cx, text);
        }
        assert!(!is_in_the_folder(&cx));
        goes_back(&mut cx, touch);
        assert!(is_in_the_folder(&cx), "touch {touch}: {:?}", cx.texts());
    }
}

#[test]
fn an_emptied_field_leaves_what_was_found_and_so_does_its_button() {
    for touch in [false, true] {
        let mut cx = in_the_screens_folder(touch);
        types(&mut cx, "1224");
        types(&mut cx, "");
        assert!(is_in_the_folder(&cx), "touch {touch}: {:?}", cx.texts());
        types(&mut cx, "1224");
        assert!(cx.interactivity("files-find-clear").occlude);
        press(&mut cx, "files-find-clear");
        assert!(is_in_the_folder(&cx), "touch {touch}: {:?}", cx.texts());
    }
}

#[test]
fn a_search_the_window_returned_to_still_leaves_for_the_page_it_was_typed_on() {
    let typed_on: [&[&str]; 5] = [
        &[],
        &["files/place/everything"],
        &["files/place/shared", "files/entry/screens"],
        &["files/tab/history"],
        &["files/place/home", "files/entry/notes.txt"],
    ];
    for (touch, pages) in [(false, 5), (true, 3)] {
        for presses in &typed_on[..pages] {
            let net = with_shots();
            let mut cx = opened_as(&net, net.session(), touch);
            presses.iter().for_each(|id| press(&mut cx, id));
            let page = stands_at(&cx);
            types(&mut cx, "1224");
            let found = stands_at(&cx);
            assert_ne!(found, page);
            returns_to(&mut cx, Vec::new());
            returns_to(&mut cx, found.clone());
            assert_eq!(stands_at(&cx), found, "touch {touch}: {presses:?}");
            types(&mut cx, "");
            assert_eq!(stands_at(&cx), page, "touch {touch}: {presses:?}");
        }
    }
}

#[test]
fn a_search_is_told_from_its_visit_whatever_page_it_was_typed_on() {
    let pages = [
        Route::Places,
        Route::History,
        Route::Folder(ROOT.into()),
        Route::Folder("/history".into()),
        Route::Folder("/shared/two\nlines".into()),
        Route::File("/shared/notes.txt".into()),
        Route::File("/shared/two\nlines.txt".into()),
    ];
    for page in pages {
        for (everywhere, from_a_list) in
            [(false, false), (false, true), (true, false), (true, true)]
        {
            let found = Route::Found(Asked {
                typed_on: Box::new(page.clone()),
                everywhere,
                text: "shot 1224".into(),
            });
            let pages = Route::visited(&found.visit(from_a_list)).expect("a page of its own");
            assert_eq!(*pages.top(), found);
        }
    }
}

#[test]
fn a_search_goes_along_with_the_folder_it_was_typed_in() {
    let typed_on = |page: Route| {
        Route::Found(Asked {
            typed_on: Box::new(page),
            everywhere: false,
            text: "1224".into(),
        })
    };
    let folder = |path: &str| typed_on(Route::Folder(path.into()));
    let file = typed_on(Route::File("/shared/a/b.txt".into()));
    let moved = Change::Move {
        from: "/shared/a".into(),
        to: "/shared/z".into(),
    };
    let removed = |path: &str| Change::Remove { path: path.into() };
    assert_eq!(folder("/shared/a").after(&moved), Some(folder("/shared/z")));
    assert_eq!(folder("/shared/a").after(&removed("/shared/a")), None);
    assert_eq!(
        file.after(&removed("/shared/a/b.txt")),
        Some(folder("/shared/a")),
        "the file it was typed on is gone and its folder is not"
    );
}

#[test]
fn nothing_found_says_what_was_looked_for_and_where_else_to_look() {
    for touch in [false, true] {
        let mut cx = in_the_screens_folder(touch);
        types(&mut cx, "invoice");
        let said = words::nothing_named("invoice");
        assert!(cx.has_text(&said), "{:?}", cx.texts());
        assert!(cx.has_text(&words::not_named_so_in(SCREENS)));
        press(&mut cx, "files/find/everywhere");
        assert!(cx.has_text(&said));
        assert!(
            cx.has_text(say!(any_part_of_name_finds)),
            "{:?}",
            cx.texts()
        );
    }
}

#[test]
fn a_file_found_opens_beside_what_was_found() {
    let mut cx = in_the_screens_folder(false);
    types(&mut cx, "1224");
    press(&mut cx, A_SHOT);
    assert!(cx.has_text("Home 1224.png"), "{:?}", cx.texts());
    goes_back(&mut cx, false);
    assert!(cx.has_text("Home 1224.png"), "{:?}", cx.texts());
    goes_back(&mut cx, false);
    assert!(is_in_the_folder(&cx), "{:?}", cx.texts());
}

#[test]
fn a_folder_found_opens_and_back_returns_to_what_was_found() {
    for touch in [false, true] {
        let net = with_shots();
        let mut cx = opened_as(&net, net.session(), touch);
        types(&mut cx, "scree");
        press(&mut cx, "files/found//shared/screens");
        assert!(is_in_the_folder(&cx), "touch {touch}: {:?}", cx.texts());
        goes_back(&mut cx, touch);
        assert!(cx.has_text("screens"), "touch {touch}: {:?}", cx.texts());
        assert!(shows(&cx, "/shared"), "touch {touch}: {:?}", cx.texts());
    }
}
