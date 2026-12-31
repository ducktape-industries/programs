use std::cell::RefCell;

use super::*;
use conversation::frame::{self, Given, Landed};
use messaging_trait::Address;

const CHAIN: &str = "dognet#b5b6ea90";
const PANEL: &str = "pages-discussion-frame";
const BOX: &str = "pages-bubble-7-frame";
const COMMENT: &str = "page:1/block:7/3";
type Read = view::methods::Query<messaging_trait::Asked>;

/// Page 1 as pages keeps it: its blocks under the title as it was opened, the one edit since, and the
/// blocks that stand now.
#[derive(Default)]
struct Page {
    blocks: Vec<pages::PageBlock>,
    edit: Vec<pages::Change>,
    stand: Vec<u64>,
}

fn discussion(page: u64) -> Address {
    Address::of(pages::discussed::resource(page))
}

fn opened(touch: bool) -> (TestAppContext, Entity<Pages>) {
    opened_on(touch, Page::default()).0
}

fn opened_on(touch: bool, page: Page) -> ((TestAppContext, Entity<Pages>), Rc<RefCell<Page>>) {
    let mut cx = TestAppContext::new();
    answer(&cx, Rc::new(Cell::new(true)));
    let kept = Rc::new(RefCell::new(page));
    let page = kept.clone();
    cx.host()
        .handle::<view::methods::Query<pages::Pages>>(move |query| {
            let kept = page.borrow();
            let seq = u64::from(!kept.edit.is_empty());
            match query {
                Query::Page { page } => Ok(Reply::Page(Some(pages::Page {
                    seq,
                    ..made_page(page)
                }))),
                Query::Blocks { .. } => {
                    let blocks = std::iter::once(title()).chain(kept.blocks.clone());
                    Ok(Reply::Blocks(answered(blocks.collect())))
                }
                Query::Since { .. } => Ok(Reply::Since(pages::Since::Events {
                    events: vec![pages::Event {
                        seq,
                        height: 3,
                        by: 18,
                        tag: 4,
                        changes: kept.edit.clone(),
                    }],
                    more: false,
                })),
                Query::PartLabel { anchor, .. } => {
                    let stands = (kept.stand.iter())
                        .find(|block| pages::discussed::block_address(1, **block).anchor == anchor);
                    Ok(Reply::Label(stands.map(|block| resource_trait::Label {
                        title: format!("words {block}"),
                        path: Vec::new(),
                    })))
                }
                Query::Titles { .. } => Ok(Reply::Titles(answered(Vec::new()).into())),
                _ => Err(view::host::malformed("not asked in this test".into())),
            }
        });
    let view = cx.open::<Pages>();
    cx.simulate_touch(touch);
    cx.simulate_resize(if touch { 390. } else { 2000. }, 1000.);
    cx.run_until_parked();
    cx.update(&view, |view, _, _| {
        view.chain = CHAIN.into();
        view.host_frames_hear = true;
    });
    ((cx, view), kept)
}

fn paragraph(id: u64) -> pages::PageBlock {
    written(id, None, vec![id as u8], pages::Kind::Paragraph, 15)
}

fn hears_the_edit(cx: &mut TestAppContext, page: &Rc<RefCell<Page>>, edit: Vec<pages::Change>) {
    page.borrow_mut().edit = edit;
    cx.host().stand::<pages::Pages>().moved();
    cx.run_until_parked();
}

