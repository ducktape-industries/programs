//! A page asked for, gone or read again while another stands on the screen, and what was asked of the
//! program as it ended.
use pages::{BlockEdit, Op};
use view::methods::{ChainHeads, ChainTx, Head, Located, NamedChanges, Outcome, Receipt, Tx};

use super::left::{CHAIN, Chain, NOTES, PLANS, Send, at_plans, goes_to, seated};
use super::*;

type Asked = view::methods::Query<pages::Pages>;

fn follows(cx: &mut TestAppContext, routes: &view::testing::StreamSender<HostRoute>, page: PageId) {
    routes.send(page.to_string());
    cx.run_until_parked();
}

fn finds(cx: &mut TestAppContext) {
    cx.simulate_focus("pages-block-0");
    cx.simulate_key_down("pages-block-0", "ctrl-f");
    cx.run_until_parked();
}

fn is_finding(cx: &TestAppContext) -> bool {
    cx.find(crate::find::FIELD).is_some()
}

fn hears_the_chain(cx: &TestAppContext) -> view::testing::StreamSender<ChainHeads> {
    let _ = cx.host().stream::<NamedChanges>();
    cx.host().handle::<ChainTx>(|_| Ok(None));
    cx.host().stream::<ChainHeads>()
}

fn goes_in_doubt(cx: &TestAppContext) {
    cx.host().handle::<Send>(|_| {
        Ok(Submitted::InDoubt {
            frame: FRAME,
            until: UNTIL,
        })
    });
}

fn a_block_carried_it(cx: &TestAppContext) {
    let receipt = Receipt {
        program: pages::PROGRAM.into(),
        outcome: Outcome::Applied { output: Vec::new() },
        events: Vec::new(),
        nested: Vec::new(),
    };
    let tx = Tx {
        hash: FRAME,
        receipt: Some(receipt),
        ..Tx::default()
    };
    let located = Located {
        tx,
        ..Located::default()
    };
    cx.host()
        .handle::<ChainTx>(move |_| Ok(Some(located.clone())));
}

fn past_the_last_block(cx: &mut TestAppContext, heads: &view::testing::StreamSender<ChainHeads>) {
    heads.send(Head {
        height: UNTIL + 1,
        ..Head::default()
    });
    cx.run_until_parked();
}

#[test]
fn a_page_stays_whole_until_the_one_asked_for_is_read_and_none_of_it_goes_on_with_that_one() {
    let (mut cx, pages, chain) = at_plans();
    let routes = cx.host().stream::<HostRoute>();
    finds(&mut cx);
    assert!(is_finding(&cx));
    cx.host().never::<Asked>();
    follows(&mut cx, &routes, NOTES);
    assert_eq!(shown(&mut cx, &pages).1, Some(PLANS));
    assert!(is_finding(&cx), "the page on the screen is as it was");
    chain.answers(&cx.host());
    cx.host().answer_held::<Asked>();
    cx.run_until_parked();
    assert_eq!(shown(&mut cx, &pages).1, Some(NOTES));
    assert!(!is_finding(&cx), "what was looked for was the other page's");
}

#[test]
fn going_back_to_the_page_on_the_screen_lets_go_of_the_one_still_being_read() {
    let (mut cx, pages, chain) = at_plans();
    let routes = cx.host().stream::<HostRoute>();
    cx.host().never::<Asked>();
    follows(&mut cx, &routes, NOTES);
    follows(&mut cx, &routes, PLANS);
    chain.answers(&cx.host());
    cx.host().answer_held::<Asked>();
    cx.run_until_parked();
    assert_eq!(shown(&mut cx, &pages), (None, Some(PLANS)));
}

#[test]
fn a_page_someone_else_deleted_is_said_to_be_gone_where_it_is_open() {
    let (mut cx, _, chain) = at_plans();
    let node = cx.host().stand::<pages::Pages>();
    chain.0.borrow_mut().remove(&PLANS);
    node.moved();
    cx.run_until_parked();
    assert!(cx.has_text(&words::GONE), "{:?}", cx.texts());
}

