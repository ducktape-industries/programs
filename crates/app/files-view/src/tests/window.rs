//! Files in the window's history: every page it opens is a visit of its own, and the window's Back
//! and Forward lead to exactly that page, under a pointer and under a finger.
use view::methods::{HostNavigate, HostReturn, HostRoute, HostShowing, Navigation};

use super::*;
use crate::state::Route;

fn press(cx: &mut TestAppContext, id: &str) {
    cx.simulate_click(id);
    cx.run_until_parked();
}

fn last_step(cx: &TestAppContext) -> Option<Navigation> {
    cx.host().requests::<HostNavigate>().pop()
}

fn returned(cx: &mut TestAppContext, place: &[u8]) {
    cx.host().stream::<HostReturn>().send(place.to_vec());
    cx.run_until_parked();
    let stands = Navigation::Replace(place.to_vec());
    assert_eq!(last_step(cx), Some(stands), "Back stands in its visit");
}

fn page(cx: &TestAppContext) -> &'static str {
    let is_drawn = |id: &str| cx.find(id).is_some();
    let pages = [
        (is_drawn("files-snapshot"), "a snapshot"),
        (cx.has_text("read me"), "a file"),
        (is_drawn("files/entry/readme.txt"), "a folder"),
        (is_drawn("files/entry/shared"), "Everything"),
        (is_drawn("files-history"), "the history"),
        (is_drawn("files-places"), "Places"),
    ];
    let shown = pages.into_iter().find(|(is_shown, _)| *is_shown);
    let (_, page) = shown.unwrap_or_else(|| panic!("no page of Files: {:?}", cx.texts()));
    page
}

#[test]
fn an_earlier_record_says_what_will_open_before_the_price_list_is_pressed() {
    let net = unwritten();
    let path = "/shared/Office/December.csv";
    let save =
        |message, bytes: &[u8]| commit(&net, net.me(), message, vec![put(&net, path, bytes)]);
    save("Prices", b"Chair,85\nStool,60");
    let old = save("Foam price went up", b"Chair,85\nStool,65");
    save("Write December.csv", b"Chair,90\nStool,65");
    let visit = format!("/snapshot/{}", abi::hex(old.digest()));
    let row = "files/change:/shared/Office/December.csv";
    for (touch, history) in [(false, "files/tab/history"), (true, "files/place/history")] {
        for direct in [false, true] {
            let mut cx = if touch {
                phone(&net)
            } else {
                desktop_at(&net, 1440.)
            };
            if direct {
                returned(&mut cx, visit.as_bytes());
            } else {
                press(&mut cx, history);
                press(&mut cx, "files/snapshot/2");
            }
            assert!(cx.has_text("Foam price went up"));
            let texts = cx.texts();
            let at = |words: &str| texts.iter().position(|text| text == words).unwrap();
            assert!(at(say!(added_and_changed_items_open)) < at(path));
            let spoken = cx.interactivity(row).aria.label.as_deref().unwrap();
            assert!(spoken.contains(path));
            assert!(spoken.contains(say!(changed_in_text)));
            assert!(spoken.contains(say!(opens_current_contents)));
            press(&mut cx, row);
            assert!(shows(&cx, "Chair,90"), "{:?}", cx.texts());
            assert!(!shows(&cx, "Chair,85"));
        }
    }
}

#[test]
fn a_record_without_links_does_not_offer_to_open_current_contents() {
    for (touch, history) in [(false, "files/tab/history"), (true, "files/place/history")] {
        let net = seeded();
        let gone = Change::Remove {
            path: "/home/dev/notes.txt".into(),
        };
        let removed = commit(&net, net.me(), "Drop notes", vec![gone]);
        let mut cx = opened_as(&net, net.session(), touch);
        let visit = format!("/snapshot/{}", abi::hex(removed.digest()));
        returned(&mut cx, visit.as_bytes());
        let row = "files/change:/home/dev/notes.txt";
        assert!(!cx.has_text(say!(added_and_changed_items_open)));
        let spoken = cx.interactivity(row).aria.label.as_deref().unwrap();
        assert!(spoken.contains(say!(removed_in_text)));
        assert!(!spoken.contains(say!(opens_current_contents)));
        press(&mut cx, row);
        assert!(cx.find("files-snapshot").is_some());

        let mut cx = opened_as(&net, net.session(), touch);
        let chain = net.clone();
        cx.host()
            .handle::<view::methods::Query<files::Files>>(move |query| match query {
                files::Query::Diff { .. } => Ok(files::Reply::Diff(Vec::new())),
                query => chain.query(files::PROGRAM, &query),
            });
        press(&mut cx, history);
        press(&mut cx, "files/snapshot/1");
        assert!(cx.has_text(say!(first_snapshot_everything_in_it)));
        assert!(!cx.has_text(say!(added_and_changed_items_open)));
        returned(&mut cx, visit.as_bytes());
        assert!(cx.has_text(say!(it_changed_nothing)));
        assert!(!cx.has_text(say!(added_and_changed_items_open)));
    }
}