/// What page 1's own conversation says around the comment 3: of each comment of `seqs`, said at block 7
/// of page `of`, that it was made, the one of 3 at 41.
fn messages(cx: &TestAppContext, seqs: &'static [u64], of: u64) {
    use messaging_trait::{Block, Message, Notice, Principal, Query, Reply, Status, link};
    let told = move |seq: &u64| {
        let tail = link::path(&pages::discussed::block_address(of, 7), Some(*seq));
        let tail: Vec<&str> = tail.iter().map(String::as_str).collect();
        let notice = Notice {
            kind: "activity".into(),
            group: String::new(),
            subject: String::new(),
            link: ducklink::path("acme/talks", &tail),
            status: Status::Note,
            detail: String::new(),
            concerns: Vec::new(),
        };
        Message {
            at: discussion(1),
            seq: 38 + seq,
            blocks: vec![Block::Notice(notice)],
            ..Message::by(Principal::Account(17))
        }
    };
    cx.host().handle::<Read>(move |query| match query {
        Query::Messages { at, around, .. } => {
            assert_eq!((at, around), (discussion(1), Some(3)));
            Ok(Reply::Messages(answered(seqs.iter().map(told).collect())))
        }
        _ => Err(view::host::malformed("unrelated query".into())),
    });
}

fn stands_at(cx: &mut TestAppContext, name: &str, at: &Address, seq: Option<u64>) {
    let view::wire::Node::Embed {
        link, body: true, ..
    } = cx.node(name)
    else {
        panic!("{name} must be a conversation");
    };
    let target = ducklink::Link::parse(link).unwrap();
    assert_eq!(target.program, messaging_trait::NAME);
    assert_eq!(target.tail, messaging_trait::link::path(at, seq));
}

fn panel(cx: &mut TestAppContext, seq: Option<u64>) {
    stands_at(cx, PANEL, &discussion(1), seq);
}

fn comment_box(cx: &mut TestAppContext, seq: Option<u64>) {
    stands_at(cx, BOX, &pages::discussed::block_address(1, 7), seq);
}

fn lands(cx: &mut TestAppContext, name: &str, at: Address, seq: u64) {
    let body = frame::encode(&Landed { at, seq });
    cx.simulate_frame_ask(name, None, frame::LANDED, body);
    cx.run_until_parked();
}

fn took(cx: &mut TestAppContext, page: u64, seq: u64) {
    lands(cx, PANEL, discussion(page), seq);
}

fn goes(cx: &mut TestAppContext, route: &str) {
    cx.host().stream::<HostRoute>().send(route.into());
    cx.run_until_parked();
}

#[test]
fn a_comment_on_a_block_that_is_gone_lands_at_its_own_activity_in_discussion() {
    for touch in [false, true] {
        let (mut cx, view) = opened(touch);
        messages(&cx, &[1, 3], 1);
        let routes = cx.host().stream::<HostRoute>();
        assert_eq!(super::super::item_of(COMMENT), "1");
        routes.send(COMMENT.into());
        cx.run_until_parked();
        assert_eq!(view.read(|view| view.open_page.talk.open), None);
        assert_eq!(cx.find("pages-discussion-sheet").is_some(), touch);
        panel(&mut cx, Some(41));
        took(&mut cx, 2, 41);
        took(&mut cx, 1, 3);
        panel(&mut cx, Some(41));
        took(&mut cx, 1, 41);
        panel(&mut cx, None);
        routes.send(COMMENT.into());
        cx.run_until_parked();
        panel(&mut cx, Some(41));
        took(&mut cx, 1, 41);
        routes.send("page:1/41".into());
        cx.run_until_parked();
        panel(&mut cx, Some(41));
        routes.send("page:1/9".into());
        cx.run_until_parked();
        panel(&mut cx, Some(9));
    }
}