fn may_cancel(cx: &TestAppContext) -> bool {
    cx.interactivity("pages-remove-cancel").on_click.is_some()
}

#[test]
fn a_deletion_asks_whether_to_delete_the_page_and_says_how_it_comes_back_and_what_it_leaves() {
    let ask = "Delete this page? You can bring it back later from Deleted pages. The pages under it are not deleted.";
    assert!(ask.contains(words::DELETED_PAGES.said()));
    let (mut cx, _, _) = at_plans();
    assert!(!cx.has_text(ask) && !cx.heard().iter().any(|told| told == ask));
    cx.simulate_click("pages-remove");
    cx.run_until_parked();
    assert!(cx.has_text(ask), "{:?}", cx.texts());
    assert!(
        cx.heard().iter().any(|told| told == ask),
        "{:?}",
        cx.heard()
    );
}

#[test]
fn a_deletion_in_doubt_waits_for_its_end_and_closes_the_page_only_if_it_was_deleted() {
    for is_carried in [true, false] {
        let (mut cx, pages, chain) = at_plans();
        let node = cx.host().stand::<pages::Pages>();
        let heads = hears_the_chain(&cx);
        goes_in_doubt(&cx);
        cx.simulate_click("pages-remove");
        cx.run_until_parked();
        cx.simulate_slide_to("pages-remove-confirm");
        cx.run_until_parked();
        assert_eq!(shown(&mut cx, &pages), (None, Some(PLANS)));
        assert!(!may_cancel(&cx), "it is on its way");
        if is_carried {
            chain.0.borrow_mut().remove(&PLANS);
            node.moved();
            cx.run_until_parked();
            assert_eq!(shown(&mut cx, &pages), (None, Some(PLANS)), "her own");
            a_block_carried_it(&cx);
        }
        past_the_last_block(&mut cx, &heads);
        let (note, open) = shown(&mut cx, &pages);
        let told = pages.read(|view| view.removed.told.is_some());
        assert_eq!((told, note.is_some()), (is_carried, !is_carried));
        assert_eq!(open, (!is_carried).then_some(PLANS));
        assert!(cx.find("pages-remove-confirm").is_none());
    }
}

#[test]
fn a_page_someone_else_deleted_first_is_said_to_be_gone_once_ones_own_deletion_is_refused() {
    let (mut cx, _, chain) = at_plans();
    let node = cx.host().stand::<pages::Pages>();
    cx.simulate_click("pages-remove");
    cx.run_until_parked();
    cx.simulate_slide_to("pages-remove-confirm");
    cx.run_until_parked();
    chain.0.borrow_mut().remove(&PLANS);
    node.moved();
    cx.run_until_parked();
    assert!(
        !cx.has_text(&words::GONE),
        "how her own ends is not known yet"
    );
    cx.host().refuse::<Send>("not_found", "there is no page 3");
    cx.host().answer_held::<Send>();
    cx.run_until_parked();
    assert!(cx.has_text(&words::GONE), "{:?}", cx.texts());
}

#[test]
fn a_deletion_on_its_way_is_not_asked_for_again_on_coming_back_to_the_page() {
    let (mut cx, pages, _) = at_plans();
    cx.simulate_click("pages-remove");
    cx.run_until_parked();
    cx.simulate_slide_to("pages-remove-confirm");
    cx.run_until_parked();
    goes_to(&mut cx, &pages, NOTES);
    assert!(
        cx.find("pages-remove-confirm").is_none(),
        "of the page left"
    );
    goes_to(&mut cx, &pages, PLANS);
    assert!(cx.find("pages-remove-confirm").is_some());
    assert!(!may_cancel(&cx), "it is on its way");
}

