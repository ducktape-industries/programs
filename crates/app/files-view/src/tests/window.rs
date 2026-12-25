//! Files in the window's history: every page it opens is a visit of its own, and the window's Back
//! and Forward lead to exactly that page, under a pointer and under a finger.
use view::methods::{HostNavigate, HostReturn, HostShowing, Navigation};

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
fn back_and_forward_lead_to_every_page_a_press_opened() {
    for touch in [false, true] {
        let net = seeded();
        let mut cx = opened_as(&net, net.session(), touch);
        let history = match touch {
            true => "files/place/history",
            false => "files/tab/history",
        };
        let from_places = [
            vec![
                ("files/place/everything", "Everything"),
                ("files/entry/shared", "a folder"),
                ("files/entry/readme.txt", "a file"),
            ],
            vec![(history, "the history"), ("files/snapshot/2", "a snapshot")],
        ];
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
fn a_folder_called_as_a_page_is_still_opened_by_its_path() {
    for path in ["/history", "/snapshot", "/shared"] {
        let visit = Route::Folder(path.to_owned()).visit();
        assert_eq!(visit, path[1..]);
        assert_eq!(Route::visited(&visit), None, "files say what is there");
    }
}