#[test]
fn a_comment_on_a_block_that_stands_opens_the_box_at_it_and_a_message_of_the_page_discussion() {
    for touch in [false, true] {
        let rewritten = pages::PageBlock {
            rev: 2,
            ..paragraph(7)
        };
        let page = Page {
            blocks: vec![rewritten, paragraph(8)],
            ..Page::default()
        };
        let ((mut cx, view), _) = opened_on(touch, page);
        let at = pages::discussed::block_address(1, 7);
        for _ in 0..2 {
            goes(&mut cx, COMMENT);
            comment_box(&mut cx, Some(3));
            assert!(cx.find(PANEL).is_none(), "touch {touch}");
            let view::wire::Node::Embed { given, .. } = cx.node(BOX) else {
                panic!("the box frames its conversation");
            };
            let given: Given = frame::decode(given).expect("the frame is handed a given");
            assert!(!given.compose, "it is there to be read first");
            lands(&mut cx, BOX, discussion(1), 3);
            lands(&mut cx, BOX, at.clone(), 4);
            comment_box(&mut cx, Some(3));
            lands(&mut cx, BOX, at.clone(), 3);
            comment_box(&mut cx, None);
        }
        goes(&mut cx, COMMENT);
        cx.simulate_frame_ask(BOX, None, frame::CLOSE, Vec::new());
        cx.run_until_parked();
        assert!(cx.find(BOX).is_none());
        cx.update(&view, |view, _, cx| view.open_comments(7, cx));
        cx.run_until_parked();
        comment_box(&mut cx, None);
        goes(&mut cx, "page:1/block:8/5");
        assert!(cx.find(BOX).is_none());
        let on_the_next = pages::discussed::block_address(1, 8);
        stands_at(&mut cx, "pages-bubble-8-frame", &on_the_next, Some(5));
        goes(&mut cx, "page:1/9");
        panel(&mut cx, Some(9));
        stands_at(&mut cx, "pages-bubble-8-frame", &on_the_next, None);
        goes(&mut cx, COMMENT);
        comment_box(&mut cx, Some(3));
        assert_eq!(
            cx.find(PANEL).is_none(),
            touch,
            "the sheet goes, a side stays"
        );
    }
}

#[test]
fn a_comment_in_a_folded_toggle_and_one_on_a_cell_open_where_they_stand() {
    let cell = pages::Kind::Table {
        aligns: vec![String::new()],
    };
    let folded = pages::Kind::Toggle { open: false };
    let in_a_toggle = vec![
        written(5, None, vec![2], folded, 15),
        written(7, Some(5), vec![1], pages::Kind::Paragraph, 15),
    ];
    let in_a_table = vec![
        written(5, None, vec![2], cell, 15),
        written(6, Some(5), vec![1], pages::Kind::Row, 15),
        written(7, Some(6), vec![1], pages::Kind::Cell, 15),
    ];
    for blocks in [in_a_toggle, in_a_table] {
        let page = Page {
            blocks,
            ..Page::default()
        };
        let ((mut cx, _view), _) = opened_on(false, page);
        goes(&mut cx, COMMENT);
        comment_box(&mut cx, Some(3));
        assert!(cx.find(PANEL).is_none());
    }
}

#[test]
fn a_comment_on_a_block_the_page_has_not_heard_of_opens_its_box_as_the_page_hears_of_it() {
    for goes_first in [false, true] {
        let page = Page {
            stand: vec![7],
            ..Page::default()
        };
        let ((mut cx, view), page) = opened_on(false, page);
        messages(&cx, &[3], 1);
        goes(&mut cx, COMMENT);
        let shown = view.read(|view| (view.side, view.note.clone()));
        assert_eq!(shown, (Side::None, None), "it is not taken for gone");
        if goes_first {
            page.borrow_mut().stand.clear();
        }
        let block = if goes_first { 8 } else { 7 };
        let inserted = pages::Change::Inserted(paragraph(block));
        hears_the_edit(&mut cx, &page, vec![inserted]);
        match goes_first {
            true => panel(&mut cx, Some(41)),
            false => comment_box(&mut cx, Some(3)),
        }
        assert_eq!(cx.find(PANEL).is_some(), goes_first);
    }
}