#[test]
fn a_page_put_where_its_reader_may_not_read_says_so_where_it_is_open() {
    let (mut cx, pages, _) = at_plans();
    let node = cx.host().stand::<pages::Pages>();
    let why = "page 3 is in account 18's personal folder";
    cx.host()
        .handle::<Asked>(move |_| Err(view::host::Error::new("unauthorized", why)));
    node.moved();
    cx.run_until_parked();
    let (note, open) = shown(&mut cx, &pages);
    let note = note.unwrap_or_default();
    assert!(note.contains("personal folder"), "{note}");
    assert_eq!(open, Some(PLANS), "what she read stays with her");
}

#[test]
fn a_page_whose_making_was_in_doubt_opens_once_a_block_carried_it_and_is_said_when_none_did() {
    for is_carried in [true, false] {
        let mut cx = TestAppContext::new();
        let landed = Rc::new(Cell::new(false));
        answer(&cx, landed.clone());
        let heads = hears_the_chain(&cx);
        goes_in_doubt(&cx);
        let pages = cx.open::<Pages>();
        cx.run_until_parked();
        for _ in 0..2 {
            cx.update(&pages, |view, _, cx| view.new_page(Place::Shared, cx));
            cx.run_until_parked();
        }
        let sent = cx.host().requests::<Send>();
        assert_eq!(sent.len(), 1, "one page is made for two presses");
        assert_eq!(shown(&mut cx, &pages), (None, None));
        if is_carried {
            landed.set(true);
            a_block_carried_it(&cx);
        }
        past_the_last_block(&mut cx, &heads);
        let (note, open) = shown(&mut cx, &pages);
        assert_eq!(open, is_carried.then_some(7));
        assert_eq!(note.is_none(), is_carried, "{note:?}");
    }
}

#[test]
fn a_page_made_after_its_maker_went_elsewhere_does_not_take_her_screen() {
    let (mut cx, pages, chain) = at_plans();
    let routes = cx.host().stream::<HostRoute>();
    cx.update(&pages, |view, _, cx| view.new_page(Place::Shared, cx));
    cx.run_until_parked();
    follows(&mut cx, &routes, NOTES);
    chain.takes_edits_of(&cx.host(), 15);
    cx.host().answer_held::<Send>();
    cx.run_until_parked();
    assert_eq!(chain.0.borrow().len(), 3, "the page is made");
    assert_eq!(shown(&mut cx, &pages), (None, Some(NOTES)));
}

fn pictured(chain: &Chain, path: &str) {
    chain.carry(
        15,
        Op::Edit {
            page: PLANS,
            tag: 1,
            edits: vec![BlockEdit::Insert {
                block: 5,
                parent: None,
                after: Some(pages::TITLE),
                kind: pages::Kind::Image { url: path.into() },
                text: "a canvas".into(),
                marks: Vec::new(),
            }],
        },
    );
}

fn holds_the_picture(cx: &TestAppContext, object: [u8; 32]) {
    let mut png = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    png.extend(13u32.to_be_bytes());
    png.extend(b"IHDR");
    png.extend(2296u32.to_be_bytes());
    png.extend(1488u32.to_be_bytes());
    let host = cx.host();
    host.handle::<view::methods::Query<files_trait::Asked>>(move |query| match query {
        files_trait::Query::Begins { .. } => {
            Ok(files_trait::Reply::Contents(files_trait::Contents {
                snapshot: files_trait::Snapshot::named(files_trait::BlobId::Sha256(object)),
                bytes: png.clone(),
                ends: true,
            }))
        }
        files_trait::Query::Stands { path } => {
            let entry = files_trait::EntryInfo {
                path,
                node: files_trait::Node::File {
                    file: files_trait::BlobId::Sha256(object),
                    size: 3,
                    exec: false,
                },
                meta: Default::default(),
            };
            Ok(files_trait::Reply::Stood(files_trait::Stood {
                snapshot: None,
                entry: Some(entry),
            }))
        }
        files_trait::Query::Held { .. } => Ok(files_trait::Reply::Held(Some(files_trait::Held {
            size: 3,
            meta: Default::default(),
            sealed: false,
            pieces: vec![files_trait::Piece {
                blob: files_trait::BlobId::Sha256(object),
                len: 3,
            }],
        }))),
        _ => Err(view::host::malformed("not asked in this test".to_owned())),
    });
}

