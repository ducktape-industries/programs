//! A page carried in the tree: it stays where it was let go until the workspace is read again after
//! its answer, and goes back where it was when that is refused or it is let go off the tree.
use std::cell::RefCell;

use hierarchy::{Entry, Filing, Hierarchy, Parent, Placed, Spot, Stamp};
use pages::Titled;

use super::left::seated;
use super::*;

const NAMES: [(PageId, &str); 3] = [(1, "Alpha"), (2, "Beta"), (3, "Gamma")];

type Filed = Rc<RefCell<Vec<PageId>>>;

fn address(page: PageId) -> String {
    crate::filed::address(page).expect("a page's address")
}

fn under_alpha() -> Parent {
    Parent::Entry(address(1))
}

fn holding(cx: &TestAppContext, filed: &Filed) {
    answer(cx, Rc::new(Cell::new(true)));
    let host = cx.host();
    host.handle::<view::methods::Query<pages::Pages>>(|query| {
        let titles = |items| Reply::Titles(answered(items).into());
        Ok(match query {
            Query::Titles {
                place: Place::Shared,
                ..
            } => {
                let titled = NAMES.map(|(page, title)| Titled {
                    page,
                    title: title.to_owned(),
                });
                titles(titled.to_vec())
            }
            Query::Titles { .. } => titles(Vec::new()),
            _ => return Err(view::host::malformed("not asked in this test".to_owned())),
        })
    });
    workspace_answers(cx, filed);
}

fn workspace_answers(cx: &TestAppContext, filed: &Filed) {
    let filed = filed.clone();
    let host = cx.host();
    host.handle::<view::methods::Query<Hierarchy>>(move |query| {
        let filed = filed.borrow();
        Ok(match query {
            hierarchy::Query::Where { addresses } => {
                let under = |asked: &String| filed.iter().any(|page| address(*page) == *asked);
                let placings = (addresses.into_iter())
                    .map(|asked| {
                        let parent = under(&asked).then(under_alpha);
                        (asked, parent)
                    })
                    .collect();
                hierarchy::Reply::Where(placings)
            }
            hierarchy::Query::Level { .. } => {
                let items = (filed.iter())
                    .map(|page| {
                        Placed::Entry(Entry {
                            address: address(*page),
                            parent: under_alpha(),
                            position: Vec::new(),
                            changed: Stamp { by: 15, height: 1 },
                        })
                    })
                    .collect();
                hierarchy::Reply::Level(answered(items))
            }
            _ => return Err(view::host::malformed("not asked in this test".to_owned())),
        })
    });
}

fn drawn(cx: &TestAppContext) -> Vec<String> {
    let named = |text: &String| NAMES.iter().any(|(_, name)| name == text);
    cx.texts().into_iter().filter(named).collect()
}

fn carry(cx: &mut TestAppContext, from: (&str, f32), over: &str, onto: (f32, f32)) {
    let at = |(x, y): (f32, f32)| view::Point {
        x: view::px(x),
        y: view::px(y),
    };
    let press = MouseDownEvent {
        button: MouseButton::Left,
        position: at((100., from.1)),
        modifiers: Default::default(),
        click_count: 1,
        first_mouse: false,
    };
    let moved = MouseMoveEvent {
        position: at(onto),
        pressed_button: Some(MouseButton::Left),
        modifiers: Default::default(),
    };
    let release = MouseUpEvent {
        button: MouseButton::Left,
        position: at(onto),
        modifiers: Default::default(),
        click_count: 1,
    };
    cx.simulate_mouse_down(from.0, press);
    cx.simulate_mouse_move(over, moved);
    cx.run_until_parked();
    for sensor in ["carried-over", "pages-tree-seen"] {
        cx.simulate_bounds(sensor, (0., 0.), (200., 90.));
    }
    cx.run_until_parked();
    cx.simulate_mouse_up(over, release);
    cx.run_until_parked();
}

fn the_tree_unfolded(
    cx: &mut TestAppContext,
    filed: &Filed,
) -> (Entity<Pages>, view::testing::Standings<Hierarchy>) {
    holding(cx, filed);
    let host = cx.host();
    host.never::<Submit<Hierarchy>>();
    let node = host.stand::<Hierarchy>();
    let _pages = host.stand::<pages::Pages>();
    let session = host.stream::<HostSession>();
    let pages = cx.open::<Pages>();
    session.send(seated(15));
    cx.run_until_parked();
    cx.simulate_click("pages-tree-fold-1");
    cx.run_until_parked();
    assert_eq!(drawn(cx), ["Alpha", "Beta", "Gamma"]);
    for (row, (page, _)) in NAMES.iter().enumerate() {
        let sensor = format!("bounds-pages-tree-{page}");
        cx.simulate_bounds(&sensor, (0., 30. * row as f32), (200., 30.));
    }
    (pages, node)
}

