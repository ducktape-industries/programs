//! A page deleted and brought back: where it was deleted, from the list later, and where it was open
//! or a link opened it while it was gone.
use std::cell::RefCell;

use pages::{Op, RemovedPage};

use super::left::{Chain, PLANS, Send, at_plans, goes_to, quiet, seated, types};
use super::*;
use crate::removed::Became;

type Asked = view::methods::Query<pages::Pages>;

const ROTA: PageId = 5;
const NOON: u64 = 1_798_459_200_000;

/// The pages the program keeps, by their titles, and those account 15 deleted, the last first.
#[derive(Clone, Default)]
struct Shelf {
    live: Rc<RefCell<Vec<(PageId, &'static str)>>>,
    deleted: Rc<RefCell<Vec<(RemovedPage, &'static str)>>>,
}

fn deleted(page: PageId, title: &'static str, time: Option<u64>) -> (RemovedPage, &'static str) {
    let row = RemovedPage {
        page,
        title: title.to_owned(),
        height: 3,
        time,
    };
    (row, title)
}

impl Shelf {
    fn holding(host: &view::testing::FakeHost) -> Self {
        let shelf = Self::default();
        shelf.live.borrow_mut().push((PLANS, "Harbor plans"));
        let gone = [
            deleted(ROTA, "Workshop rota", Some(NOON)),
            deleted(6, "Old members", None),
        ];
        shelf.deleted.borrow_mut().extend(gone);
        quiet(host);
        host.handle::<view::methods::Query<hierarchy_trait::Asked>>(super::beside::unfiled);
        shelf.is_asked(host);
        let sent = shelf.clone();
        host.handle::<Send>(move |op| Ok(sent.takes(op)));
        shelf
    }

    fn is_asked(&self, host: &view::testing::FakeHost) {
        let asked = self.clone();
        host.handle::<Asked>(move |query| asked.answers(query));
    }

    fn title_of(&self, page: PageId) -> Option<&'static str> {
        let live = self.live.borrow();
        live.iter().find(|held| held.0 == page).map(|held| held.1)
    }

    fn answers(&self, query: Query) -> Result<Reply, view::host::Error> {
        Ok(match query {
            Query::Page { page } => Reply::Page(self.title_of(page).map(|_| made_page(page))),
            Query::Blocks { page, .. } => {
                let text = self.title_of(page).unwrap_or_default().to_owned();
                Reply::Blocks(answered(vec![pages::PageBlock { text, ..title() }]))
            }
            Query::Titles { place, .. } => {
                let live = self.live.borrow();
                let titled = live.iter().map(|(page, title)| pages::Titled {
                    page: *page,
                    title: (*title).to_owned(),
                });
                let is_shared = place == Place::Shared;
                let listed = titled.filter(|_| is_shared).collect();
                Reply::Titles(answered(listed).into())
            }
            Query::Removed { account: 15, .. } => {
                let deleted = self.deleted.borrow();
                let rows = deleted.iter().map(|(row, _)| row.clone()).collect();
                Reply::Removed(answered(rows).into())
            }
            Query::Removed { .. } => Reply::Removed(answered(Vec::new()).into()),
            Query::RemovedBy { page } => {
                let deleted = self.deleted.borrow();
                let is_deleted = deleted.iter().any(|(row, _)| row.page == page);
                Reply::RemovedBy(is_deleted.then_some(15))
            }
            _ => return Err(view::host::malformed("not asked in this test".to_owned())),
        })
    }

    fn takes(&self, op: Op) -> Submitted {
        let (mut live, mut gone) = (self.live.borrow_mut(), self.deleted.borrow_mut());
        match op {
            Op::RemovePage { page } => {
                let at = live.iter().position(|held| held.0 == page);
                let (page, title) = live.remove(at.expect("a page of this test"));
                gone.insert(0, deleted(page, title, Some(NOON)));
            }
            Op::BringBack { page } => {
                let at = gone.iter().position(|(row, _)| row.page == page);
                let (row, title) = gone.remove(at.expect("a page deleted in this test"));
                live.push((row.page, title));
            }
            _ => {}
        }
        Submitted::Applied {
            frame: FRAME,
            until: UNTIL,
            output: Vec::new(),
        }
    }
}

fn at_the_list(touch: bool) -> (TestAppContext, Entity<Pages>, Shelf) {
    let mut cx = TestAppContext::new();
    let shelf = Shelf::holding(&cx.host());
    let session = cx.host().stream::<HostSession>();
    let pages = cx.open::<Pages>();
    cx.simulate_touch(touch);
    sits_down(&mut cx, &session, 15);
    (cx, pages, shelf)
}

fn sits_down(
    cx: &mut TestAppContext,
    session: &view::testing::StreamSender<HostSession>,
    account: u64,
) {
    session.send(seated(account));
    cx.run_until_parked();
}

fn moved(cx: &mut TestAppContext) {
    cx.host().stand::<pages::Pages>().moved();
    cx.run_until_parked();
}

fn deletes_the_open_page(cx: &mut TestAppContext, pages: &Entity<Pages>) {
    cx.update(pages, |view, _, cx| {
        view.open_page.asks_to_remove = true;
        cx.notify();
    });
    cx.run_until_parked();
    cx.simulate_slide_to("pages-remove-confirm");
    cx.run_until_parked();
    moved(cx);
}

fn presses(cx: &mut TestAppContext, id: &str) {
    cx.simulate_click(id);
    cx.run_until_parked();
}

fn is_drawn(cx: &TestAppContext, id: &str) -> bool {
    cx.find(id).is_some()
}

#[test]
fn a_page_just_deleted_comes_back_and_opens_with_one_press_where_it_was_deleted() {
    for touch in [true, false] {
        let (mut cx, pages, _) = at_the_list(touch);
        goes_to(&mut cx, &pages, PLANS);
        deletes_the_open_page(&mut cx, &pages);
        let said = words::page_deleted("Harbor plans");
        assert!(cx.has_text(&said), "{:?}", cx.texts());
        assert!(cx.heard().contains(&said), "{:?}", cx.heard());
        assert_eq!(shown(&mut cx, &pages), (None, None));
        presses(&mut cx, "pages-undo-delete");
        moved(&mut cx);
        assert_eq!(shown(&mut cx, &pages), (None, Some(PLANS)));
        assert!(!cx.has_text(&said), "{:?}", cx.texts());
        assert!(!is_drawn(&cx, "pages-became"), "it stands before her");
    }
}

#[test]
fn a_page_she_deletes_with_its_folder_or_by_a_button_on_it_closes_as_one_deleted_here_does() {
    let (mut cx, pages, shelf) = at_the_list(false);
    goes_to(&mut cx, &pages, PLANS);
    shelf.takes(Op::RemovePage { page: PLANS });
    moved(&mut cx);
    assert!(!cx.has_text(&words::GONE), "{:?}", cx.texts());
    assert!(cx.has_text(&words::page_deleted("Harbor plans")));
    assert_eq!(shown(&mut cx, &pages), (None, None));
    presses(&mut cx, "pages-undo-delete");
    moved(&mut cx);
    assert_eq!(shown(&mut cx, &pages), (None, Some(PLANS)));
}

#[test]
fn a_deletion_put_away_or_gone_on_from_is_said_no_more() {
    let (mut cx, pages, shelf) = at_the_list(false);
    shelf.live.borrow_mut().push((7, "Spring booth"));
    goes_to(&mut cx, &pages, PLANS);
    deletes_the_open_page(&mut cx, &pages);
    goes_to(&mut cx, &pages, 7);
    assert!(!is_drawn(&cx, "pages-became"), "{:?}", cx.texts());
    deletes_the_open_page(&mut cx, &pages);
    assert!(cx.has_text(&words::page_deleted("Spring booth")));
    presses(&mut cx, "pages-became-dismiss");
    assert!(!is_drawn(&cx, "pages-became"), "{:?}", cx.texts());
}

#[test]
fn a_deletion_said_goes_by_itself_and_the_page_still_waits_in_deleted_pages() {
    for touch in [true, false] {
        let (mut cx, pages, _) = at_the_list(touch);
        goes_to(&mut cx, &pages, PLANS);
        deletes_the_open_page(&mut cx, &pages);
        assert!(is_drawn(&cx, "pages-undo-delete"), "{:?}", cx.texts());
        cx.simulate_seconds(15);
        assert!(!is_drawn(&cx, "pages-became"), "{:?}", cx.texts());
        presses(&mut cx, "pages-deleted");
        presses(&mut cx, &format!("pages-bring-back-{PLANS}"));
        moved(&mut cx);
        assert!(cx.has_text(&words::page_is_back("Harbor plans")));
        cx.simulate_seconds(15);
        assert!(!is_drawn(&cx, "pages-became"), "{:?}", cx.texts());
        assert!(
            is_drawn(&cx, &format!("pages-tree-{PLANS}")),
            "{:?}",
            cx.texts()
        );
    }
}

#[test]
fn an_undo_the_program_refuses_says_why_and_can_be_pressed_again() {
    let (mut cx, pages, shelf) = at_the_list(false);
    goes_to(&mut cx, &pages, PLANS);
    deletes_the_open_page(&mut cx, &pages);
    cx.host().refuse::<Send>("unavailable", "The node is gone");
    presses(&mut cx, "pages-undo-delete");
    let (note, open) = shown(&mut cx, &pages);
    let note = note.unwrap_or_default();
    assert!(note.contains("The node is gone"), "{note}");
    assert_eq!(open, None);
    presses(&mut cx, "pages-note-dismiss");
    cx.host().handle::<Send>(move |op| Ok(shelf.takes(op)));
    presses(&mut cx, "pages-undo-delete");
    assert_eq!(shown(&mut cx, &pages), (None, Some(PLANS)));
}

#[test]
fn an_undo_answered_after_she_went_to_another_page_leaves_that_one_open() {
    let (mut cx, pages, shelf) = at_the_list(false);
    shelf.live.borrow_mut().push((7, "Spring booth"));
    goes_to(&mut cx, &pages, PLANS);
    deletes_the_open_page(&mut cx, &pages);
    cx.host().never::<Send>();
    presses(&mut cx, "pages-undo-delete");
    assert!(cx.interactivity("pages-undo-delete").aria.busy);
    goes_to(&mut cx, &pages, 7);
    cx.host().handle::<Send>(move |op| Ok(shelf.takes(op)));
    cx.host().answer_held::<Send>();
    cx.run_until_parked();
    assert_eq!(shown(&mut cx, &pages), (None, Some(7)));
    assert!(cx.has_text(&words::page_is_back("Harbor plans")));
    presses(&mut cx, "pages-open-told");
    assert_eq!(shown(&mut cx, &pages), (None, Some(PLANS)));
}

#[test]
fn what_she_deleted_is_listed_after_her_pages_and_each_comes_back_from_there() {
    for touch in [true, false] {
        let (mut cx, pages, _) = at_the_list(touch);
        assert!(cx.has_text(&words::DELETED_PAGES), "{:?}", cx.texts());
        assert!(!cx.has_text("Workshop rota"), "folded");
        assert!(!is_drawn(&cx, "pages-bring-back-5"));
        presses(&mut cx, "pages-deleted");
        for said in [
            "Workshop rota",
            &words::deleted_at(NOON),
            "Old members",
            &words::BRING_BACK,
        ] {
            assert!(cx.has_text(said), "{said}: {:?}", cx.texts());
        }
        let dated = |text: &String| text.starts_with("Deleted ") & (*text != *words::DELETED_PAGES);
        let dated = cx.texts().iter().filter(|text| dated(text)).count();
        assert_eq!(dated, 1, "no time is said where none was kept");
        presses(&mut cx, "pages-bring-back-5");
        moved(&mut cx);
        assert!(!is_drawn(&cx, "pages-bring-back-5"), "{:?}", cx.texts());
        assert!(is_drawn(&cx, "pages-bring-back-6"), "{:?}", cx.texts());
        assert!(is_drawn(&cx, "pages-tree-5"), "{:?}", cx.texts());
        assert_eq!(shown(&mut cx, &pages), (None, None), "the list stays");
        let said = words::page_is_back("Workshop rota");
        assert!(cx.has_text(&said) & cx.heard().contains(&said));
        presses(&mut cx, "pages-open-told");
        assert_eq!(shown(&mut cx, &pages), (None, Some(ROTA)));
    }
}

#[test]
fn what_she_deleted_stands_under_what_a_search_finds_and_nowhere_once_none_is_left() {
    let (mut cx, _, shelf) = at_the_list(false);
    cx.simulate_input(crate::search::FIELD, "rota");
    cx.run_until_parked();
    presses(&mut cx, "pages-deleted");
    assert!(is_drawn(&cx, "pages-bring-back-5"), "{:?}", cx.texts());
    shelf.deleted.borrow_mut().clear();
    moved(&mut cx);
    assert!(!is_drawn(&cx, "pages-deleted"), "{:?}", cx.texts());
}

#[test]
fn another_account_on_this_device_reads_nothing_of_what_the_one_before_deleted() {
    let mut cx = TestAppContext::new();
    let _shelf = Shelf::holding(&cx.host());
    let session = cx.host().stream::<HostSession>();
    let pages = cx.open::<Pages>();
    sits_down(&mut cx, &session, 15);
    goes_to(&mut cx, &pages, PLANS);
    deletes_the_open_page(&mut cx, &pages);
    presses(&mut cx, "pages-deleted");
    assert!(cx.has_text("Workshop rota"));
    sits_down(&mut cx, &session, 18);
    assert!(!is_drawn(&cx, "pages-became"), "{:?}", cx.texts());
    assert!(!is_drawn(&cx, "pages-deleted"), "{:?}", cx.texts());
}

/// The program answers no row of a page that is gone, and keeps all it held.
fn plans_go(cx: &mut TestAppContext, chain: &Chain) {
    let kept = chain.clone();
    cx.host().handle::<Asked>(move |query| match query {
        Query::Page { .. } => Ok(Reply::Page(None)),
        query => kept.answer(query),
    });
    moved(cx);
    assert!(cx.has_text(&words::GONE), "{:?}", cx.texts());
}

fn plans_come_back(cx: &mut TestAppContext, chain: &Chain) {
    chain.answers(&cx.host());
    moved(cx);
    assert!(!cx.has_text(&words::GONE), "{:?}", cx.texts());
}

#[test]
fn a_page_that_comes_back_where_it_is_open_is_said_to_be_gone_no_more() {
    let (mut cx, pages, chain) = at_plans();
    let sent = cx.host().requests::<Send>().len();
    for _ in 0..2 {
        plans_go(&mut cx, &chain);
        plans_come_back(&mut cx, &chain);
    }
    assert_eq!(shown(&mut cx, &pages), (None, Some(PLANS)));
    assert_eq!(cx.host().requests::<Send>().len(), sent);
}

#[test]
fn what_was_typed_in_a_page_as_it_went_lands_once_after_it_comes_back() {
    for is_refused in [true, false] {
        let (mut cx, _, chain) = at_plans();
        types(&mut cx, "Harbor plans");
        plans_go(&mut cx, &chain);
        if is_refused {
            cx.host().refuse::<Send>("not_found", "there is no page 3");
            cx.host().answer_held::<Send>();
            cx.run_until_parked();
        }
        chain.takes_edits_of(&cx.host(), 15);
        plans_come_back(&mut cx, &chain);
        if !is_refused {
            cx.host().answer_held::<Send>();
        }
        moved(&mut cx);
        assert_eq!(chain.title(PLANS), "Harbor plans", "refused: {is_refused}");
        assert!(cx.has_text(&words::SAVED), "{:?}", cx.texts());
    }
}

#[test]
fn a_page_a_link_opens_while_it_is_gone_opens_there_once_it_is_brought_back() {
    let mut cx = TestAppContext::new();
    let shelf = Shelf::holding(&cx.host());
    cx.host().never::<Asked>();
    let routes = cx.host().stream::<HostRoute>();
    let pages = cx.open::<Pages>();
    routes.send(ROTA.to_string());
    cx.run_until_parked();
    shelf.is_asked(&cx.host());
    cx.host().answer_held::<Asked>();
    cx.run_until_parked();
    assert_eq!(
        shown(&mut cx, &pages),
        (None, None),
        "it is said where it would stand"
    );
    assert!(cx.has_text(&words::GONE), "{:?}", cx.texts());
    shelf.takes(Op::BringBack { page: ROTA });
    moved(&mut cx);
    assert_eq!(shown(&mut cx, &pages), (None, Some(ROTA)));
}

#[test]
fn what_became_of_a_page_is_said_in_korean() {
    let (mut cx, pages, _) = at_the_list(false);
    cx.simulate_locale(&["ko-KR"]);
    cx.run_until_parked();
    goes_to(&mut cx, &pages, PLANS);
    deletes_the_open_page(&mut cx, &pages);
    presses(&mut cx, "pages-deleted");
    let given = ["Harbor plans", "Workshop rota", "Old members"];
    assert_eq!(cx.left_in_english(&given), [""; 0]);
    let became = pages.read(|view| view.removed.told.clone().map(|told| told.became));
    assert_eq!(became, Some(Became::Deleted));
}
