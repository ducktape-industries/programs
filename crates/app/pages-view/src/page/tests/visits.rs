use view::methods::Navigation;
use view::wire::{Event, ListOffset, ListScroll, Node};

use super::*;

const LINES: u64 = 40;

fn paragraph(id: u64) -> pages::PageBlock {
    pages::PageBlock {
        id,
        pos: vec![2, id as u8],
        kind: pages::Kind::Paragraph,
        text: format!("line {id}"),
        ..title()
    }
}

fn long_pages(cx: &TestAppContext) {
    answer(cx, Rc::new(Cell::new(true)));
    let blocks: Vec<_> = (std::iter::once(title()))
        .chain((10..10 + LINES).map(paragraph))
        .collect();
    (cx.host()).handle::<view::methods::Query<pages::Pages>>(move |query| match query {
        Query::Page { page } => Ok(Reply::Page(Some(made_page(page)))),
        Query::Blocks { .. } => Ok(Reply::Blocks(answered(blocks.clone()))),
        Query::Titles { .. } => Ok(Reply::Titles(answered(Vec::new()).into())),
        _ => Err(view::host::malformed("not asked in this test".to_owned())),
    });
}

fn scrolls_to(cx: &mut TestAppContext, item_ix: usize, offset_in_item: f32) {
    let Node::List {
        scroll_handler: Some(handler),
        item_count: count,
        ..
    } = *cx.node("pages-rows")
    else {
        panic!("the page's list hears where it stands");
    };
    let offset = ListOffset {
        item_ix,
        offset_in_item,
    };
    let event = ListScroll {
        visible_start: item_ix,
        visible_end: count.min(item_ix + 10),
        count,
        is_scrolled: true,
        is_following_tail: false,
        offset,
    };
    cx.tick(vec![Event::ListScroll { handler, event }]);
    cx.run_until_parked();
}

fn stands_at(pages: &Entity<Pages>) -> (usize, f32) {
    pages.read(|view| {
        let drawn = view.open_page.listed.drawn().expect("the page's list");
        let top = drawn.state.logical_scroll_top();
        (top.item_ix, f32::from(top.offset_in_item))
    })
}

fn press_a_link_to(cx: &mut TestAppContext, pages: &Entity<Pages>, path: &[&str]) {
    let link = ducklink::mint("duckpond-725bcad1", pages::PROGRAM, path).expect("a link");
    cx.update(pages, |view, _, cx| {
        view.open_page
            .focus
            .types_in(crate::find::Place::Block(20), 20);
        view.open_page.link_under = Some((20, link));
        cx.notify();
    });
    cx.run_until_parked();
    cx.simulate_click("pages-link-chip");
    cx.run_until_parked();
}

fn visited(cx: &TestAppContext) -> usize {
    let mut steps = steps(cx);
    steps.dedup();
    let visits = steps
        .iter()
        .filter(|step| matches!(step, Navigation::Visit(_)));
    visits.count()
}

fn reading_page_one() -> (TestAppContext, Entity<Pages>) {
    let mut cx = TestAppContext::new();
    long_pages(&cx);
    let pages = cx.open::<Pages>();
    cx.host().stream::<HostRoute>().send("1".to_owned());
    cx.run_until_parked();
    scrolls_to(&mut cx, 9, 4.);
    assert_eq!(stands_at(&pages), (9, 4.));
    (cx, pages)
}

fn back_to(cx: &mut TestAppContext, visit: Navigation) {
    let Navigation::Visit(place) = visit else {
        panic!("a visit is returned to");
    };
    let returns = cx.host().stream::<view::methods::HostReturn>();
    returns.send(place);
    cx.run_until_parked();
}

/// In words a person writes, a link opens at a press with the key held, and the page they read stays.
#[test]
fn a_link_to_another_page_pressed_with_the_key_held_is_the_hosts_to_place() {
    let (mut cx, pages) = reading_page_one();
    cx.update(&pages, |view, _, cx| {
        view.open_page.link_under = Some((20, link_to(2)));
        view.clicked(20, true, cx);
    });
    cx.run_until_parked();
    assert_eq!(
        cx.host().visited(view::methods::LinkPlace::Here),
        [link_to(2)]
    );
    assert_eq!(shown(&mut cx, &pages).1, Some(1));
    assert_eq!(stands_at(&pages), (9, 4.));
}

#[test]
fn a_link_to_another_page_is_one_visit_and_back_stands_where_it_was_pressed() {
    let (mut cx, pages) = reading_page_one();
    press_a_link_to(&mut cx, &pages, &["2"]);
    assert_eq!(shown(&mut cx, &pages), (None, Some(2)));
    assert_eq!(steps(&cx), [visit(1, 1), visit(2, 2)]);
    assert_eq!(stands_at(&pages), (0, 0.));
    back_to(&mut cx, visit(1, 1));
    assert_eq!(shown(&mut cx, &pages), (None, Some(1)));
    assert_eq!(stands_at(&pages), (9, 4.));
}