fn gamma_carried_over_beta(
    cx: &mut TestAppContext,
    filed: &Filed,
) -> (Entity<Pages>, view::testing::Standings<Hierarchy>) {
    let opened = the_tree_unfolded(cx, filed);
    carry(cx, ("pages-tree-3", 75.), "pages-tree-2", (100., 32.));
    assert_eq!(
        cx.host().requests::<Submit<Hierarchy>>(),
        [hierarchy::Op::File {
            filings: vec![Filing {
                address: address(3),
                parent: under_alpha(),
                spot: Spot::First,
            }]
        }]
    );
    assert_eq!(drawn(cx), ["Alpha", "Gamma", "Beta"], "before the answer");
    opened
}

fn the_move_applies(cx: &mut TestAppContext) {
    cx.host()
        .handle::<Submit<Hierarchy>>(|_| Ok(view::testing::applied(Vec::new())));
    cx.host().answer_held::<Submit<Hierarchy>>();
    cx.run_until_parked();
}

#[test]
fn a_page_let_go_stays_there_until_the_workspace_is_read_again_after_its_answer() {
    let mut cx = TestAppContext::new();
    let filed: Filed = Rc::new(RefCell::new(vec![2]));
    let (pages, node) = gamma_carried_over_beta(&mut cx, &filed);
    cx.host().never::<view::methods::Query<Hierarchy>>();
    the_move_applies(&mut cx);
    assert_eq!(drawn(&cx), ["Alpha", "Gamma", "Beta"], "not read since");
    *filed.borrow_mut() = vec![3, 2];
    workspace_answers(&cx, &filed);
    cx.host().answer_held::<view::methods::Query<Hierarchy>>();
    cx.run_until_parked();
    assert_eq!(drawn(&cx), ["Alpha", "Gamma", "Beta"]);
    assert!(pages.read(|pages| pages.moved.is_empty()));
    *filed.borrow_mut() = vec![2, 3];
    node.moved();
    cx.run_until_parked();
    assert_eq!(
        drawn(&cx),
        ["Alpha", "Beta", "Gamma"],
        "the workspace alone says where it is from then on"
    );
}

#[test]
fn a_page_let_go_under_one_folded_since_is_where_the_workspace_says_once_answered() {
    let mut cx = TestAppContext::new();
    let filed: Filed = Rc::new(RefCell::new(vec![2, 3]));
    let (_pages, node) = gamma_carried_over_beta(&mut cx, &filed);
    cx.simulate_click("pages-tree-fold-1");
    cx.run_until_parked();
    *filed.borrow_mut() = vec![3, 2];
    node.moved();
    the_move_applies(&mut cx);
    *filed.borrow_mut() = vec![2, 3];
    node.moved();
    cx.simulate_click("pages-tree-fold-1");
    cx.run_until_parked();
    assert_eq!(
        drawn(&cx),
        ["Alpha", "Beta", "Gamma"],
        "someone else moved it after"
    );
}

#[test]
fn a_page_let_go_off_the_tree_moves_nothing_and_is_back_where_it_was() {
    let mut cx = TestAppContext::new();
    let filed: Filed = Rc::new(RefCell::new(vec![2]));
    let _opened = the_tree_unfolded(&mut cx, &filed);
    for off in [(600., 32.), (100., 600.)] {
        carry(&mut cx, ("pages-tree-3", 75.), "pages-tree-2", off);
        assert!(cx.host().requests::<Submit<Hierarchy>>().is_empty());
        assert_eq!(drawn(&cx), ["Alpha", "Beta", "Gamma"]);
    }
}

#[test]
fn a_page_whose_move_is_refused_goes_back_and_says_why() {
    let mut cx = TestAppContext::new();
    let filed: Filed = Rc::new(RefCell::new(vec![2]));
    let (pages, _node) = gamma_carried_over_beta(&mut cx, &filed);
    cx.host().handle::<Submit<Hierarchy>>(|_| {
        Ok(Submitted::Refused {
            frame: FRAME,
            until: UNTIL,
            refusal: view::host::Error::new("unauthorized", "not yours to move"),
        })
    });
    cx.host().answer_held::<Submit<Hierarchy>>();
    cx.run_until_parked();
    assert_eq!(drawn(&cx), ["Alpha", "Beta", "Gamma"]);
    assert!(shown(&mut cx, &pages).0.is_some());
}
