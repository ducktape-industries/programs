use std::cell::RefCell;
use std::collections::BTreeMap;

use hierarchy_trait::{
    Child, Level, Listed, PageRequest, PageResponse as Listing, Query as Asks, Reply as Answers,
    Sits, Stands, Step,
};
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

pub(super) fn unfiled(query: Asks) -> Result<Answers, view::host::Error> {
    placing(&BTreeMap::new(), query)
}

fn placing(
    filed: &BTreeMap<PageId, Vec<PageId>>,
    query: Asks,
) -> Result<Answers, view::host::Error> {
    let above = |page: PageId| {
        let mut levels = filed.iter();
        let level = levels.find(|(_, pages)| pages.contains(&page));
        level.map(|(above, _)| *above)
    };
    let read = |child: &Child| match child {
        Child::Resource(address) => page_of(address).expect("a page"),
        Child::Folder(_) => panic!("a page is asked of alone"),
    };
    Ok(match query {
        Asks::Located { children } => {
            let stands = |child: &Child| {
                let mut within = Vec::new();
                let mut page = read(child);
                while let Some(parent) = above(page) {
                    within.insert(0, Step::Resource(at(parent)));
                    page = parent;
                }
                let position = Vec::new();
                Stands::At(Sits { within, position })
            };
            Answers::Located(children.iter().map(stands).collect())
        }
        Asks::Kept { addresses } => Answers::Kept(vec![None; addresses.len()]),
        Asks::Beneath { levels, .. } => {
            let listing = |level: &Level| {
                let Level::Under(child) = level else {
                    panic!("what is under a page is asked for alone");
                };
                let pages = filed.get(&read(child)).cloned().unwrap_or_default();
                Listing {
                    height: 1,
                    items: pages.into_iter().map(at).map(Listed::Resource).collect(),
                    next: None,
                }
            };
            Answers::Beneath(levels.iter().map(listing).collect())
        }
        Asks::Emptying { .. } => panic!("Pages never asks how a folder is emptied"),
    })
}

pub(super) fn workspace_answers(cx: &TestAppContext, filed: &Filed) {
    let (host, filed) = (cx.host(), filed.clone());
    host.handle::<Asked<hierarchy_trait::Asked>>(move |query| placing(&filed.borrow(), query));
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
            Query::Titles { .. } => Reply::Titles(answered(Vec::<Titled>::new()).into()),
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
        Line::Link { link, depth, .. } => format!("{}{link}", "  ".repeat(depth)),
        Line::More { .. } => "…".to_owned(),
    };
    pages.read(|view| view.lines(false).into_iter().map(word).collect())
}

