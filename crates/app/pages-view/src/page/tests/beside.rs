use std::cell::RefCell;
use std::collections::BTreeMap;

use hierarchy::{Entry, Parent, Placed, Step};
use pages::Titled;
use view::wire::keyboard::{Key, Named};
use view::wire::{Mark, Node, TextMark, TextRange};

use super::left::seated;
use super::*;
use crate::edit::Choice;
use crate::filed::{address, page_of};
use crate::tree::Line;

const LINE: pages::BlockId = 8;
const EMPTY: PageId = 50;
const SPACES: PageId = 51;

type Asked<P> = view::methods::Query<P>;

/// A workspace of the pages under each page, in order.
pub(super) type Filed = Rc<RefCell<BTreeMap<PageId, Vec<PageId>>>>;

fn at(page: PageId) -> String {
    address(page).expect("an address")
}

pub(super) fn unfiled(query: hierarchy::Query) -> Result<hierarchy::Reply, view::host::Error> {
    placing(&BTreeMap::new(), query)
}

fn placing(
    filed: &BTreeMap<PageId, Vec<PageId>>,
    query: hierarchy::Query,
) -> Result<hierarchy::Reply, view::host::Error> {
    use hierarchy::{Query, Reply};
    let above = |page: PageId| {
        let mut levels = filed.iter();
        let level = levels.find(|(_, pages)| pages.contains(&page));
        level.map(|(above, _)| *above)
    };
    let read = |address: &String| page_of(address).expect("a page");
    Ok(match query {
        Query::Where { addresses } => {
            let parent =
                |address: &String| above(read(address)).map(|page| Parent::Entry(at(page)));
            let rows = addresses.iter().map(|one| (one.clone(), parent(one)));
            Reply::Where(rows.collect())
        }
        Query::Holds { addresses } => {
            let holds = |address: &String| filed.contains_key(&read(address));
            Reply::Holds(
                addresses
                    .iter()
                    .map(|one| (one.clone(), holds(one)))
                    .collect(),
            )
        }
        Query::Trails { addresses } => {
            let trail = |address: &String| {
                let mut steps = Vec::new();
                let mut page = read(address);
                while let Some(parent) = above(page) {
                    steps.insert(0, Step::Entry(at(parent)));
                    page = parent;
                }
                Some(steps)
            };
            Reply::Trails(
                addresses
                    .iter()
                    .map(|one| (one.clone(), trail(one)))
                    .collect(),
            )
        }
        Query::Level {
            parent: Parent::Entry(under),
            ..
        } => {
            let pages = filed.get(&read(&under)).cloned().unwrap_or_default();
            let placed = |page| {
                Placed::Entry(Entry {
                    address: at(page),
                    parent: Parent::Entry(under.clone()),
                    position: Vec::new(),
                    changed: hierarchy::Stamp { by: 15, height: 1 },
                })
            };
            Reply::Level(hierarchy::PageResponse {
                height: 1,
                items: pages.into_iter().map(placed).collect(),
                next: None,
            })
        }
        _ => return Err(view::host::malformed("not asked in this test".to_owned())),
    })
}

pub(super) fn workspace_answers(cx: &TestAppContext, filed: &Filed) {
    let (host, filed) = (cx.host(), filed.clone());
    host.handle::<Asked<hierarchy::Hierarchy>>(move |query| placing(&filed.borrow(), query));
}

pub(super) fn shared(
    cx: &TestAppContext,
    pages: std::ops::Range<PageId>,
    rows: usize,
    filed: &Filed,
) {
    answer(cx, Rc::new(Cell::new(true)));
    let host = cx.host();
    workspace_answers(cx, filed);
    let title = |page: PageId| match page {
        EMPTY => String::new(),
        SPACES => "  ".to_owned(),
        page => format!("page {page}"),
    };
    host.handle::<Asked<pages::Pages>>(move |query| {
        Ok(match query {
            Query::Titles {
                place: Place::Shared,
                list,
            } => {
                let from = list.after.map_or(pages.start, |after| u64::from(after[0]));
                let to = (from + rows as u64).min(pages.end);
                let titled = |page| Titled {
                    page,
                    title: title(page),
                };
                Reply::Titles(pages::PageRows {
                    items: (from..to).map(titled).collect(),
                    next: (to < pages.end).then(|| vec![to as u8]),
                })
            }
            Query::LinkPreviews(asked) => {
                let titled = asked.paths.into_iter().map(|path| {
                    let page = path[0].parse().expect("a page");
                    (path, Some(title(page)))
                });
                Reply::LinkPreviews(answered(titled.collect()))
            }
            Query::Page { page } => Reply::Page(Some(made_page(page))),
            Query::Blocks { .. } => {
                let empty = pages::PageBlock {
                    text: String::new(),
                    ..written(LINE, None, vec![128], pages::Kind::Paragraph, 15)
                };
                Reply::Blocks(answered(vec![super::title(), empty]))
            }
            _ => return Err(view::host::malformed("not asked in this test".to_owned())),
        })
    });
}

