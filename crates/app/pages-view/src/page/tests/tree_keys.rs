//! The tree by keys and by ear: one keyboard stop whose arrows go over the pages, unfold them and fold
//! them, and that carries a page to every place the pointer does.
use std::cell::RefCell;

use super::beside::shared;
use super::left::seated;
use super::*;

const TREE: &str = "pages-shared-list";

fn two_under_the_first() -> (TestAppContext, view::Entity<Pages>) {
    let mut cx = TestAppContext::new();
    let filed = Rc::new(RefCell::new([(1, vec![2, 3])].into()));
    shared(&cx, 1..5, 10, &filed);
    let session = cx.host().stream::<HostSession>();
    let pages = cx.open::<Pages>();
    session.send(seated(15));
    cx.run_until_parked();
    cx.simulate_focus(TREE);
    (cx, pages)
}

fn press(cx: &mut TestAppContext, key: &str) {
    cx.simulate_key_down(TREE, key);
    cx.run_until_parked();
}

fn on(cx: &TestAppContext, page: PageId) -> bool {
    let row = cx.interactivity(&format!("pages-tree-{page}"));
    row.aria.active_descendant
}

fn said(cx: &TestAppContext) -> Option<String> {
    let told = cx.find("carried-said")?.children();
    let told = told.first()?.interactivity()?;
    told.aria.label.as_ref().map(ToString::to_string)
}

#[test]
fn the_arrows_go_over_the_pages_and_unfold_and_fold_what_holds_some() {
    let (mut cx, _pages) = two_under_the_first();
    assert!(cx.interactivity(TREE).focusable);
    for part in ["pages-tree-1", "pages-tree-fold-1"] {
        assert!(!cx.interactivity(part).focusable, "{part}");
    }
    let expanded = |cx: &TestAppContext| cx.interactivity("pages-tree-1").aria.expanded;
    assert_eq!(expanded(&cx), Some(false));
    press(&mut cx, "right");
    assert_eq!(expanded(&cx), Some(true));
    assert!(on(&cx, 1));
    press(&mut cx, "right");
    assert!(on(&cx, 2), "into what it holds");
    press(&mut cx, "end");
    assert!(on(&cx, 4));
    press(&mut cx, "up");
    press(&mut cx, "left");
    assert!(on(&cx, 1), "out to the page it is under");
    press(&mut cx, "left");
    assert_eq!(expanded(&cx), Some(false));
    assert!(cx.find("pages-tree-2").is_none());
}

#[test]
fn enter_opens_the_page_the_arrows_are_on() {
    let (mut cx, pages) = two_under_the_first();
    press(&mut cx, "down");
    press(&mut cx, "enter");
    let opened = pages.read(|pages| {
        let opening = pages.opening.as_ref().map(|opening| opening.page);
        opening.or(pages.shown_page())
    });
    assert_eq!(opened, Some(4));
}

#[test]
fn keys_carry_a_page_among_the_pages_beside_it() {
    let (mut cx, _pages) = two_under_the_first();
    cx.host()
        .never::<view::methods::Submit<hierarchy_trait::Asked>>();
    press(&mut cx, "right");
    press(&mut cx, "down");
    press(&mut cx, "down");
    assert!(on(&cx, 3));
    press(&mut cx, "alt-up");
    assert_eq!(
        said(&cx).as_deref(),
        Some("Moving page 3. Inside page 2, in page 1. Enter puts it there, Escape leaves it")
    );
    press(&mut cx, "up");
    assert_eq!(said(&cx).as_deref(), Some("Above page 2, in page 1"));
    press(&mut cx, "enter");
    assert_eq!(
        said(&cx).as_deref(),
        Some("page 3: Above page 2, in page 1")
    );
    let texts = cx.texts();
    let at = |title: &str| texts.iter().position(|text| text == title);
    assert!(at("page 3") < at("page 2"), "{texts:?}");
}