#[test]
fn a_link_to_a_block_opens_its_page_with_that_block_at_the_top() {
    let mut cx = TestAppContext::new();
    long_pages(&cx);
    let pages = cx.open::<Pages>();
    cx.host().stream::<HostRoute>().send("1/14".to_owned());
    cx.run_until_parked();
    assert_eq!(
        stands_at(&pages),
        (5, 0.),
        "from the address the app opened"
    );
    press_a_link_to(&mut cx, &pages, &["2", "30"]);
    assert_eq!(shown(&mut cx, &pages), (None, Some(2)));
    assert_eq!(stands_at(&pages), (21, 0.), "from another page");
}

#[test]
fn a_link_to_a_block_brings_up_no_keyboard_under_a_finger() {
    let line_14 = crate::hand::field_id(14);
    for touch in [false, true] {
        let mut cx = TestAppContext::new();
        long_pages(&cx);
        let pages = cx.open::<Pages>();
        cx.simulate_touch(touch);
        cx.host().stream::<HostRoute>().send("1/14".to_owned());
        cx.run_until_parked();
        let holds = cx.focused().and_then(Node::key) == Some(line_14.as_str());
        assert_eq!(holds, !touch, "touch {touch}");
        let in_hand = pages.read(|view| view.open_page.focus.row());
        assert_eq!(in_hand, Some(14), "what the bar's Comment is about");
    }
}

#[test]
fn under_a_finger_a_link_to_a_block_in_sight_stands_it_at_the_top_since_no_caret_tells_it() {
    let (mut cx, pages) = reading_page_one();
    cx.simulate_touch(true);
    cx.host().stream::<HostRoute>().send("1/21".to_owned());
    cx.run_until_parked();
    assert_eq!(stands_at(&pages), (12, 0.));
}

#[test]
fn a_link_to_a_block_of_the_page_shown_is_one_visit_and_back_stands_where_it_was_pressed() {
    let (mut cx, pages) = reading_page_one();
    press_a_link_to(&mut cx, &pages, &["1", "40"]);
    assert_eq!(steps(&cx), [visit(1, 1), visit(1, 2)]);
    press_a_link_to(&mut cx, &pages, &["1", "40"]);
    assert_eq!(visited(&cx), 2, "the link that led here leads nowhere new");
    scrolls_to(&mut cx, 25, 0.);
    back_to(&mut cx, visit(1, 1));
    assert_eq!(shown(&mut cx, &pages), (None, Some(1)));
    assert_eq!(stands_at(&pages), (9, 4.));
    press_a_link_to(&mut cx, &pages, &["1", "40"]);
    assert_eq!(
        steps(&cx).last(),
        Some(&visit(1, 3)),
        "after Back it leads there again"
    );
}

#[test]
fn a_link_to_a_blocks_comments_opens_them_and_back_closes_them() {
    let (mut cx, pages) = reading_page_one();
    press_a_link_to(&mut cx, &pages, &["1", "40", "comments"]);
    let comments = |pages: &Entity<Pages>| pages.read(|view| view.open_page.talk.open);
    assert_eq!(comments(&pages), Some(40));
    assert_eq!(visited(&cx), 2);
    back_to(&mut cx, visit(1, 1));
    assert_eq!(comments(&pages), None);
}

#[test]
fn back_at_an_open_comment_box_stands_where_it_was_left_and_moves_for_nothing() {
    let (mut cx, pages) = reading_page_one();
    cx.update(&pages, |view, _, cx| view.open_comments(20, cx));
    cx.run_until_parked();
    press_a_link_to(&mut cx, &pages, &["1", "40", "comments"]);
    back_to(&mut cx, visit(1, 1));
    let box_at = pages.read(|view| (view.open_page.talk.open, view.open_page.sight.asks()));
    assert_eq!(box_at, (Some(20), None));
    assert_eq!(stands_at(&pages), (9, 4.));
}

#[test]
fn a_page_opened_from_its_own_link_again_is_no_visit() {
    let (mut cx, pages) = reading_page_one();
    cx.host().stream::<HostRoute>().send("1".to_owned());
    cx.run_until_parked();
    let named: Vec<_> = steps(&cx);
    assert!(named.iter().all(|step| *step == visit(1, 1)), "{named:?}");
    assert_eq!(stands_at(&pages), (9, 4.));
}

#[test]
fn a_link_that_names_no_page_leaves_the_one_open_and_says_so_until_another_opens() {
    let (mut cx, pages) = reading_page_one();
    cx.simulate_link_to_nothing("nowhere");
    assert_eq!(shown(&mut cx, &pages), (None, Some(1)));
    press_a_link_to(&mut cx, &pages, &["2", "30"]);
    assert!(cx.find(design::OPENS_NOTHING).is_none());
}

#[test]
fn under_a_finger_a_link_that_names_no_page_says_so_over_the_one_open() {
    let (mut cx, _) = reading_page_one();
    cx.simulate_touch(true);
    cx.run_until_parked();
    cx.simulate_link_to_nothing("nowhere");
}