fn opened(cx: &mut TestAppContext) -> (Entity<Pages>, impl Sized + use<>) {
    let session = cx.host().stream::<HostSession>();
    let pages = cx.open::<Pages>();
    session.send(view::methods::Session {
        account: None,
        ..seated(15)
    });
    cx.run_until_parked();
    (pages, session)
}

pub(super) fn titles(pages: &Entity<Pages>) -> Vec<String> {
    let word = |line: Line| match line {
        Line::Page(found) => format!("{}{}", "  ".repeat(found.depth), found.title),
        Line::More { .. } => "…".to_owned(),
    };
    pages.read(|view| view.lines(false).into_iter().map(word).collect())
}

fn levels_read(cx: &TestAppContext) -> usize {
    let asked = cx.host().requests::<Asked<hierarchy::Hierarchy>>();
    let level = |query: &&hierarchy::Query| matches!(query, hierarchy::Query::Level { .. });
    asked.iter().filter(level).count()
}

#[test]
fn the_side_lists_the_pages_under_no_page_and_reads_a_level_as_it_unfolds() {
    let filed: Filed = Rc::new(RefCell::new(BTreeMap::from([
        (1, vec![3, 2]),
        (3, vec![4]),
    ])));
    let mut cx = TestAppContext::new();
    shared(&cx, 1..6, 100, &filed);
    let (pages, _session) = opened(&mut cx);
    assert_eq!(titles(&pages), ["page 1", "page 5"]);
    assert_eq!(levels_read(&cx), 0, "a folded page's level is not read");
    cx.simulate_click("pages-tree-fold-1");
    cx.run_until_parked();
    let unfolded = ["page 1", "  page 3", "  page 2", "page 5"];
    assert_eq!(titles(&pages), unfolded, "in the workspace's order");
    assert_eq!(levels_read(&cx), 1, "the level under it alone");
}

#[test]
fn a_page_two_levels_read_at_two_heights_both_hold_stands_once() {
    let mut cx = TestAppContext::new();
    shared(&cx, 1..3, 100, &Filed::default());
    let before = BTreeMap::from([(1, vec![2])]);
    let turned_round = BTreeMap::from([(1, vec![2]), (2, vec![1])]);
    let host = cx.host();
    host.handle::<Asked<hierarchy::Hierarchy>>(move |query| match query {
        hierarchy::Query::Where { .. } => placing(&before, query),
        _ => placing(&turned_round, query),
    });
    let (pages, _session) = opened(&mut cx);
    for fold in ["pages-tree-fold-1", "pages-tree-fold-2"] {
        cx.simulate_click(fold);
        cx.run_until_parked();
    }
    assert_eq!(titles(&pages), ["page 1", "  page 2"]);
}

#[test]
fn a_place_past_a_page_of_titles_reads_the_rest_at_a_press() {
    let mut cx = TestAppContext::new();
    shared(&cx, 1..5, 2, &Filed::default());
    let (pages, _session) = opened(&mut cx);
    assert_eq!(titles(&pages), ["page 1", "page 2", "…"]);
    cx.simulate_click("pages-tree-more-shared");
    cx.run_until_parked();
    assert_eq!(titles(&pages), ["page 1", "page 2", "page 3", "page 4"]);
}

#[test]
fn a_first_page_of_titles_all_filed_under_pages_reads_on_until_one_shows() {
    let filed: Filed = Rc::new(RefCell::new(BTreeMap::from([(3, vec![1, 2])])));
    let mut cx = TestAppContext::new();
    shared(&cx, 1..5, 2, &filed);
    let (pages, _session) = opened(&mut cx);
    assert_eq!(titles(&pages), ["page 3", "page 4"]);
}

#[test]
fn a_page_left_open_is_unfolded_to_by_the_pages_above_it() {
    let filed: Filed = Rc::new(RefCell::new(BTreeMap::from([
        (1, vec![3, 2]),
        (3, vec![4]),
    ])));
    let mut cx = TestAppContext::new();
    shared(&cx, 1..6, 100, &filed);
    let (pages, _session) = opened(&mut cx);
    cx.update(&pages, |view, _, cx| {
        view.unfold_to(4);
        cx.notify();
    });
    cx.run_until_parked();
    let shown = ["page 1", "  page 3", "    page 4", "  page 2", "page 5"];
    assert_eq!(titles(&pages), shown);
}

