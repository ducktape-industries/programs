//! What another account does to a page on screen, heard as the app hears it, and how long it stays.
use std::cell::RefCell;
use std::rc::Rc;

use pages::{BlockId, Change, Page, PageBlock, Place, Query, Reply, Since};
use view::methods::Query as Asked;
use view::testing::TestAppContext;

use super::*;
use crate::doc::Doc;
use crate::sync::{Sync, Tree};

const ME: u64 = 15;
const ADA: u64 = 21;
const PAGE: PageId = 3;
const DONE: BlockId = 5;
const TO_DO: BlockId = 6;
const WORDS: BlockId = 7;
const FAR: BlockId = 8;

fn block(id: BlockId, pos: u8, kind: pages::Kind, checked: bool) -> PageBlock {
    PageBlock {
        id,
        parent: None,
        pos: vec![pos],
        kind,
        text: format!("words {id}"),
        marks: Vec::new(),
        checked,
        rev: 1,
        by: ME,
    }
}

fn page(seq: u64) -> Page {
    Page {
        id: PAGE,
        place: Place::Shared,
        parent: None,
        by: ME,
        made: 0,
        seq,
    }
}

fn answered<T>(items: Vec<T>) -> conversations::PageResponse<T> {
    conversations::PageResponse {
        height: 3,
        items,
        next: None,
    }
}

fn comment(seq: u64, by: u64) -> MsgRow {
    comment_of(seq, by, "Which day?")
}

fn comment_of(seq: u64, by: u64, words: &str) -> MsgRow {
    MsgRow {
        seq,
        blocks: conversations::parse_message(words),
        text: words.into(),
        ..MsgRow::by(Principal::Account(by))
    }
}

/// The page open on `ME`'s screen, its first four lines in view, over a feed and comments that
/// others add to.
struct Open {
    cx: TestAppContext,
    pages: Entity<Pages>,
    events: Rc<RefCell<Vec<Event>>>,
    comments: Rc<RefCell<Vec<(BlockId, MsgRow)>>>,
}

fn open() -> Open {
    open_on(Vec::new())
}

fn open_on(comments: Vec<(BlockId, MsgRow)>) -> Open {
    let blocks = vec![
        PageBlock {
            text: "Release".into(),
            ..block(TITLE, 1, pages::Kind::Title, false)
        },
        block(DONE, 2, pages::Kind::Todo { indent: 0 }, true),
        block(TO_DO, 3, pages::Kind::Todo { indent: 0 }, false),
        block(WORDS, 4, pages::Kind::Paragraph, false),
        block(FAR, 5, pages::Kind::Paragraph, false),
    ];
    open_with(blocks, comments)
}

fn open_with(blocks: Vec<PageBlock>, comments: Vec<(BlockId, MsgRow)>) -> Open {
    let mut cx = TestAppContext::new();
    let host = cx.host();
    host.handle::<Asked<identity::Identity>>(|query| {
        let ada = identity::Face::from(identity::Profile {
            number: ADA,
            name: "ada".into(),
            kind: identity::Kind::User,
        });
        identity::mock::found(&[ada], &query)
            .ok_or_else(|| view::host::malformed("not asked in this test".to_owned()))
    });
    host.never::<Asked<chat::Chat>>();
    host.never::<Asked<harness::Harness>>();
    let events: Rc<RefCell<Vec<Event>>> = Rc::default();
    let feed = events.clone();
    host.handle::<Asked<pages::Pages>>(move |query| match query {
        Query::Page { .. } => Ok(Reply::Page(Some(page(feed.borrow().len() as u64)))),
        Query::Since { after, .. } => Ok(Reply::Since(Since::Events {
            events: feed.borrow().iter().skip(after as usize).cloned().collect(),
            more: false,
        })),
        _ => Err(view::host::malformed("not asked in this test".to_owned())),
    });
    let comments = Rc::new(RefCell::new(comments));
    let said = comments.clone();
    host.handle::<Asked<conversations::Conversations>>(move |query| {
        let said = said.borrow();
        let on = |block: BlockId| said.iter().filter(move |(on, _)| *on == block);
        match query {
            conversations::Query::Parts { .. } => {
                let blocks: std::collections::BTreeSet<BlockId> =
                    said.iter().map(|(block, _)| *block).collect();
                let part = |block: BlockId| conversations::PartHead {
                    anchor: pages::discussed::block_address(PAGE, block).anchor,
                    count: on(block).count() as u64,
                    head: on(block).map(|(_, row)| row.seq).max().unwrap_or(0),
                };
                let parts = blocks.into_iter().map(part).collect();
                Ok(conversations::Reply::Parts(answered(parts)))
            }
            conversations::Query::Quotes { sources, .. } => {
                let row = |(resource, seq): (_, u64)| {
                    let row = said.iter().find(|(_, row)| row.seq == seq);
                    ((resource, seq), row.map(|(_, row)| row.clone()))
                };
                let rows = sources.into_iter().map(row).collect();
                Ok(conversations::Reply::Quoted(answered(rows)))
            }
            _ => Err(view::host::malformed("not asked in this test".to_owned())),
        }
    });
    let pages = cx.open::<Pages>();
    cx.simulate_resize(1800., 1000.);
    cx.run_until_parked();
    cx.update(&pages, |view, _, cx| {
        view.me = Some(ME);
        let sync = Sync::of(PAGE, 0, Tree::of(blocks));
        view.doc = Some(Doc::of(page(0), sync, 100));
        view.stand_pages(cx);
        view.read_parts(cx);
        view.lines_seen(0..4, cx);
        cx.notify();
    });
    cx.run_until_parked();
    Open {
        cx,
        pages,
        events,
        comments,
    }
}