#[test]
fn back_and_forward_lead_to_every_page_a_press_opened() {
    for touch in [false, true] {
        let net = seeded();
        let mut cx = opened_as(&net, net.session(), touch);
        let mut from_places = vec![vec![
            ("files/place/everything", "Everything"),
            ("files/entry/shared", "a folder"),
            ("files/entry/readme.txt", "a file"),
        ]];
        if touch {
            from_places.push(vec![
                ("files/place/history", "the history"),
                ("files/snapshot/2", "a snapshot"),
            ]);
        }
        let places: Vec<u8> = Vec::new();
        let mut visits = vec![(places.clone(), "Places")];
        for presses in from_places {
            for (id, opens) in presses {
                press(&mut cx, id);
                assert_eq!(page(&cx), opens);
                let Some(Navigation::Visit(place)) = last_step(&cx) else {
                    panic!("{opens} is a step from the page before it: {visits:?}");
                };
                let taken = visits.iter().find(|(visit, _)| *visit == place);
                assert_eq!(taken, None, "{opens} is a place of its own");
                visits.push((place, opens));
            }
            returned(&mut cx, &places);
            assert_eq!(page(&cx), "Places");
        }
        for (place, opened) in visits.iter().rev().chain(&visits) {
            returned(&mut cx, place);
            assert_eq!(page(&cx), *opened);
        }
        let shown = cx.host().requests::<HostShowing>();
        let is_a_path = |route: &String| !route.starts_with('/');
        assert!(shown.iter().all(is_a_path), "what links open: {shown:?}");
    }
}

#[test]
fn under_a_pointer_the_history_is_a_tab_and_back_from_a_snapshot_shows_it_again() {
    let net = seeded();
    let mut cx = desktop_at(&net, 1440.);
    for tab in ["history", "places", "history"] {
        cx.simulate_turn(&format!("files/tab/{tab}"));
    }
    press(&mut cx, "files/snapshot/2");
    assert_eq!(page(&cx), "a snapshot");
    assert!(matches!(last_step(&cx), Some(Navigation::Visit(_))));
    returned(&mut cx, b"");
    assert_eq!(page(&cx), "the history");
}

#[test]
fn a_page_closed_on_a_phone_stands_again_in_the_visit_of_the_one_under_it() {
    let net = seeded();
    let mut cx = phone(&net);
    press(&mut cx, "files/place/history");
    let Some(Navigation::Visit(history)) = last_step(&cx) else {
        panic!("the history is a step from Places");
    };
    press(&mut cx, "files/snapshot/2");
    for (under, place) in [("the history", history), ("Places", Vec::new())] {
        cx.simulate_back();
        cx.run_until_parked();
        assert_eq!(page(&cx), under);
        assert_eq!(last_step(&cx), Some(Navigation::Replace(place)));
    }
}

#[test]
fn a_file_returns_beside_its_list_or_alone_as_it_was_opened() {
    let net = seeded();
    let mut cx = desktop_at(&net, 1440.);
    let has_a_list = |cx: &TestAppContext| cx.find("files-list").is_some();
    press(&mut cx, "files/place/shared");
    press(&mut cx, "files/entry/readme.txt");
    let Some(Navigation::Visit(beside)) = last_step(&cx) else {
        panic!("a file pressed in its folder is a step from it");
    };
    returned(&mut cx, b"");
    let routes = cx.host().stream::<HostRoute>();
    routes.send("shared/readme.txt".into());
    cx.run_until_parked();
    let Some(Navigation::Visit(alone)) = last_step(&cx) else {
        panic!("a file a link opens is a step from Places");
    };
    for (visit, stands_beside) in [(&beside, true), (&alone, false), (&beside, true)] {
        returned(&mut cx, visit);
        assert_eq!(page(&cx), "a file");
        assert_eq!(has_a_list(&cx), stands_beside, "{:?}", cx.texts());
    }
    let shown = cx.host().requests::<HostShowing>();
    assert_eq!(shown.last().map(String::as_str), Some("shared/readme.txt"));
}

#[test]
fn under_a_finger_a_file_is_one_page_however_it_was_opened() {
    let net = seeded();
    let mut cx = phone(&net);
    press(&mut cx, "files/place/shared");
    press(&mut cx, "files/entry/readme.txt");
    let file = b"shared/readme.txt".to_vec();
    assert_eq!(last_step(&cx), Some(Navigation::Visit(file.clone())));
    let routes = cx.host().stream::<HostRoute>();
    routes.send("shared/readme.txt".into());
    cx.run_until_parked();
    let shown = Navigation::Replace(file);
    assert_eq!(last_step(&cx), Some(shown), "the page they are on");
}

#[test]
fn a_folder_called_as_a_page_is_still_opened_by_its_path() {
    for path in ["/history", "/snapshot", "/beside", "/shared"] {
        let visit = Route::Folder(path.to_owned()).visit(false);
        assert_eq!(visit, path[1..]);
        assert_eq!(Route::visited(&visit), None, "files say what is there");
    }
}