#[test]
fn a_network_with_no_workspace_lists_every_page_at_the_top() {
    let mut cx = TestAppContext::new();
    shared(&cx, 1..4, 100, &Filed::default());
    let refused = program::code::UNKNOWN_PROGRAM;
    cx.host()
        .refuse::<Asked<hierarchy::Hierarchy>>(refused, "no program fills it");
    let (pages, _session) = opened(&mut cx);
    assert_eq!(titles(&pages), ["page 1", "page 2", "page 3"]);
}

#[test]
fn a_page_with_no_title_is_offered_in_its_readers_language_and_linked_in_one_everyone_reads() {
    for (language, offered) in ["en-GB", "ko-KR"]
        .into_iter()
        .zip(words::UNTITLED.in_each())
    {
        let mut cx = TestAppContext::new();
        shared(&cx, EMPTY..SPACES + 1, 100, &Filed::default());
        let (pages, _session) = opened(&mut cx);
        cx.simulate_locale(&[language]);
        cx.update(&pages, |view, _, cx| view.open(SPACES, cx));
        cx.run_until_parked();
        let drawn = |cx: &TestAppContext| cx.texts().iter().filter(|text| *text == offered).count();
        let before = drawn(&cx);
        let line = format!("pages-block-{LINE}");
        cx.simulate_input(&line, "[");
        cx.simulate_input(&line, "[[");
        cx.run_until_parked();
        assert_eq!(linkable(&pages), [EMPTY, SPACES]);
        assert_eq!(drawn(&cx), before + 2, "{language}: a row for each");
        cx.simulate_field_key(&line, "enter");
        cx.run_until_parked();
        assert_eq!(cx.field_text(&line).as_deref(), Some("Untitled "));
        let (marks, link) = pages.read(|view| {
            let doc = view.doc.as_ref().expect("the page is open");
            let row = doc.row(LINE).expect("the line stands");
            (row.block.inline.marks.clone(), view.link(EMPTY))
        });
        let linked = TextMark {
            range: TextRange::from(0..pages_contract::UNTITLED.len()),
            mark: Mark::Link(link.expect("a page has a link")),
        };
        assert_eq!(marks, [linked]);
    }
}

fn linkable(pages: &Entity<Pages>) -> Vec<PageId> {
    let linked = |choice| match choice {
        Choice::Page(page, _) => page,
        _ => panic!("a page menu lists pages"),
    };
    pages.read(|view| view.menu_choices().into_iter().map(linked).collect())
}

#[test]
fn a_page_menu_finds_pages_by_their_titles_and_asks_once_a_text() {
    let mut cx = TestAppContext::new();
    shared(&cx, 1..4, 100, &Filed::default());
    let (pages, _session) = opened(&mut cx);
    cx.update(&pages, |view, _, cx| view.open(1, cx));
    cx.run_until_parked();
    let line = format!("pages-block-{LINE}");
    cx.simulate_input(&line, "[");
    cx.simulate_input(&line, "[[");
    cx.run_until_parked();
    let first = "the first pages before a word is typed";
    assert_eq!(linkable(&pages), [1, 2, 3], "{first}");
    let Node::Field { claims, .. } = cx.node(&line) else {
        panic!("a line is written in a field");
    };
    let once_they_came = "the arrows step through the pages that came";
    assert!(
        (claims.iter()).any(|claim| claim.key == Key::Named(Named::ArrowDown)),
        "{once_they_came}"
    );

    let host = cx.host();
    host.never::<Asked<pages::Pages>>();
    cx.simulate_input(&line, "[[2");
    let meanwhile = "until the answer, those read whose title holds it";
    assert_eq!(linkable(&pages), [2], "{meanwhile}");
    host.handle::<Asked<pages::Pages>>(|query| {
        let Query::Search { text, .. } = query else {
            return Err(view::host::malformed("not asked in this test".to_owned()));
        };
        assert_eq!(text, "2");
        let hit = |id, in_title| pages::Hit {
            page: made_page(id),
            title: format!("page {id}"),
            in_title,
            block: None,
        };
        Ok(Reply::Hits(answered(vec![hit(22, true), hit(9, false)])))
    });
    let searches = || {
        let asked = host.requests::<Asked<pages::Pages>>();
        let is_search = |query: &&Query| matches!(query, Query::Search { .. });
        asked.iter().filter(is_search).count()
    };
    host.answer_held::<Asked<pages::Pages>>();
    cx.run_until_parked();
    cx.update(&pages, |_, _, cx| cx.notify());
    cx.run_until_parked();
    let by_title = "a page found by its words alone is not offered";
    assert_eq!(linkable(&pages), [22], "{by_title}");
    assert_eq!(searches(), 1, "one read for one text");
}