fn drawn_from(cx: &TestAppContext) -> Option<Vec<String>> {
    match cx.find("pages-image-5")? {
        view::wire::Node::Image {
            data: Some(view::wire::ImageData::Blobs(blobs)),
            ..
        } => Some(blobs.clone()),
        _ => None,
    }
}

#[test]
fn a_picture_that_could_not_be_read_is_drawn_as_its_file_lands_and_again_as_it_is_replaced() {
    let (mut cx, _, chain) = at_plans();
    let host = cx.host();
    let (page, file) = (
        host.stand::<pages::Pages>(),
        host.stand::<files_trait::Asked>(),
    );
    host.handle::<view::methods::Query<files_trait::Asked>>(|_| {
        Err(view::host::Error::new("not_found", "no file is there yet"))
    });
    pictured(&chain, "/shared/design/a.png");
    page.moved();
    cx.run_until_parked();
    assert_eq!(drawn_from(&cx), None);
    for object in [[6; 32], [9; 32]] {
        holds_the_picture(&cx, object);
        file.moved();
        cx.run_until_parked();
        let named = format!("sha256:{}", abi::hex(&object[..]));
        assert_eq!(drawn_from(&cx), Some(vec![named]));
    }
}

#[test]
fn a_picture_named_by_its_files_link_is_drawn() {
    let (mut cx, _, chain) = at_plans();
    let page = cx.host().stand::<pages::Pages>();
    holds_the_picture(&cx, [6; 32]);
    let tail = ["shared", "design", "a.png"];
    cx.host().fills(files_trait::NAME, Some("acme/disk"));
    let link = ducklink::mint(CHAIN, "acme/disk", &tail).unwrap();
    pictured(&chain, &link);
    page.moved();
    cx.run_until_parked();
    let named = format!("sha256:{}", abi::hex(&[6; 32]));
    assert_eq!(drawn_from(&cx), Some(vec![named]));
}

#[test]
fn another_account_on_the_page_begins_with_none_of_what_the_last_one_had_open() {
    let (mut cx, pages, _) = at_plans();
    let session = cx.host().stream::<HostSession>();
    goes_to(&mut cx, &pages, PLANS);
    finds(&mut cx);
    session.send(Session {
        connected: true,
        chain_id: CHAIN.to_owned(),
        account: Some(16),
        ..Session::default()
    });
    cx.run_until_parked();
    assert!(!is_finding(&cx));
}

#[test]
fn a_page_still_being_read_for_one_account_is_read_anew_for_the_next() {
    let (mut cx, pages, chain) = at_plans();
    let routes = cx.host().stream::<HostRoute>();
    let session = cx.host().stream::<HostSession>();
    cx.host().never::<Asked>();
    follows(&mut cx, &routes, NOTES);
    let reads = |cx: &TestAppContext| {
        let asked = cx.host().requests::<Asked>();
        let of_notes = |query: &&Query| matches!(query, Query::Page { page: NOTES });
        asked.iter().filter(of_notes).count()
    };
    let as_the_first = reads(&cx);
    session.send(seated(16));
    cx.run_until_parked();
    assert_eq!(reads(&cx), as_the_first + 1);
    chain.answers(&cx.host());
    cx.host().answer_held::<Asked>();
    cx.run_until_parked();
    assert_eq!(pages.read(Pages::open_key), Some((Some(16), NOTES)));
}