impl Open {
    fn edited(&mut self, by: u64, change: Change) {
        let seq = self.events.borrow().len() as u64 + 1;
        self.events.borrow_mut().push(Event {
            seq,
            height: seq,
            by,
            tag: seq,
            changes: vec![change],
        });
        self.cx.host().stand::<pages::Pages>().moved();
        self.cx.run_until_parked();
    }

    fn commented(&mut self, on: BlockId, seq: u64, by: u64) {
        self.says(on, comment(seq, by));
    }

    fn says(&mut self, on: BlockId, comment: MsgRow) {
        self.comments.borrow_mut().push((on, comment));
        let node = self.cx.host().stand::<conversations::Conversations>();
        node.moved();
        self.cx.run_until_parked();
    }

    fn shows(&self, key: &str) -> bool {
        self.cx.find(key).is_some()
    }

    fn stands_ms(&self, seq: u64) -> u32 {
        let card = self.cx.interactivity(&format!("pages-said-{seq}-opens"));
        let folds = card
            .motion
            .as_ref()
            .and_then(|motion| motion.enter.as_ref());
        folds.expect("it folds").timing.delay_ms
    }

    fn sent_as_the_pane_turns(&mut self, width: f32) -> String {
        let rem = f32::from(self.cx.rem_size());
        let turned = view::wire::Event::Viewport {
            width,
            height: 1000.,
            rem,
        };
        let mut told = vec![turned];
        let mut sent = String::new();
        loop {
            let is_busy = self.cx.tick(std::mem::take(&mut told)).busy;
            sent += &format!("{:?}", self.cx.last_frame().patches);
            if !is_busy {
                return sent;
            }
        }
    }

    fn see(&mut self, lines: std::ops::Range<usize>) {
        self.cx
            .update(&self.pages, |view, _, cx| view.lines_seen(lines, cx));
        self.cx.run_until_parked();
    }

    fn done(&self) -> Option<String> {
        self.cx.find("pages-done")?;
        let label = &self.cx.interactivity("pages-done").aria.label;
        label.as_ref().map(ToString::to_string)
    }
}

fn types(block: BlockId) -> Change {
    Change::Text {
        block,
        rev: 2,
        edits: vec![pages::Splice {
            at: 0,
            delete: 0,
            insert: "New ".into(),
        }],
    }
}

fn checks(block: BlockId, rev: u64, checked: bool) -> Change {
    Change::Checked {
        block,
        rev,
        checked,
    }
}

