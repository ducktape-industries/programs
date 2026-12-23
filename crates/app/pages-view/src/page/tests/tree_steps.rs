//! A page dragged down the tree: each new place it would land is one step under the hand.
use hierarchy::{Entry, Hierarchy, Parent, Placed, Stamp};
use pages::Titled;

use super::left::seated;
use super::*;

const NAMES: [(PageId, &str); 4] = [(1, "Alpha"), (2, "Beta"), (3, "Gamma"), (4, "Delta")];

fn address(page: PageId) -> String {
    crate::filed::address(page).expect("a page's address")
}

fn under_alpha() -> Parent {
    Parent::Entry(address(1))
}

fn tree(cx: &TestAppContext) {
    answer(cx, Rc::new(Cell::new(true)));
    let host = cx.host();
    host.handle::<view::methods::Query<pages::Pages>>(|query| {
        let titled = match query {
            Query::Titles {
                place: Place::Shared,
                ..
            } => NAMES.map(|(page, title)| Titled {
                page,
                title: title.to_owned(),
            }),
            Query::Titles { .. } => return Ok(Reply::Titles(answered(Vec::new()).into())),
            _ => return Err(view::host::malformed("not asked in this test".to_owned())),
        };
        Ok(Reply::Titles(answered(titled.to_vec()).into()))
    });
    host.handle::<view::methods::Query<Hierarchy>>(|query| match query {
        hierarchy::Query::Where { addresses } => {
            let placings = (addresses.into_iter())
                .map(|asked| {
                    let parent = (asked != address(1)).then(under_alpha);
                    (asked, parent)
                })
                .collect();
            Ok(hierarchy::Reply::Where(placings))
        }
        hierarchy::Query::Level { .. } => {
            let entries = [2, 3, 4].map(|page| {
                Placed::Entry(Entry {
                    address: address(page),
                    parent: under_alpha(),
                    position: Vec::new(),
                    changed: Stamp { by: 15, height: 1 },
                })
            });
            Ok(hierarchy::Reply::Level(answered(entries.to_vec())))
        }
        _ => Err(view::host::malformed("not asked in this test".to_owned())),
    });
}

#[test]
fn a_held_page_clicks_once_for_each_place_it_would_land_and_not_where_it_stands() {
    let mut cx = TestAppContext::new();
    tree(&cx);
    let session = cx.host().stream::<HostSession>();
    let _pages = cx.open::<Pages>();
    session.send(seated(15));
    cx.run_until_parked();
    cx.simulate_click("pages-tree-fold-1");
    cx.run_until_parked();
    for (row, (page, _)) in NAMES.iter().enumerate() {
        let sensor = format!("bounds-pages-tree-{page}");
        cx.simulate_bounds(&sensor, (0., 40. * row as f32), (200., 40.));
    }
    let at = |y: f32| view::Point {
        x: view::px(100.),
        y: view::px(y),
    };
    let press = MouseDownEvent {
        button: MouseButton::Left,
        position: at(60.),
        modifiers: Default::default(),
        click_count: 1,
        first_mouse: false,
    };
    let moved = |y: f32| MouseMoveEvent {
        position: at(y),
        pressed_button: Some(MouseButton::Left),
        modifiers: Default::default(),
    };
    cx.simulate_mouse_down("pages-tree-2", press);
    cx.simulate_mouse_move("pages-tree-2", moved(65.));
    cx.run_until_parked();
    for sensor in ["carried-over", "pages-tree-seen"] {
        cx.simulate_bounds(sensor, (0., 0.), (200., 160.));
    }
    cx.run_until_parked();
    let mut felt_at = |y: f32| {
        cx.simulate_mouse_move("pages-tree-2", moved(y));
        cx.run_until_parked();
        cx.host().requests::<HostHaptic>().len()
    };
    assert_eq!(felt_at(61.), 0, "its own row");
    assert_eq!(felt_at(82.), 0, "before Gamma is where Beta stands");
    assert_eq!(felt_at(100.), 1, "inside Gamma");
    assert_eq!(felt_at(118.), 2, "after Gamma");
    assert_eq!(felt_at(122.), 2, "before Delta is after Gamma");
    assert_eq!(felt_at(158.), 3, "after Delta");
}