fn levels_read(cx: &TestAppContext) -> usize {
    let asked = cx.host().requests::<Asked<hierarchy_trait::Asked>>();
    let one = PageRequest::first(1);
    let level = |query: &&Asks| matches!(query, Asks::Beneath { page, .. } if *page != one);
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

fn with_tasks(cx: &TestAppContext, filed: BTreeMap<PageId, Vec<PageId>>) {
    use view::methods::{BlobSection, NamedQuery, Sectioned};

    shared(cx, 1..3, 100, &Rc::new(RefCell::new(filed.clone())));
    let host = cx.host();
    host.handle::<Asked<hierarchy_trait::Asked>>(move |query| {
        let mut answer = placing(&filed, query)?;
        if let Answers::Beneath(levels) = &mut answer {
            let [first, second, third] =
                [7, 8, 9].map(|n| Listed::Resource(format!("@ducktape-industries/task/{n}")));
            for level in levels {
                level.items.insert(0, first.clone());
                level.items.extend([second.clone(), third.clone()]);
            }
        }
        Ok(answer)
    });
    host.handle::<Asked<programs_role::Contract>>(|query| match query {
        programs_role::Query::Program(program) => Ok(programs_role::Reply::Program {
            height: 3,
            entry: Some(programs_role::Entry {
                program,
                code: abi::BlobId::Sha256([1; 32]),
                params: Vec::new(),
            }),
        }),
        programs_role::Query::Names { names, .. } => Ok(programs_role::mock::held(names, None)),
        _ => Err(view::host::malformed("not asked in this test".to_owned())),
    });
    host.handle::<BlobSection>(|ask| {
        let section = (ask.name == ::program::schema::SECTION)
            .then(|| abi::encode(&::program::schema::interface::<pages::Pages>()));
        Ok(Some(Sectioned { section }))
    });
    host.handle::<NamedQuery>(|call| {
        assert_eq!(call.target, "ducktape-industries/task");
        let Query::LinkPreviews(asked) = abi::decode(&call.body).unwrap() else {
            panic!("a question of titles");
        };
        let items = asked.paths.into_iter().map(|path| {
            let title = format!("task {}", path[0]);
            (path, Some(title))
        });
        Ok(abi::encode(&Reply::LinkPreviews(answered(items.collect()))))
    });
}

fn shown_entries(cx: &TestAppContext) -> Vec<String> {
    cx.texts()
        .into_iter()
        .filter(|text| text.starts_with("page ") || text.starts_with("task "))
        .collect()
}

#[test]
fn unfolding_shows_and_opens_tasks_in_workspace_order_with_or_without_pages() {
    let task = ducklink::on_chain(super::left::CHAIN, "@ducktape-industries/task/7").unwrap();
    let row = format!("pages-tree-link-{task}");
    for (touch, width) in [(false, 1440.), (true, 390.)] {
        for mixed in [false, true] {
            let mut cx = TestAppContext::new();
            let below = if mixed { vec![2] } else { Vec::new() };
            with_tasks(&cx, BTreeMap::from([(1, below)]));
            let (_pages, _session) = opened(&mut cx);
            cx.simulate_resize(width, 844.);
            cx.simulate_touch(touch);
            cx.run_until_parked();
            assert!(cx.find(&row).is_none());
            cx.simulate_click("pages-tree-fold-1");
            cx.run_until_parked();
            let expected = match mixed {
                true => ["page 1", "task 7", "page 2", "task 8", "task 9"],
                false => ["page 1", "task 7", "task 8", "task 9", "page 2"],
            };
            assert_eq!(shown_entries(&cx), expected);
            if touch {
                cx.simulate_click(&row);
            } else {
                let tree = "pages-shared-list";
                cx.simulate_focus(tree);
                for key in ["right", "left", "right", "enter"] {
                    cx.simulate_key_down(tree, key);
                    cx.run_until_parked();
                }
            }
            cx.run_until_parked();
            let visits = cx.host().visited(view::methods::LinkPlace::Here);
            assert_eq!(visits, [task.as_str()]);
            cx.simulate_click("pages-tree-fold-1");
            cx.run_until_parked();
            assert!(cx.find(&row).is_none());
        }
    }
}

#[test]
fn tasks_that_two_levels_both_hold_stand_once_until_the_old_level_is_folded() {
    let mut cx = TestAppContext::new();
    with_tasks(&cx, BTreeMap::from([(1, vec![]), (2, vec![])]));
    let (_pages, _session) = opened(&mut cx);
    for fold in ["pages-tree-fold-1", "pages-tree-fold-2"] {
        cx.simulate_click(fold);
        cx.run_until_parked();
    }
    let tasks = ["page 1", "task 7", "task 8", "task 9", "page 2"];
    assert_eq!(shown_entries(&cx), tasks);
    cx.simulate_click("pages-tree-fold-1");
    cx.run_until_parked();
    let moved = ["page 1", "page 2", "task 7", "task 8", "task 9"];
    assert_eq!(shown_entries(&cx), moved);
}

#[test]
fn a_page_two_levels_read_at_two_heights_both_hold_stands_once() {
    let mut cx = TestAppContext::new();
    shared(&cx, 1..3, 100, &Filed::default());
    let before = BTreeMap::from([(1, vec![2])]);
    let turned_round = BTreeMap::from([(1, vec![2]), (2, vec![1])]);
    let host = cx.host();
    host.handle::<Asked<hierarchy_trait::Asked>>(move |query| match query {
        Asks::Located { .. } => placing(&before, query),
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
        .refuse::<Asked<hierarchy_trait::Asked>>(refused, "no program fills it");
    let (pages, _session) = opened(&mut cx);
    assert_eq!(titles(&pages), ["page 1", "page 2", "page 3"]);
}

#[test]
fn a_page_its_reader_alone_reads_has_a_lock_in_the_list_and_in_a_search() {
    let mut cx = TestAppContext::new();
    shared(&cx, 1..4, 100, &Filed::default());
    let host = cx.host();
    host.handle::<Asked<hierarchy_trait::Asked>>(|query| match query {
        Asks::Kept { addresses } => {
            let keeper = |address: &String| (page_of(address) == Some(2)).then_some(15);
            Ok(Answers::Kept(addresses.iter().map(keeper).collect()))
        }
        _ => unfiled(query),
    });
    host.handle::<Asked<pages::Pages>>(|query| {
        let title = |page: PageId| format!("page {page}");
        let within = |place| match place {
            Place::Shared => vec![1, 2, 3],
            Place::Home(_) => vec![9],
        };
        let titled = |page| Titled {
            page,
            title: title(page),
        };
        let hit = |page| pages::Hit {
            page: made_page(page),
            title: title(page),
            in_title: true,
            block: None,
        };
        Ok(match query {
            Query::Titles { place, .. } => {
                let rows = within(place).into_iter().map(titled).collect();
                Reply::Titles(answered(rows).into())
            }
            Query::Search { place, .. } => {
                Reply::Hits(answered(within(place).into_iter().map(hit).collect()))
            }
            _ => return Err(view::host::malformed("not asked in this test".to_owned())),
        })
    });
    let session = host.stream::<HostSession>();
    cx.open::<Pages>();
    session.send(seated(15));
    cx.run_until_parked();
    let drawn = |cx: &TestAppContext| -> Vec<String> {
        let heads = ["Workspace", "Mine"];
        let is_listed = |text: &String| heads.contains(&text.as_str()) | text.starts_with("page ");
        cx.texts().into_iter().filter(is_listed).collect()
    };
    let by_place = ["Workspace", "page 1", "page 2", "page 3", "Mine", "page 9"];
    assert_eq!(drawn(&cx), by_place);
    let alone = |cx: &TestAppContext, id: &str| {
        let told = cx.interactivity(id).aria.description.as_deref();
        told == Some("Only you can read it")
    };
    assert_eq!(
        [1, 2, 9].map(|page| alone(&cx, &format!("pages-tree-{page}"))),
        [false, true, false]
    );
    cx.simulate_input(crate::search::FIELD, "page");
    cx.run_until_parked();
    assert!(cx.find("pages-hit-2").is_some(), "{:?}", cx.texts());
    assert_eq!(drawn(&cx), by_place, "found by a search");
    assert_eq!(
        [1, 2, 9].map(|page| alone(&cx, &format!("pages-hit-{page}"))),
        [false, true, false]
    );
}

#[test]
fn a_page_with_no_title_is_offered_in_its_readers_language_and_linked_in_one_everyone_reads() {
    for (language, offered) in words::UNTITLED.in_each() {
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