#[test]
fn anothers_edit_in_view_lights_under_its_writers_name_once() {
    let mut open = open();
    open.edited(ADA, types(WORDS));
    assert!(open.cx.has_text("New words 7"));
    assert!(open.shows("pages-lit-1") && open.shows("pages-edited-1"));
    assert!(open.cx.has_text("ada"));
    let light = open.cx.interactivity("pages-lit-1").motion.as_ref();
    assert!(light.is_some_and(|light| light.enter.is_some() && light.repeat.is_none()));
    open.edited(ME, types(DONE));
    assert!(!open.shows("pages-lit-2"), "my own words are no news to me");
    open.edited(ADA, types(FAR));
    assert!(
        !open.shows("pages-lit-3"),
        "an edit out of view is not told"
    );
    open.see(0..5);
    assert!(!open.shows("pages-lit-3"), "nor when it is scrolled to");
    assert!(open.shows("pages-lit-1"));
    open.see(0..2);
    open.see(0..5);
    assert!(!open.shows("pages-lit-1"), "coming back lights nothing");
}

const CELL: BlockId = 14;

fn a_table_in_a_toggle(is_open: bool) -> Vec<PageBlock> {
    const TABLE: BlockId = 10;
    let under = |parent, one| PageBlock {
        parent: Some(parent),
        ..one
    };
    let toggle = pages::Kind::Toggle { open: is_open };
    let table = pages::Kind::Table {
        aligns: vec![String::new()],
    };
    vec![
        block(TITLE, 1, pages::Kind::Title, false),
        block(9, 2, toggle, false),
        under(9, block(TABLE, 1, table, false)),
        under(TABLE, block(11, 1, pages::Kind::Row, false)),
        under(11, block(12, 1, pages::Kind::Cell, false)),
        under(TABLE, block(13, 2, pages::Kind::Row, false)),
        under(13, block(CELL, 1, pages::Kind::Cell, false)),
    ]
}

#[test]
fn anothers_edit_lights_its_line_of_a_table_in_a_toggle_that_stands_open() {
    for is_open in [true, false] {
        let mut open = open_with(a_table_in_a_toggle(is_open), Vec::new());
        open.edited(ADA, types(CELL));
        assert_eq!(open.shows("pages-lit-1"), is_open);
        assert_eq!(open.shows("pages-edited-1"), is_open);
    }
}

#[test]
fn a_comment_rises_by_its_mark_with_who_said_it_and_folds_away() {
    let mut open = open();
    open.commented(DONE, 1, ADA);
    assert!(open.shows("pages-said-1") && open.cx.has_text("ada  Which day?"));
    let comes = open.cx.interactivity("pages-said-1").motion.as_ref();
    assert!(comes.is_some_and(|comes| comes.enter.is_some() && comes.repeat.is_none()));
    let folded = open.cx.style("pages-said-1-opens").display;
    assert_eq!(
        folded,
        div().hidden().style().display,
        "nothing unseen takes a press"
    );
    let mark = open.cx.interactivity("pages-row-5-comments");
    assert!(
        mark.motion.is_none(),
        "its mark stands from the start, for it to point at"
    );
    open.commented(DONE, 2, ADA);
    assert!(open.shows("pages-said-2") && !open.shows("pages-said-1"));
    open.commented(TO_DO, 3, ME);
    assert!(
        !open.shows("pages-said-3"),
        "my own comment is no news to me"
    );
    assert!(open.shows("pages-row-6-comments"));
}

#[test]
fn a_comment_on_a_cell_rises_by_the_mark_of_that_cell_and_opens_there() {
    for (is_open, width) in [(true, 1800.), (true, 700.), (false, 1800.)] {
        let mut open = open_with(a_table_in_a_toggle(is_open), Vec::new());
        open.cx.simulate_resize(width, 1000.);
        open.commented(CELL, 1, ADA);
        assert_eq!(open.shows("pages-said-1"), is_open, "at {width}");
        assert_eq!(open.shows("pages-row-14-comments"), is_open, "at {width}");
        if !is_open {
            continue;
        }
        let told = open.cx.node("pages-comment-told").children().first();
        let told = told.and_then(|told| told.interactivity()?.aria.label.clone());
        let said = "ada commented on words 12, row 2, words 14: Which day?";
        assert_eq!(told.as_deref(), Some(said), "at {width}");
        open.cx.simulate_click("pages-said-1-opens");
        open.cx.run_until_parked();
        let on = open.pages.read(|view| view.open_page.talk.open);
        assert_eq!(on, Some(CELL), "at {width}");
    }
}