#[test]
fn what_history_could_not_read_says_why() {
    const WHY: &str = "The node is gone";
    let mut cx = TestAppContext::new();
    let version = pages::Version {
        n: 1,
        seq: 5,
        by: 18,
        height: 5,
        note: String::new(),
        marks: Vec::new(),
    };
    answer(&cx, Rc::new(Cell::new(true)));
    cx.host().handle::<Asked>(move |query| match query {
        Query::RunHeads { .. } => heads(vec![ran(9)], None),
        Query::Versions { .. } => Ok(Reply::Versions(answered(vec![version.clone()]))),
        Query::RunBlocks { .. } | Query::ChangedSince { .. } => {
            Err(view::host::Error::new("unavailable", WHY))
        }
        _ => Err(view::host::malformed("not asked in this test".to_owned())),
    });
    let pages = cx.open::<Pages>();
    cx.simulate_resize(1800., 1000.);
    cx.run_until_parked();
    cx.update(&pages, |view, _, cx| {
        view.me = Some(15);
        let sync = crate::sync::Sync::of(PLANS, 9, crate::sync::Tree::of(vec![title()]));
        view.doc = Some(crate::doc::Doc::of(made_page(PLANS), sync, 100));
        view.show_history(cx);
    });
    cx.run_until_parked();
    let says_why = |cx: &TestAppContext| cx.texts().iter().any(|text| text.contains(WHY));
    assert!(!says_why(&cx), "{:?}", cx.texts());
    let presses = |cx: &mut TestAppContext, id: &str| {
        cx.simulate_click(id);
        cx.run_until_parked();
    };
    for row in ["pages-version-1-since", "pages-run-9-open"] {
        presses(&mut cx, row);
        assert!(says_why(&cx), "{row}: {:?}", cx.texts());
        presses(&mut cx, row);
        assert!(!says_why(&cx), "{row}: {:?}", cx.texts());
    }
}

fn lists_one(cx: &TestAppContext) {
    answer(cx, Rc::new(Cell::new(true)));
    let filed = super::beside::unfiled;
    cx.host()
        .handle::<view::methods::Query<hierarchy_trait::Asked>>(filed);
    let titles = |rows| Reply::Titles(answered(rows).into());
    let plans = pages::Titled {
        page: PLANS,
        title: "The harbor".to_owned(),
    };
    cx.host().handle::<Asked>(move |query| match query {
        Query::Titles {
            place: Place::Shared,
            ..
        } => Ok(titles(vec![plans.clone()])),
        Query::Titles { .. } => Ok(titles(Vec::new())),
        Query::Page { page } => Ok(Reply::Page(Some(made_page(page)))),
        Query::Blocks { .. } => Ok(Reply::Blocks(answered(vec![title()]))),
        _ => Err(view::host::malformed("not asked in this test".to_owned())),
    });
}

#[test]
fn the_list_says_what_it_reads_until_the_titles_arrive() {
    for touch in [false, true] {
        let mut cx = TestAppContext::new();
        lists_one(&cx);
        cx.host().never::<Asked>();
        let session = cx.host().stream::<HostSession>();
        let _pages = cx.open::<Pages>();
        cx.simulate_touch(touch);
        session.send(seated(15));
        cx.run_until_parked();
        assert!(cx.has_text(&words::READING_PAGES), "{:?}", cx.texts());
        lists_one(&cx);
        cx.host().answer_held::<Asked>();
        cx.run_until_parked();
        assert!(cx.has_text("The harbor"), "{:?}", cx.texts());
        assert!(!cx.has_text(&words::READING_PAGES));
    }
}

#[test]
fn the_list_stays_until_the_page_opened_from_it_or_made_there_is_read() {
    for is_made in [true, false] {
        let mut cx = TestAppContext::new();
        lists_one(&cx);
        let session = cx.host().stream::<HostSession>();
        let pages = cx.open::<Pages>();
        cx.simulate_resize(1200., 800.);
        session.send(seated(15));
        cx.run_until_parked();
        assert!(cx.has_text("The harbor"), "{:?}", cx.texts());
        cx.host().never::<Asked>();
        match is_made {
            true => cx.simulate_click("pages-shared-new"),
            false => cx.simulate_click("pages-tree-3"),
        }
        cx.run_until_parked();
        assert!(cx.find("pages-nav").is_some() & cx.has_text("The harbor"));
        assert!(!cx.has_text(&words::UNTITLED), "{:?}", cx.texts());
        lists_one(&cx);
        cx.host().answer_held::<Asked>();
        cx.run_until_parked();
        assert!(cx.find("pages-nav").is_none());
        assert!(shown(&mut cx, &pages).1.is_some());
    }
}

