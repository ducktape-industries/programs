//! A page carried in the tree: it stays where it was let go until the workspace is read again after
//! its answer, and goes back where it was when that is refused or it is let go off the tree.
use std::cell::RefCell;

use hierarchy_trait::{Asked as Hierarchy, Child, Spot};
use view::methods::{ChainHeads, ChainTx, Head, NamedChanges};

use super::beside::{Filed, shared, workspace_answers};
use super::left::seated;
use super::*;
use crate::filed::address;

const PAGES: std::ops::Range<PageId> = 1..4;

fn entry(page: PageId) -> Child {
    Child::Resource(address(page).expect("a page's address"))
}

fn under_the_first(pages: Vec<PageId>) -> Filed {
    Rc::new(RefCell::new([(1, pages)].into()))
}

fn refile(filed: &Filed, pages: Vec<PageId>) {
    *filed.borrow_mut() = [(1, pages)].into();
}

fn drawn(cx: &TestAppContext) -> Vec<String> {
    let titles: Vec<String> = PAGES.map(|page| format!("page {page}")).collect();
    let titled = |text: &String| titles.contains(text);
    cx.texts().into_iter().filter(titled).collect()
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

fn filed_under(page: PageId, above: PageId, spot: Spot) -> hierarchy_trait::Op {
    hierarchy_trait::Op::File {
        child: entry(page),
        place: hierarchy_trait::Place::Under {
            above: Some(entry(above)),
            spot,
        },
        shown: false,
    }
}

fn the_tree_drawn(
    cx: &mut TestAppContext,
    filed: &Filed,
) -> (Entity<Pages>, view::testing::Standings<Hierarchy>) {
    shared(cx, PAGES, 10, filed);
    let host = cx.host();
    host.never::<Submit<Hierarchy>>();
    let node = host.stand::<Hierarchy>();
    let _pages = host.stand::<pages::Pages>();
    let session = host.stream::<HostSession>();
    let pages = cx.open::<Pages>();
    session.send(seated(15));
    cx.run_until_parked();
    if !filed.borrow().is_empty() {
        cx.simulate_click("pages-tree-fold-1");
        cx.run_until_parked();
    }
    assert_eq!(drawn(cx), ["page 1", "page 2", "page 3"]);
    for (row, page) in PAGES.enumerate() {
        let sensor = format!("bounds-pages-tree-{page}");
        cx.simulate_bounds(&sensor, (0., 30. * row as f32), (200., 30.));
    }
    (pages, node)
}

fn the_third_carried_above_the_second(
    cx: &mut TestAppContext,
    filed: &Filed,
) -> (Entity<Pages>, view::testing::Standings<Hierarchy>) {
    let opened = the_tree_drawn(cx, filed);
    carry(cx, ("pages-tree-3", 75.), "pages-tree-2", (100., 32.));
    assert_eq!(
        cx.host().requests::<Submit<Hierarchy>>(),
        [filed_under(3, 1, Spot::Before(entry(2)))]
    );
    assert_eq!(
        drawn(cx),
        ["page 1", "page 3", "page 2"],
        "before the answer"
    );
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
    let filed = under_the_first(vec![2]);
    let (pages, node) = the_third_carried_above_the_second(&mut cx, &filed);
    cx.host().never::<view::methods::Query<Hierarchy>>();
    the_move_applies(&mut cx);
    assert_eq!(drawn(&cx), ["page 1", "page 3", "page 2"], "not read since");
    refile(&filed, vec![3, 2]);
    workspace_answers(&cx, &filed);
    cx.host().answer_held::<view::methods::Query<Hierarchy>>();
    cx.run_until_parked();
    assert_eq!(drawn(&cx), ["page 1", "page 3", "page 2"]);
    assert!(pages.read(|pages| pages.moved.is_empty()));
    refile(&filed, vec![2, 3]);
    node.moved();
    cx.run_until_parked();
    assert_eq!(
        drawn(&cx),
        ["page 1", "page 2", "page 3"],
        "the workspace alone says where it is from then on"
    );
}

#[test]
fn a_page_let_go_under_one_folded_since_is_where_the_workspace_says_once_answered() {
    let mut cx = TestAppContext::new();
    let filed = under_the_first(vec![2, 3]);
    let (_pages, node) = the_third_carried_above_the_second(&mut cx, &filed);
    cx.simulate_click("pages-tree-fold-1");
    cx.run_until_parked();
    refile(&filed, vec![3, 2]);
    node.moved();
    the_move_applies(&mut cx);
    refile(&filed, vec![2, 3]);
    node.moved();
    cx.simulate_click("pages-tree-fold-1");
    cx.run_until_parked();
    assert_eq!(
        drawn(&cx),
        ["page 1", "page 2", "page 3"],
        "someone else moved it after"
    );
}

#[test]
fn a_page_let_go_off_the_tree_moves_nothing_and_is_back_where_it_was() {
    let mut cx = TestAppContext::new();
    let filed = under_the_first(vec![2]);
    let _opened = the_tree_drawn(&mut cx, &filed);
    for off in [(600., 32.), (100., 600.)] {
        carry(&mut cx, ("pages-tree-3", 75.), "pages-tree-2", off);
        assert!(cx.host().requests::<Submit<Hierarchy>>().is_empty());
        assert_eq!(drawn(&cx), ["page 1", "page 2", "page 3"]);
    }
}

#[test]
fn a_page_whose_move_is_refused_goes_back_and_says_why() {
    let mut cx = TestAppContext::new();
    let filed = under_the_first(vec![2]);
    let (pages, _node) = the_third_carried_above_the_second(&mut cx, &filed);
    cx.host().handle::<Submit<Hierarchy>>(|_| {
        Ok(Submitted::Refused {
            frame: FRAME,
            until: UNTIL,
            refusal: view::host::Error::new("unauthorized", "not yours to move"),
        })
    });
    cx.host().answer_held::<Submit<Hierarchy>>();
    cx.run_until_parked();
    assert_eq!(drawn(&cx), ["page 1", "page 2", "page 3"]);
    assert!(shown(&mut cx, &pages).0.is_some());
}

#[test]
fn a_private_page_let_go_where_everyone_reads_goes_back_and_says_so_by_its_title() {
    let mut cx = TestAppContext::new();
    let filed = Filed::default();
    let (pages, _node) = the_tree_drawn(&mut cx, &filed);
    carry(&mut cx, ("pages-tree-3", 75.), "pages-tree-1", (100., 15.));
    assert_eq!(
        cx.host().requests::<Submit<Hierarchy>>(),
        [filed_under(3, 1, Spot::Last)]
    );
    let said = format!("{} is in your Personal Workspace", address(3).unwrap());
    cx.host().handle::<Submit<Hierarchy>>(move |_| {
        Ok(Submitted::Refused {
            frame: FRAME,
            until: UNTIL,
            refusal: view::host::Error::new("stale", said.clone()),
        })
    });
    cx.host().answer_held::<Submit<Hierarchy>>();
    cx.run_until_parked();
    assert_eq!(drawn(&cx), ["page 1", "page 2", "page 3"]);
    let note = shown(&mut cx, &pages).0;
    assert_eq!(
        note.as_deref(),
        Some("“page 3” is in your Personal Workspace")
    );
}

#[test]
fn a_page_let_go_at_the_top_is_taken_out_with_what_is_private_kept_so() {
    let mut cx = TestAppContext::new();
    let filed = under_the_first(vec![2]);
    let _opened = the_tree_drawn(&mut cx, &filed);
    carry(&mut cx, ("pages-tree-2", 45.), "pages-tree-3", (100., 85.));
    assert_eq!(
        cx.host().requests::<Submit<Hierarchy>>(),
        [hierarchy_trait::Op::File {
            child: entry(2),
            place: hierarchy_trait::Place::Out,
            shown: false,
        }]
    );
    assert_eq!(
        drawn(&cx),
        ["page 1", "page 3", "page 2"],
        "before the answer"
    );
    refile(&filed, Vec::new());
    the_move_applies(&mut cx);
    assert_eq!(
        drawn(&cx),
        ["page 1", "page 2", "page 3"],
        "pages says the order of the top once it is read again"
    );
}

#[test]
fn a_move_in_doubt_stands_where_it_was_let_go_until_its_end_is_known() {
    let mut cx = TestAppContext::new();
    let filed = under_the_first(vec![2]);
    let heads = cx.host().stream::<ChainHeads>();
    let _ = cx.host().stream::<NamedChanges>();
    cx.host().handle::<ChainTx>(|_| Ok(None));
    let (pages, _node) = the_third_carried_above_the_second(&mut cx, &filed);
    cx.host().handle::<Submit<Hierarchy>>(|_| {
        Ok(Submitted::InDoubt {
            frame: FRAME,
            until: UNTIL,
        })
    });
    cx.host().answer_held::<Submit<Hierarchy>>();
    cx.run_until_parked();
    assert_eq!(drawn(&cx), ["page 1", "page 3", "page 2"]);
    assert_eq!(shown(&mut cx, &pages).0, None);
    heads.send(Head {
        height: UNTIL + 1,
        ..Head::default()
    });
    cx.run_until_parked();
    assert_eq!(drawn(&cx), ["page 1", "page 2", "page 3"]);
    assert!(shown(&mut cx, &pages).0.is_some(), "no block took it");
}

#[test]
fn a_page_let_go_inside_one_that_held_none_shows_under_it_from_then_on() {
    let mut cx = TestAppContext::new();
    let filed = Filed::default();
    let (pages, _node) = the_tree_drawn(&mut cx, &filed);
    carry(&mut cx, ("pages-tree-3", 75.), "pages-tree-1", (100., 15.));
    let under_the_first = ["page 1", "page 3", "page 2"];
    assert_eq!(drawn(&cx), under_the_first, "before the answer");
    cx.host().never::<view::methods::Query<Hierarchy>>();
    the_move_applies(&mut cx);
    assert_eq!(drawn(&cx), under_the_first, "not read since");
    refile(&filed, vec![3]);
    workspace_answers(&cx, &filed);
    cx.host().answer_held::<view::methods::Query<Hierarchy>>();
    cx.run_until_parked();
    assert_eq!(drawn(&cx), under_the_first);
    assert!(pages.read(|pages| pages.moved.is_empty()));
}