#[test]
fn a_block_that_goes_takes_a_reader_still_on_the_way_to_discussion_and_no_other() {
    for is_there in [false, true] {
        let page = Page {
            blocks: vec![paragraph(7)],
            ..Page::default()
        };
        let ((mut cx, view), page) = opened_on(false, page);
        messages(&cx, &[3], 1);
        goes(&mut cx, COMMENT);
        comment_box(&mut cx, Some(3));
        if is_there {
            let at = pages::discussed::block_address(1, 7);
            lands(&mut cx, BOX, at, 3);
        }
        hears_the_edit(&mut cx, &page, vec![pages::Change::Removed { block: 7 }]);
        assert!(cx.find(BOX).is_none());
        assert_eq!(cx.find(PANEL).is_none(), is_there);
        if !is_there {
            panel(&mut cx, Some(41));
            assert_eq!(view.read(|view| view.open_page.talk.open), None);
        }
    }
}

#[test]
fn back_puts_back_what_a_comments_link_opened_as_it_was_left_and_leads_to_the_comment_no_more() {
    for (is_there, is_closed) in [(true, false), (true, true), (false, false), (false, true)] {
        let page = Page {
            blocks: vec![paragraph(if is_there { 7 } else { 8 })],
            ..Page::default()
        };
        let ((mut cx, view), page) = opened_on(false, page);
        messages(&cx, &[3], 1);
        goes(&mut cx, COMMENT);
        let Some(view::methods::Navigation::Visit(led_there)) = steps(&cx).pop() else {
            panic!("a link is a visit");
        };
        match (is_closed, is_there) {
            (true, true) => cx.simulate_frame_ask(BOX, None, frame::CLOSE, Vec::new()),
            (true, false) => cx.update(&view, |view, _, cx| view.show_side(Side::None, cx)),
            (false, _) => {}
        }
        goes(&mut cx, "2");
        assert!(cx.find(BOX).is_none());
        let returns = cx.host().stream::<view::methods::HostReturn>();
        returns.send(led_there);
        cx.run_until_parked();
        assert_eq!(cx.find(BOX).is_some(), is_there && !is_closed);
        assert_eq!(cx.find(PANEL).is_some(), !is_there && !is_closed);
        match (is_closed, is_there) {
            (true, _) => {}
            (false, true) => comment_box(&mut cx, None),
            (false, false) => panel(&mut cx, None),
        }
        if is_there {
            hears_the_edit(&mut cx, &page, vec![pages::Change::Removed { block: 7 }]);
            assert!(cx.find(BOX).is_none());
            assert!(cx.find(PANEL).is_none());
        }
    }
}

#[test]
fn a_link_to_a_block_puts_away_the_sheet_that_lies_over_it() {
    let page = Page {
        blocks: vec![paragraph(7)],
        ..Page::default()
    };
    let ((mut cx, _view), _) = opened_on(true, page);
    goes(&mut cx, "page:1/9");
    assert!(cx.find("pages-discussion-sheet").is_some());
    goes(&mut cx, "1/7");
    assert!(cx.find("pages-discussion-sheet").is_none());
}

#[test]
fn a_late_lookup_cannot_take_over_a_newer_destination() {
    let (mut cx, _view) = opened(false);
    let routes = cx.host().stream::<HostRoute>();
    routes.send(COMMENT.into());
    cx.run_until_parked();
    routes.send("page:1/13".into());
    cx.run_until_parked();
    messages(&cx, &[1, 3], 1);
    cx.host().answer_held::<Read>();
    cx.run_until_parked();
    panel(&mut cx, Some(13));
}

#[test]
fn neither_a_neighbour_nor_a_row_in_another_page_is_the_destination() {
    for (source, parent) in [(&[1, 4], 1), (&[1, 3], 2)] {
        let (mut cx, view) = opened(false);
        messages(&cx, source, parent);
        cx.host().stream::<HostRoute>().send(COMMENT.into());
        cx.run_until_parked();
        assert!(cx.find(PANEL).is_none());
        assert!(view.read(|view| view.note.is_some()));
    }
}

#[test]
fn a_route_to_no_page_names_no_item() {
    assert_eq!(super::super::item_of("channel-1"), "");
}