#[test]
fn a_page_opened_by_its_address_is_said_to_be_read_and_not_called_untitled() {
    let mut cx = TestAppContext::new();
    lists_one(&cx);
    cx.host().never::<Asked>();
    let routes = cx.host().stream::<HostRoute>();
    let pages = cx.open::<Pages>();
    cx.simulate_resize(1200., 800.);
    follows(&mut cx, &routes, PLANS);
    assert!(cx.find("pages-reading").is_some(), "{:?}", cx.texts());
    assert!(cx.is_reading(&words::READING_PAGE));
    assert!(cx.has_text(&words::READING_PAGE));
    assert!(!cx.has_text(&words::UNTITLED) & !cx.has_text(&words::PAGES));
    lists_one(&cx);
    cx.host().answer_held::<Asked>();
    cx.run_until_parked();
    assert_eq!(shown(&mut cx, &pages).1, Some(PLANS));
    assert!(cx.find("pages-reading").is_none());
}

fn a_link_opens(cx: &mut TestAppContext) -> Entity<Pages> {
    a_link_opens_under(cx, true)
}

fn a_link_opens_under(cx: &mut TestAppContext, touch: bool) -> Entity<Pages> {
    let routes = cx.host().stream::<HostRoute>();
    let pages = cx.open::<Pages>();
    cx.simulate_touch(touch);
    follows(cx, &routes, PLANS);
    pages
}

fn drawn_depth(cx: &TestAppContext) -> Option<u32> {
    let screens = ["pages-page", "pages-places"].into_iter();
    let mut drawn = screens.filter(|screen| cx.find(screen).is_some());
    let depth = cx.interactivity(drawn.next()?).page;
    assert_eq!(drawn.next(), None, "one screen at a time");
    depth
}

#[test]
fn on_the_phone_a_page_a_link_opens_comes_in_once_and_is_read_where_it_stands() {
    let mut cx = TestAppContext::new();
    lists_one(&cx);
    cx.host().never::<Asked>();
    let pages = a_link_opens(&mut cx);
    assert_eq!(drawn_depth(&cx), Some(1), "{:?}", cx.texts());
    assert!(cx.find("pages-reading").is_some());
    assert!(cx.has_text(&words::READING_PAGE));
    assert_eq!(steps(&cx), [page(PLANS)], "Back leads to the link");
    assert_eq!(cx.back_handler(), None);
    lists_one(&cx);
    cx.host().answer_held::<Asked>();
    cx.run_until_parked();
    assert_eq!(shown(&mut cx, &pages), (None, Some(PLANS)));
    assert!(cx.find("pages-reading").is_none());
    assert_eq!(drawn_depth(&cx), Some(1));
    assert_eq!(steps(&cx), [page(PLANS)], "one press is one visit");
}

#[test]
fn back_from_a_page_still_read_with_no_visit_before_leads_to_the_list_and_lets_go_of_the_read() {
    let mut cx = TestAppContext::new();
    lists_one(&cx);
    cx.host().never::<Asked>();
    let before = cx.host().stream::<view::methods::HostBefore>();
    let pages = a_link_opens(&mut cx);
    before.send(false);
    cx.run_until_parked();
    cx.simulate_back();
    cx.run_until_parked();
    assert_eq!(drawn_depth(&cx), Some(0));
    assert_eq!(steps(&cx).last(), Some(&replaced("")));
    lists_one(&cx);
    cx.host().answer_held::<Asked>();
    cx.run_until_parked();
    assert_eq!(shown(&mut cx, &pages), (None, None));
    assert!(cx.has_text("The harbor"), "{:?}", cx.texts());
}