#[test]
fn pressing_what_was_just_said_opens_the_comments_to_be_read() {
    for width in [1800., 1000., 700.] {
        let mut open = open();
        open.cx.simulate_resize(width, 1000.);
        open.commented(DONE, 1, ADA);
        open.cx.simulate_click("pages-said-1-opens");
        open.cx.run_until_parked();
        assert!(!open.shows("pages-said-1"), "at {width}");
        let (on, to_write) = open.cx.update(&open.pages, |view, _, _| {
            let talk = &view.open_page.talk;
            (talk.open, talk.opened_to_write)
        });
        assert_eq!((on, to_write), (Some(DONE), false), "at {width}");
    }
}

#[test]
fn a_long_answer_shows_its_first_words_whole_for_as_long_as_they_take_to_read() {
    let mut open = open();
    let answer = "Thursday at ten works, and two things are left before it. The four pictures \
                  have to be taken again on the new screen while the notes still name the old menu.";
    open.says(DONE, comment(1, ADA));
    open.says(TO_DO, comment_of(2, ADA, answer));
    let texts = open.cx.texts();
    let shown = texts
        .iter()
        .find_map(|text| text.strip_prefix("ada  Thursday"));
    let shown = shown.expect("the answer").strip_suffix('…');
    let left = shown.and_then(|shown| answer.strip_prefix("Thursday")?.strip_prefix(shown));
    assert!(left.is_some_and(|left| left.starts_with(' ')), "{texts:?}");
    let (short, long) = (open.stands_ms(1), open.stands_ms(2));
    assert!(short < 2500 && long > 2 * short, "{short} and {long}");
}

#[test]
fn it_stands_in_the_margin_where_the_margin_holds_it_and_over_the_words_where_not() {
    let mut open = open();
    open.commented(DONE, 1, ADA);
    let by_the_mark = |open: &Open| {
        let corners = &open.cx.style("pages-said-1-opens").corner_radii;
        let tight = Some(px(2.).into());
        (corners.bottom_left == tight, corners.bottom_right == tight)
    };
    assert_eq!(by_the_mark(&open), (true, false), "to the right of it");
    open.cx.simulate_resize(1400., 1000.);
    open.cx.run_until_parked();
    assert_eq!(by_the_mark(&open), (false, true), "to the left of it");
}

#[test]
fn an_opening_is_prose_without_the_readers_own_name_cut_between_words() {
    let names = Names::from_roster([(ME, "me"), (ADA, "ada")].map(|(number, name)| {
        conversations::Profile {
            number,
            name: name.into(),
            kind: conversations::Kind::User,
        }
    }));
    let opens = |words: &str| opening(&conversations::parse_message(words), &names, Some(ME));
    assert_eq!(opens("<@15> Thursday works."), "Thursday works.");
    assert_eq!(opens("<@15>, Thursday works."), "Thursday works.");
    assert_eq!(opens("<@21> Thursday works."), "@ada Thursday works.");
    assert_eq!(opens("<@15>"), "@me");
    assert_eq!(opens("Two are left.\n- shots\n- notes"), "Two are left…");
    assert_eq!(opens("- shots\n- notes"), "• shots • notes");
    let unspaced = "\u{5b57}".repeat(70);
    assert_eq!(opens(&unspaced), format!("{}…", "\u{5b57}".repeat(60)));
    let after_a_word = format!("ok {unspaced}");
    assert!(columns(&opens(&after_a_word)) > 100, "not \"ok…\"");
    let whole_words = "words ".repeat(20);
    assert_eq!(opens(&whole_words), whole_words.trim());
}

#[test]
fn the_comments_a_page_opens_on_are_not_told() {
    let mut open = open_on(vec![(DONE, comment(1, ADA))]);
    assert!(open.shows("pages-row-5-comments") && !open.shows("pages-said-1"));
    open.commented(TO_DO, 2, ADA);
    assert!(open.shows("pages-said-2") && !open.shows("pages-said-1"));
}