#[test]
fn on_the_phone_a_page_a_link_opened_shows_the_way_to_the_pages_and_one_picked_there_does_not() {
    let mut cx = TestAppContext::new();
    lists_one(&cx);
    let pages = a_link_opens(&mut cx);
    assert_eq!(shown(&mut cx, &pages), (None, Some(PLANS)));
    cx.simulate_click("pages-page-list");
    cx.run_until_parked();
    assert_eq!(shown(&mut cx, &pages), (None, None));
    assert_eq!(drawn_depth(&cx), Some(0));
    let the_pages = Navigation::Replace(Vec::new());
    assert_eq!(steps(&cx), [page(PLANS), the_pages]);
    cx.simulate_click("pages-tree-3");
    cx.run_until_parked();
    assert_eq!(shown(&mut cx, &pages), (None, Some(PLANS)));
    assert!(cx.back_handler().is_some(), "Back leads to the pages");
    assert!(cx.find("pages-page-list").is_none());
}

#[test]
fn the_way_to_the_pages_waits_until_the_host_says_where_back_leads() {
    for is_before in [true, false] {
        let mut cx = TestAppContext::new();
        lists_one(&cx);
        let before = cx.host().stream::<view::methods::HostBefore>();
        a_link_opens(&mut cx);
        let ways = |cx: &TestAppContext| {
            let named = ["pages-page-list", "pages-page-back-to"];
            named.map(|way| cx.find(way).is_some())
        };
        assert_eq!(ways(&cx), [false, false]);
        assert!(cx.find("pages-page-back").is_some());
        before.send(is_before);
        cx.run_until_parked();
        assert_eq!(ways(&cx), [is_before, !is_before]);
    }
}

#[test]
fn a_page_a_link_opens_that_is_gone_says_so_where_it_would_stand() {
    for touch in [true, false] {
        let mut cx = TestAppContext::new();
        answer(&cx, Rc::new(Cell::new(false)));
        let pages = a_link_opens_under(&mut cx, touch);
        assert_eq!(shown(&mut cx, &pages), (None, None));
        assert!(cx.has_text(&words::GONE), "{:?}", cx.texts());
        assert!(!cx.has_text(&words::PAGES) & !cx.is_reading(&words::READING_PAGE));
        let gone = if touch { page(PLANS) } else { visit(PLANS, 1) };
        assert_eq!(steps(&cx), [gone]);
    }
}

#[test]
fn a_page_a_link_opens_that_is_refused_says_why_and_is_read_again_where_it_would_stand() {
    const WHY: &str = "The node is gone";
    let mut cx = TestAppContext::new();
    lists_one(&cx);
    cx.host().refuse::<Asked>("unavailable", WHY);
    let pages = a_link_opens(&mut cx);
    let says_why = |cx: &TestAppContext| cx.texts().iter().any(|text| text.contains(WHY));
    assert!(says_why(&cx), "{:?}", cx.texts());
    assert_eq!(drawn_depth(&cx), Some(1));
    lists_one(&cx);
    cx.simulate_click("pages-page-retry");
    cx.run_until_parked();
    assert_eq!(shown(&mut cx, &pages), (None, Some(PLANS)));
    assert!(!says_why(&cx));
}

#[test]
fn on_the_phone_the_list_stays_until_the_page_picked_from_it_is_read_and_if_it_is_not() {
    for is_there in [true, false] {
        let mut cx = TestAppContext::new();
        lists_one(&cx);
        let pages = cx.open::<Pages>();
        cx.simulate_touch(true);
        cx.run_until_parked();
        cx.host().never::<Asked>();
        cx.simulate_click("pages-tree-3");
        cx.run_until_parked();
        assert_eq!(drawn_depth(&cx), Some(0), "{:?}", cx.texts());
        assert!(cx.has_text("The harbor") & cx.find("pages-reading").is_none());
        match is_there {
            true => lists_one(&cx),
            false => answer(&cx, Rc::new(Cell::new(false))),
        }
        cx.host().answer_held::<Asked>();
        cx.run_until_parked();
        let (note, open) = shown(&mut cx, &pages);
        assert_eq!(open, is_there.then_some(PLANS));
        assert_eq!(note.as_deref(), (!is_there).then_some(words::GONE.said()));
        assert_eq!(drawn_depth(&cx), Some(u32::from(is_there)));
    }
}