#[test]
fn a_to_do_turned_sweeps_the_ring_beside_the_title_from_where_it_was() {
    let mut open = open();
    assert_eq!(open.done().as_deref(), Some("1 of 2 done"));
    let was = |open: &mut Open| {
        let turned = open.pages.read(|view| view.open_page.fresh.turned);
        assert!(open.shows("pages-done"), "two to-dos");
        turned
    };
    assert_eq!(was(&mut open), None, "a ring first shown stands");
    open.edited(ADA, checks(TO_DO, 2, true));
    assert_eq!(open.done().as_deref(), Some("2 of 2 done"));
    assert_eq!(was(&mut open), Some(Todos { done: 1, of: 2 }));
    let is_struck_only = open.shows("pages-row-6-strikes") && !open.shows("pages-lit-1");
    assert!(is_struck_only, "a tick has its own mark");
    open.see(1..4);
    open.see(0..4);
    assert_eq!(was(&mut open), None, "coming back sweeps nothing");
    open.edited(ADA, checks(TO_DO, 3, false));
    assert_eq!(open.done().as_deref(), Some("1 of 2 done"));
}

#[test]
fn what_just_happened_plays_on_as_the_margins_gain_or_lose_the_faces_beside_it() {
    let adas = PageBlock {
        by: ADA,
        ..block(TO_DO, 2, pages::Kind::Todo { indent: 0 }, false)
    };
    let title = block(TITLE, 1, pages::Kind::Title, false);
    let mine = block(WORDS, 3, pages::Kind::Paragraph, false);
    let mut open = open_with(vec![title, adas, mine], Vec::new());
    open.cx.simulate_resize(1400., 1000.);
    open.edited(ADA, types(WORDS));
    open.commented(TO_DO, 1, ADA);
    let wrote = format!("pages-row-{TO_DO}-by-{ADA}");
    let [lit, said] = ["pages-lit-1", "pages-said-1"];
    for (width, shows_faces) in [(700., false), (1000., true), (700., false), (1400., true)] {
        let sent = open.sent_as_the_pane_turns(width);
        assert_eq!(open.shows(&wrote), shows_faces, "{width}");
        assert!(open.shows(lit) && open.shows(said), "{width}");
        assert_eq!(sent.contains(&wrote), shows_faces, "{width}: {sent}");
        let is_sent_anew = sent.contains(lit) | sent.contains(said);
        assert!(!is_sent_anew, "it would play again at {width}: {sent}");
    }
}

#[test]
fn what_just_happened_plays_no_second_time_as_a_side_comes_or_goes() {
    let mut open = open();
    open.edited(ADA, types(WORDS));
    open.commented(TO_DO, 1, ADA);
    assert!(open.shows("pages-lit-1") && open.shows("pages-said-1"));
    for side in [crate::Side::History, crate::Side::None] {
        open.cx.update(&open.pages, |view, _, cx| {
            view.side = side;
            cx.notify();
        });
        open.cx.run_until_parked();
        assert!(!open.shows("pages-lit-1") && !open.shows("pages-said-1"));
    }
    open.edited(ADA, types(DONE));
    assert!(open.shows("pages-lit-2"), "what happens next is told");
}

#[test]
fn an_item_numbered_again_as_its_list_counts_on_is_not_lit() {
    let item = |id, pos, number| {
        let kind = pages::Kind::Numbered { indent: 0, number };
        block(id, pos, kind, false)
    };
    let title = block(TITLE, 1, pages::Kind::Title, false);
    let mut open = open_with(vec![title, item(11, 2, 1), item(12, 3, 2)], Vec::new());
    open.edited(ADA, types(11));
    let kind = pages::Kind::Numbered {
        indent: 0,
        number: 3,
    };
    let (block, rev) = (12, 2);
    open.edited(ADA, Change::Kind { block, rev, kind });
    assert!(open.shows("pages-lit-1"), "the item written in is");
    assert!(!open.shows("pages-lit-2"));
}

#[test]
fn a_page_without_a_to_do_shows_no_ring() {
    let mut open = open();
    open.edited(ADA, Change::Removed { block: DONE });
    assert!(open.shows("pages-done"));
    open.edited(ADA, Change::Removed { block: TO_DO });
    assert!(!open.shows("pages-done"));
}
