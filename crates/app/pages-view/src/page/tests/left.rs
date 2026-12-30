use std::cell::RefCell;
use std::collections::BTreeMap;

use pages::{BlockEdit, BlockId, Change, Event, PageBlock, Since, order};
use view::methods::{
    ChainHeads, Head, Held, HeldEnd, KeyState, OpHeld, StoreTurn, WatchKey, refusal,
};

use super::*;

pub(super) const PLANS: PageId = 3;
pub(super) const NOTES: PageId = 4;
const TITLE_FIELD: &str = "pages-block-0";
pub(super) const CHAIN: &str = "dognet#b5b6ea90";
pub(super) type Send = Submit<pages::Pages>;

/// A page as the chain holds it: its blocks, the title first, and what landed on it.
pub(super) struct Written {
    pub(super) blocks: Vec<PageBlock>,
    feed: Vec<Event>,
}

impl Written {
    fn blank() -> Self {
        Written {
            blocks: vec![title()],
            feed: Vec::new(),
        }
    }

    fn take(&mut self, by: u64, edit: BlockEdit) -> Change {
        match edit {
            BlockEdit::EditText { block, edits, .. } => {
                let mut blocks = self.blocks.iter_mut();
                let written = blocks.find(|held| held.id == block).expect("a block");
                pages::text::apply(&mut written.text, &edits).expect("the splice fits");
                written.rev += 1;
                let rev = written.rev;
                Change::Text { block, rev, edits }
            }
            BlockEdit::Insert {
                block,
                parent,
                after,
                kind,
                text,
                marks,
            } => {
                let above = self.blocks.iter().find(|held| Some(held.id) == after);
                let new = PageBlock {
                    id: block,
                    parent,
                    pos: order::between(above.map(|above| above.pos.as_slice()), None),
                    kind,
                    text,
                    marks,
                    checked: false,
                    rev: 0,
                    by,
                };
                self.blocks.push(new.clone());
                Change::Inserted(new)
            }
            BlockEdit::Remove { block } => {
                self.blocks.retain(|held| held.id != block);
                Change::Removed { block }
            }
            other => panic!("no test here makes {other:?}"),
        }
    }
}

type Which = fn(&Query) -> bool;
type Tells = fn(&Chain);

const NO_ANSWER: &str = "the node did not answer";

/// Each read a page is brought up to date by, and how a change of it is told so that this read is made.
const READS: [(Which, Tells); 2] = [
    (|query| matches!(query, Query::Since { .. }), |_| {}),
    (
        |query| matches!(query, Query::Blocks { .. }),
        Chain::is_past_what_the_feed_tells,
    ),
];

/// Two pages the pages program would keep, each edit it applies told on its page's feed.
#[derive(Clone)]
pub(super) struct Chain(pub(super) Rc<RefCell<BTreeMap<PageId, Written>>>);

impl Chain {
    pub(super) fn new(host: &view::testing::FakeHost) -> Self {
        let chain = Chain(Rc::new(RefCell::new(BTreeMap::from([
            (PLANS, Written::blank()),
            (NOTES, Written::blank()),
        ]))));
        chain.answers(host);
        chain
    }

    /// `page` holds `lines` paragraphs, each with its number for words.
    pub(super) fn writes_out(&self, page: PageId, lines: u64) {
        let blocks = (0..lines).map(|line| PageBlock {
            id: line_id(line),
            parent: None,
            pos: vec![(line / 250) as u8 + 1, (line % 250) as u8 + 1],
            kind: pages::Kind::Paragraph,
            text: format!("line {line}"),
            marks: Vec::new(),
            checked: false,
            rev: 0,
            by: 15,
        });
        let mut pages = self.0.borrow_mut();
        let written = pages.get_mut(&page).expect("a page of this test");
        written.blocks.extend(blocks);
    }

    pub(super) fn answers(&self, host: &view::testing::FakeHost) {
        let asked = self.clone();
        host.handle::<view::methods::Query<pages::Pages>>(move |query| asked.answer(query));
    }

    fn is_unreadable(&self, host: &view::testing::FakeHost, why: &'static str) {
        let asked = self.clone();
        host.handle::<view::methods::Query<pages::Pages>>(move |query| match query {
            Query::Since { page, .. } => {
                let seq = asked.0.borrow()[&page].feed.len() as u64;
                Ok(Reply::Since(Since::Behind { seq }))
            }
            Query::Page { .. } => Err(view::host::Error::new("unavailable", why)),
            query => asked.answer(query),
        });
    }

    fn refuses_to_read(&self, host: &view::testing::FakeHost, which: Which, code: &'static str) {
        let asked = self.clone();
        host.handle::<view::methods::Query<pages::Pages>>(move |query| match which(&query) {
            true => Err(view::host::Error::new(code, NO_ANSWER)),
            false => asked.answer(query),
        });
    }

    /// The first change on the feed is of a revision past the next, as a page read while it moved
    /// hears it, so the page is read whole.
    fn is_past_what_the_feed_tells(&self) {
        let mut pages = self.0.borrow_mut();
        let written = pages.get_mut(&PLANS).expect("a page of this test");
        written.blocks[0].rev += 1;
        for change in &mut written.feed[0].changes {
            if let Change::Text { rev, .. } = change {
                *rev += 1;
            }
        }
    }

    fn forgets(&self, host: &view::testing::FakeHost) {
        let asked = self.clone();
        host.handle::<view::methods::Query<pages::Pages>>(move |query| match query {
            Query::Since { page, .. } => {
                let seq = asked.0.borrow()[&page].feed.len() as u64;
                Ok(Reply::Since(Since::Behind { seq }))
            }
            query => asked.answer(query),
        });
    }

    pub(super) fn edits(&self, by: u64, edits: Vec<BlockEdit>) {
        let tag = 1;
        self.carry(
            by,
            pages::Op::Edit {
                page: PLANS,
                tag,
                edits,
            },
        );
    }

    pub(super) fn answer(&self, query: Query) -> Result<Reply, view::host::Error> {
        let pages = self.0.borrow();
        let written = |page| pages.get(&page).expect("a page of this test");
        Ok(match query {
            Query::Page { page } => Reply::Page(pages.get(&page).map(|held| pages::Page {
                seq: held.feed.len() as u64,
                ..made_page(page)
            })),
            Query::Blocks { page, .. } => Reply::Blocks(answered(written(page).blocks.clone())),
            Query::Since { page, after, .. } => {
                let events = written(page).feed.iter();
                Reply::Since(Since::Events {
                    events: events.filter(|event| event.seq > after).cloned().collect(),
                    more: false,
                })
            }
            Query::Placed { .. } => Reply::Pages(answered(Vec::new())),
            _ => return Err(view::host::malformed("not asked in this test".to_owned())),
        })
    }

    pub(super) fn carry(&self, by: u64, op: pages::Op) -> Submitted {
        if let pages::Op::CreatePage { page, .. } = op {
            let made = self.0.borrow_mut().insert(page, Written::blank());
            assert!(made.is_none(), "page {page} is made once");
        } else if let pages::Op::Edit { page, tag, edits } = op {
            let mut pages = self.0.borrow_mut();
            let written = pages.get_mut(&page).expect("a page of this test");
            let changes = edits.into_iter().map(|edit| written.take(by, edit));
            let changes = changes.collect();
            let seq = written.feed.len() as u64 + 1;
            written.feed.push(Event {
                seq,
                height: seq,
                by,
                tag,
                changes,
            });
        }
        Submitted::Applied {
            frame: FRAME,
            until: UNTIL,
            output: Vec::new(),
        }
    }

    pub(super) fn takes_edits_of(&self, host: &view::testing::FakeHost, by: u64) {
        let chain = self.clone();
        host.handle::<Send>(move |op| Ok(chain.carry(by, op)));
    }

    pub(super) fn title(&self, page: PageId) -> String {
        self.0.borrow()[&page].blocks[0].text.clone()
    }
}

pub(super) fn quiet(host: &view::testing::FakeHost) {
    host.never::<view::methods::Query<identity_role::Contract>>();
    host.never::<view::methods::Query<chat::Chat>>();
    host.never::<view::methods::Query<messaging_trait::Asked>>();
    host.never::<view::methods::Query<agents_trait::Asked>>();
    host.never::<view::methods::Query<hierarchy_trait::Asked>>();
    host.handle::<HostRandom>(|_| Ok(vec![14, 0, 0, 0, 0, 0, 0, 0]));
}

pub(super) fn seated(account: u64) -> Session {
    Session {
        connected: true,
        chain_id: CHAIN.to_owned(),
        account: Some(account),
        ..Session::default()
    }
}

/// Plans open for account 15, with no edit of it answered yet.
pub(super) fn at_plans() -> (TestAppContext, Entity<Pages>, Chain) {
    at_plans_of(0)
}

pub(super) fn line_id(line: u64) -> BlockId {
    1000 + line
}

/// Plans with so many lines under its title, open as `at_plans` opens it.
pub(super) fn at_plans_of(lines: u64) -> (TestAppContext, Entity<Pages>, Chain) {
    let mut cx = TestAppContext::new();
    let host = cx.host();
    quiet(&host);
    let chain = Chain::new(&host);
    chain.writes_out(PLANS, lines);
    host.never::<Send>();
    let session = host.stream::<HostSession>();
    let pages = cx.open::<Pages>();
    cx.memo_checks(lines < 100);
    session.send(seated(15));
    cx.run_until_parked();
    goes_to(&mut cx, &pages, PLANS);
    (cx, pages, chain)
}

pub(super) fn goes_to(cx: &mut TestAppContext, pages: &Entity<Pages>, page: PageId) {
    cx.update(pages, |view, _, cx| view.open(page, cx));
    cx.run_until_parked();
    assert_eq!(shown(cx, pages).1, Some(page));
}

pub(super) fn types(cx: &mut TestAppContext, words: &str) {
    cx.simulate_input(TITLE_FIELD, words);
    cx.run_until_parked();
}

/// The empty block a page without one opens on.
pub(super) fn paragraph() -> String {
    crate::hand::field_id(crate::blocks::mint(&mut 7))
}

pub(super) fn refuses(cx: &TestAppContext, why: &'static str) {
    cx.host().handle::<Send>(move |op| match op {
        pages::Op::Edit { .. } => Ok(Submitted::Refused {
            frame: FRAME,
            until: UNTIL,
            refusal: view::host::Error::new("unauthorized", why),
        }),
        _ => Ok(Submitted::Applied {
            frame: FRAME,
            until: UNTIL,
            output: Vec::new(),
        }),
    });
}

pub(super) fn leaves_in_doubt(cx: &mut TestAppContext) {
    cx.host().handle::<Send>(|_| {
        Ok(Submitted::InDoubt {
            frame: FRAME,
            until: UNTIL,
        })
    });
    cx.host().answer_held::<Send>();
    cx.run_until_parked();
}

pub(super) fn block(height: u64) -> Head {
    Head {
        height,
        time: height,
        id: [0; 32],
    }
}

fn first_edit(cx: &TestAppContext) -> pages::Op {
    let sent = cx.host().requests::<Send>();
    let mut edits = sent
        .into_iter()
        .filter(|op| matches!(op, pages::Op::Edit { .. }));
    edits.next().expect("the first edit is out")
}

#[test]
fn what_is_typed_while_an_edit_saves_is_sent_after_another_page_opens() {
    let (mut cx, pages, chain) = at_plans();
    types(&mut cx, "Plans");
    types(&mut cx, "Plans for May");
    goes_to(&mut cx, &pages, NOTES);
    chain.takes_edits_of(&cx.host(), 15);
    cx.host().answer_held::<Send>();
    cx.run_until_parked();
    assert_eq!(chain.title(PLANS), "Plans for May");
    assert_eq!(chain.title(NOTES), words::UNTITLED.said());
}

#[test]
fn an_edit_refused_after_another_page_opened_says_so_there_and_its_words_stand_in_the_page() {
    let (mut cx, pages, chain) = at_plans();
    types(&mut cx, "Plans");
    types(&mut cx, "Plans for May");
    goes_to(&mut cx, &pages, NOTES);
    refuses(&cx, "only its maker edits this page");
    cx.host().answer_held::<Send>();
    cx.run_until_parked();
    cx.simulate_seconds(15);
    let note = shown(&mut cx, &pages).0.expect("the refusal is said");
    assert!(note.contains("Plans for May"), "{note}");
    assert!(note.contains("only its maker edits this page"), "{note}");
    goes_to(&mut cx, &pages, PLANS);
    let field = cx.field_text(TITLE_FIELD);
    assert_eq!(field.as_deref(), Some("Plans for May"));
    assert_eq!(chain.title(PLANS), words::UNTITLED.said());
    chain.takes_edits_of(&cx.host(), 15);
    types(&mut cx, "Plans for June");
    assert_eq!(chain.title(PLANS), "Plans for June");
}

#[test]
fn an_edit_refused_while_its_page_is_open_shows_the_programs_reason_until_it_is_saved() {
    let (mut cx, _, chain) = at_plans();
    types(&mut cx, "Plans");
    refuses(&cx, "only its maker edits this page");
    cx.host().answer_held::<Send>();
    cx.run_until_parked();
    assert!(cx.has_text("only its maker edits this page"));
    chain.takes_edits_of(&cx.host(), 15);
    types(&mut cx, "Plans for June");
    assert!(cx.has_text(&words::SAVED));
    assert_eq!(chain.title(PLANS), "Plans for June");
}

#[test]
fn a_page_left_with_words_unsent_shows_them_when_opened_again_before_any_answer() {
    let (mut cx, pages, chain) = at_plans();
    types(&mut cx, "Plans");
    types(&mut cx, "Plans for May");
    goes_to(&mut cx, &pages, NOTES);
    goes_to(&mut cx, &pages, PLANS);
    let field = cx.field_text(TITLE_FIELD);
    assert_eq!(field.as_deref(), Some("Plans for May"));
    chain.takes_edits_of(&cx.host(), 15);
    cx.host().answer_held::<Send>();
    cx.run_until_parked();
    assert_eq!(chain.title(PLANS), "Plans for May");
}

#[test]
fn closing_a_page_keeps_sending_what_was_typed_in_it() {
    let (mut cx, pages, chain) = at_plans();
    types(&mut cx, "Plans");
    types(&mut cx, "Plans for May");
    cx.update(&pages, |view, _, cx| view.close(cx));
    cx.run_until_parked();
    chain.takes_edits_of(&cx.host(), 15);
    cx.host().answer_held::<Send>();
    cx.run_until_parked();
    assert_eq!(chain.title(PLANS), "Plans for May");
}

#[test]
fn a_redeploy_while_an_edit_saves_loses_neither_it_nor_what_was_typed_after_it() {
    let (mut cx, _, chain) = at_plans();
    types(&mut cx, "Plans");
    types(&mut cx, "Plans for May");
    let host = cx.host();
    let saved = cx.snapshot().expect("the view is saved");
    let mut sent = host.requests::<Send>().into_iter();
    let first = sent
        .rfind(|op| matches!(op, pages::Op::Edit { .. }))
        .expect("the first edit is out");
    let body = borsh::to_vec(&first).expect("an op encodes");
    chain.takes_edits_of(&host, 15);
    let (session, outbox) = (host.stream::<HostSession>(), host.stream::<OpHeld>());
    let pages = cx.restore::<Pages>(&saved).expect("the view is back");
    session.send(seated(15));
    cx.run_until_parked();
    assert_eq!(shown(&mut cx, &pages).1, Some(PLANS));
    let field = cx.field_text(TITLE_FIELD);
    assert_eq!(field.as_deref(), Some("Plans for May"));
    let call = view::methods::Call {
        target: pages::PROGRAM.to_owned(),
        body,
    };
    outbox.send(Held::Now {
        holding: vec![call.clone()],
        ended: Vec::new(),
    });
    cx.run_until_parked();
    assert_eq!(
        chain.title(PLANS),
        words::UNTITLED.said(),
        "the first is still out"
    );
    let answer = Ok(chain.carry(15, first));
    outbox.send(Held::Ended(HeldEnd { call, answer }));
    cx.run_until_parked();
    assert_eq!(chain.title(PLANS), "Plans for May");
}

pub(super) fn comes_back(cx: &mut TestAppContext, saved: &[u8]) -> Entity<Pages> {
    let session = cx.host().stream::<HostSession>();
    let pages = cx.restore::<Pages>(saved).expect("the view is back");
    session.send(seated(15));
    cx.run_until_parked();
    pages
}

pub(super) fn outbox_is_empty(cx: &mut TestAppContext) {
    cx.host().stream::<OpHeld>().send(Held::Now {
        holding: Vec::new(),
        ended: Vec::new(),
    });
    cx.run_until_parked();
}

pub(super) fn no_block_can_carry_it_any_more(cx: &mut TestAppContext) {
    let heads = cx.host().stream::<ChainHeads>();
    for height in [10, 10 + pages::KEPT_FOR_THE_FRAME_ANCHOR_WINDOW + 1] {
        heads.send(block(height));
        cx.run_until_parked();
    }
}

#[test]
fn an_edit_the_app_went_away_with_is_sent_again_only_once_no_block_can_carry_it() {
    for landed in [true, false] {
        let (mut cx, _, chain) = at_plans();
        types(&mut cx, "Plans");
        let host = cx.host();
        let saved = cx.snapshot().expect("the view is saved");
        let first = first_edit(&cx);
        chain.takes_edits_of(&host, 15);
        let heads = host.stream::<ChainHeads>();
        comes_back(&mut cx, &saved);
        if landed {
            chain.carry(15, first);
        }
        outbox_is_empty(&mut cx);
        let field = cx.field_text(TITLE_FIELD);
        assert_eq!(field.as_deref(), Some("Plans"), "landed before: {landed}");
        assert_eq!(chain.0.borrow()[&PLANS].feed.len(), usize::from(landed));
        if !landed {
            for height in [10, 10 + pages::KEPT_FOR_THE_FRAME_ANCHOR_WINDOW] {
                heads.send(block(height));
                cx.run_until_parked();
            }
            assert_eq!(chain.0.borrow()[&PLANS].feed.len(), 0, "it may still land");
            heads.send(block(11 + pages::KEPT_FOR_THE_FRAME_ANCHOR_WINDOW));
            cx.run_until_parked();
        }
        assert_eq!(chain.title(PLANS), "Plans", "landed before: {landed}");
        assert_eq!(chain.0.borrow()[&PLANS].feed.len(), 1);
        assert!(cx.has_text(&words::SAVED));
    }
}

#[test]
fn an_edit_whose_feed_is_forgotten_is_known_by_the_page_and_never_doubled() {
    for landed in [true, false] {
        let (mut cx, _, chain) = at_plans();
        types(&mut cx, "Plans");
        let host = cx.host();
        let saved = cx.snapshot().expect("the view is saved");
        chain.takes_edits_of(&host, 15);
        if landed {
            chain.carry(15, first_edit(&cx));
        }
        chain.forgets(&host);
        comes_back(&mut cx, &saved);
        outbox_is_empty(&mut cx);
        if !landed {
            assert_eq!(chain.0.borrow()[&PLANS].feed.len(), 0, "it may still land");
            no_block_can_carry_it_any_more(&mut cx);
        }
        assert_eq!(chain.title(PLANS), "Plans", "landed before: {landed}");
        assert_eq!(chain.0.borrow()[&PLANS].feed.len(), 1);
        let field = cx.field_text(TITLE_FIELD);
        assert_eq!(field.as_deref(), Some("Plans"));
    }
}

#[test]
fn words_nobody_can_say_the_end_of_stand_on_the_page_and_wait_for_the_reader() {
    let (mut cx, _, chain) = at_plans();
    types(&mut cx, "Plans");
    let host = cx.host();
    let saved = cx.snapshot().expect("the view is saved");
    chain.takes_edits_of(&host, 15);
    chain.edits(16, vec![put_in_front_of_the_title("Team ")]);
    chain.forgets(&host);
    comes_back(&mut cx, &saved);
    outbox_is_empty(&mut cx);
    no_block_can_carry_it_any_more(&mut cx);
    assert!(cx.has_text(&words::MAY_HAVE_LANDED), "{:?}", cx.texts());
    let field = cx.field_text(TITLE_FIELD).unwrap_or_default();
    assert!(field.contains("Plans"), "{field}");
    assert_eq!(chain.0.borrow()[&PLANS].feed.len(), 1, "only the other's");
}

fn put_in_front_of_the_title(words: &str) -> BlockEdit {
    BlockEdit::EditText {
        block: pages::TITLE,
        rev: 0,
        edits: vec![pages::Splice {
            at: 0,
            delete: 0,
            insert: words.to_owned(),
        }],
    }
}

#[test]
fn words_typed_in_a_block_someone_removed_stand_and_go_back_as_the_block() {
    let paragraph = paragraph();
    let (mut cx, _, chain) = at_plans();
    chain.takes_edits_of(&cx.host(), 15);
    cx.simulate_input(&paragraph, "Bring");
    cx.run_until_parked();
    let block = chain.0.borrow()[&PLANS].blocks[1].id;
    cx.host().never::<Send>();
    cx.simulate_input(&paragraph, "Bring the slides");
    cx.run_until_parked();
    chain.edits(16, vec![BlockEdit::Remove { block }]);
    cx.host().landed();
    cx.run_until_parked();
    let field = cx.field_text(&paragraph);
    assert_eq!(field.as_deref(), Some("Bring the slides"));
    refuses(&cx, "page 3 has no block 8");
    cx.host().answer_held::<Send>();
    cx.run_until_parked();
    chain.takes_edits_of(&cx.host(), 15);
    cx.simulate_input(&paragraph, "Bring the slides.");
    cx.run_until_parked();
    let written = chain.0.borrow()[&PLANS].blocks[1].text.clone();
    assert_eq!(written, "Bring the slides.");
}

#[test]
fn a_block_someone_removed_goes_where_nothing_in_it_was_unsent() {
    let paragraph = paragraph();
    let (mut cx, _, chain) = at_plans();
    chain.takes_edits_of(&cx.host(), 15);
    cx.simulate_input(&paragraph, "Bring");
    cx.run_until_parked();
    let block = chain.0.borrow()[&PLANS].blocks[1].id;
    chain.edits(16, vec![BlockEdit::Remove { block }]);
    cx.host().landed();
    cx.run_until_parked();
    assert_eq!(cx.field_text(&paragraph), None);
}

#[test]
fn a_page_unsent_when_its_pane_closed_is_sent_by_the_one_beside_it_and_not_before() {
    let (mut one, _, chain) = at_plans();
    let mut two = TestAppContext::new();
    let host = two.host();
    host.share_store(&one.host());
    quiet(&host);
    host.handle::<HostRandom>(|_| Ok(vec![15, 0, 0, 0, 0, 0, 0, 0]));
    chain.answers(&host);
    chain.takes_edits_of(&host, 15);
    let (session, changes) = (
        host.stream::<HostSession>(),
        host.stream::<view::methods::StoreChanges>(),
    );
    let beside = two.open::<Pages>();
    session.send(seated(15));
    two.run_until_parked();
    goes_to(&mut two, &beside, NOTES);

    types(&mut one, "Plans");
    types(&mut one, "Plans for May");
    changes.send("unsent/15/0e00000000000000/3".to_owned());
    two.run_until_parked();
    let is_here =
        |two: &mut TestAppContext| two.update(&beside, |view, _, _| !view.left.is_empty());
    assert!(!is_here(&mut two), "the pane that sends it stands");

    one.close();
    two.run_until_parked();
    assert!(is_here(&mut two));
    outbox_is_empty(&mut two);
    no_block_can_carry_it_any_more(&mut two);
    assert_eq!(chain.title(PLANS), "Plans for May");
    assert_eq!(chain.0.borrow()[&PLANS].feed.len(), 1);
    assert!(!is_here(&mut two));
    let lies = host.keys_kept("unsent/15/0e00000000000000/3");
    assert!(
        lies.is_empty(),
        "nothing of it stays on the device: {lies:?}"
    );
}

fn put_back(chain: &Chain, older: &TestAppContext) -> TestAppContext {
    let left = older.snapshot().expect("the view is saved");
    let mut cx = TestAppContext::new();
    quiet(&cx.host());
    chain.answers(&cx.host());
    cx.host().never::<Send>();
    comes_back(&mut cx, &left);
    cx
}

#[test]
fn words_an_older_view_left_outlive_the_pane_they_were_opened_in_once() {
    let (mut older, _, chain) = at_plans();
    let no_turns = "an older view kept no slot";
    (older.host()).refuse::<StoreTurn>(refusal::UNKNOWN_REQUEST, no_turns);
    types(&mut older, "Plans");
    types(&mut older, "Plans for May");
    let mut once = put_back(&chain, &older);
    let mut cx = TestAppContext::new();
    let host = cx.host();
    host.share_store(&once.host());
    once.close();

    quiet(&host);
    chain.answers(&host);
    chain.takes_edits_of(&host, 15);
    let session = host.stream::<HostSession>();
    let pages = cx.open::<Pages>();
    session.send(seated(15));
    cx.run_until_parked();
    goes_to(&mut cx, &pages, PLANS);
    let field = cx.field_text(TITLE_FIELD);
    assert_eq!(field.as_deref(), Some("Plans for May"));
    outbox_is_empty(&mut cx);
    no_block_can_carry_it_any_more(&mut cx);
    assert_eq!(chain.title(PLANS), "Plans for May");
}

#[test]
fn words_typed_as_one_account_are_never_sent_as_another() {
    let (mut cx, pages, chain) = at_plans();
    let session = cx.host().stream::<HostSession>();
    types(&mut cx, "Plans");
    types(&mut cx, "Plans for May");
    session.send(seated(18));
    cx.run_until_parked();
    let field = cx.field_text(TITLE_FIELD);
    assert_eq!(field.as_deref(), Some(words::UNTITLED.said()));
    chain.takes_edits_of(&cx.host(), 15);
    cx.host().answer_held::<Send>();
    cx.run_until_parked();
    assert_eq!(
        chain.title(PLANS),
        "Plans",
        "the rest waits for its account"
    );
    session.send(seated(15));
    cx.run_until_parked();
    assert_eq!(chain.title(PLANS), "Plans for May");
    assert_eq!(shown(&mut cx, &pages).1, Some(PLANS));
}

#[test]
fn a_page_only_read_is_left_with_nothing_sent() {
    let (mut cx, pages, _) = at_plans();
    goes_to(&mut cx, &pages, NOTES);
    cx.update(&pages, |view, _, cx| view.close(cx));
    cx.run_until_parked();
    let sent = cx.host().requests::<Send>();
    let edits = sent
        .iter()
        .filter(|op| matches!(op, pages::Op::Edit { .. }));
    assert_eq!(edits.count(), 0, "{sent:?}");
}

#[test]
fn a_page_opened_before_its_account_is_known_shows_the_words_left_for_it() {
    let (mut cx, pages, _) = at_plans();
    types(&mut cx, "Plans");
    types(&mut cx, "Plans for May");
    goes_to(&mut cx, &pages, NOTES);
    let host = cx.host();
    let saved = cx.snapshot().expect("the view is saved");
    let (session, _outbox) = (host.stream::<HostSession>(), host.stream::<OpHeld>());
    let pages = cx.restore::<Pages>(&saved).expect("the view is back");
    cx.update(&pages, |view, _, cx| view.open(PLANS, cx));
    session.send(seated(15));
    cx.run_until_parked();
    let field = cx.field_text(TITLE_FIELD);
    assert_eq!(field.as_deref(), Some("Plans for May"));
}

#[test]
fn an_edit_in_doubt_is_refused_once_no_block_can_carry_it_and_the_next_carries_its_words() {
    let (mut cx, _, chain) = at_plans();
    let heads = cx.host().stream::<ChainHeads>();
    types(&mut cx, "Plans");
    types(&mut cx, "Plans for May");
    leaves_in_doubt(&mut cx);
    heads.send(block(UNTIL));
    cx.run_until_parked();
    assert!(!cx.has_text(&words::NEVER_LANDED), "a block may carry it");
    heads.send(block(UNTIL + 1));
    cx.run_until_parked();
    assert!(cx.has_text(&words::NEVER_LANDED), "{:?}", cx.texts());
    let field = cx.field_text(TITLE_FIELD);
    assert_eq!(field.as_deref(), Some("Plans for May"));
    chain.takes_edits_of(&cx.host(), 15);
    types(&mut cx, "Plans for June");
    assert_eq!(chain.title(PLANS), "Plans for June");
    assert_eq!(chain.0.borrow()[&PLANS].feed.len(), 1);
    assert!(cx.has_text(&words::SAVED));
}

#[test]
fn an_edit_in_doubt_that_landed_is_found_in_the_feed_and_the_rest_goes_after_it() {
    let (mut cx, _, chain) = at_plans();
    let heads = cx.host().stream::<ChainHeads>();
    types(&mut cx, "Plans");
    types(&mut cx, "Plans for May");
    leaves_in_doubt(&mut cx);
    chain.carry(15, first_edit(&cx));
    chain.takes_edits_of(&cx.host(), 15);
    heads.send(block(UNTIL + 1));
    cx.run_until_parked();
    assert_eq!(chain.title(PLANS), "Plans for May");
    assert_eq!(chain.0.borrow()[&PLANS].feed.len(), 2);
    assert!(cx.has_text(&words::SAVED), "{:?}", cx.texts());
}

#[test]
fn an_edit_that_lands_after_it_was_given_up_is_still_known_for_the_readers_own() {
    let (mut cx, _, chain) = at_plans();
    let heads = cx.host().stream::<ChainHeads>();
    types(&mut cx, "Plans");
    leaves_in_doubt(&mut cx);
    heads.send(block(UNTIL + 1));
    cx.run_until_parked();
    assert!(cx.has_text(&words::NEVER_LANDED), "{:?}", cx.texts());
    chain.carry(15, first_edit(&cx));
    chain.takes_edits_of(&cx.host(), 15);
    types(&mut cx, "Plans for June");
    assert_eq!(chain.title(PLANS), "Plans for June");
    assert_eq!(chain.0.borrow()[&PLANS].feed.len(), 2);
    assert!(cx.has_text(&words::SAVED));
}

#[test]
fn an_edit_in_doubt_on_a_page_left_says_it_never_landed_where_the_reader_is() {
    let (mut cx, pages, _) = at_plans();
    let heads = cx.host().stream::<ChainHeads>();
    types(&mut cx, "Plans");
    types(&mut cx, "Plans for May");
    goes_to(&mut cx, &pages, NOTES);
    leaves_in_doubt(&mut cx);
    assert_eq!(shown(&mut cx, &pages).0, None);
    heads.send(block(UNTIL + 1));
    cx.run_until_parked();
    let note = shown(&mut cx, &pages).0.expect("its end is said");
    assert!(note.contains("Plans for May"), "{note}");
    assert!(note.contains(words::NEVER_LANDED.said()), "{note}");
    goes_to(&mut cx, &pages, PLANS);
    let field = cx.field_text(TITLE_FIELD);
    assert_eq!(field.as_deref(), Some("Plans for May"));
}

#[test]
fn an_edit_in_doubt_ends_in_the_views_next_instance() {
    let (mut cx, _, chain) = at_plans();
    types(&mut cx, "Plans");
    types(&mut cx, "Plans for May");
    let _heads = cx.host().stream::<ChainHeads>();
    leaves_in_doubt(&mut cx);
    let saved = cx.snapshot().expect("the view is saved");
    let host = cx.host();
    let (session, heads) = (host.stream::<HostSession>(), host.stream::<ChainHeads>());
    cx.restore::<Pages>(&saved).expect("the view is back");
    session.send(seated(15));
    cx.run_until_parked();
    heads.send(block(UNTIL + 1));
    cx.run_until_parked();
    assert!(cx.has_text(&words::NEVER_LANDED), "{:?}", cx.texts());
    chain.takes_edits_of(&host, 15);
    types(&mut cx, "Plans for June");
    assert_eq!(chain.title(PLANS), "Plans for June");
}

#[test]
fn a_feed_that_does_not_answer_is_said_and_saving_again_reads_it_again() {
    let (mut cx, _, chain) = at_plans();
    types(&mut cx, "Plans");
    types(&mut cx, "Plans for May");
    chain.refuses_to_read(&cx.host(), READS[0].0, "unavailable");
    chain.takes_edits_of(&cx.host(), 15);
    cx.host().answer_held::<Send>();
    cx.run_until_parked();
    assert!(says_no_answer(&cx), "{:?}", cx.texts());
    chain.answers(&cx.host());
    types(&mut cx, "Plans for June");
    assert_eq!(chain.title(PLANS), "Plans for June");
    assert_eq!(chain.0.borrow()[&PLANS].feed.len(), 2);
    assert!(cx.has_text(&words::SAVED));
}

fn says_no_answer(cx: &TestAppContext) -> bool {
    cx.texts().iter().any(|text| text.contains(NO_ANSWER))
}

fn blocks_land(cx: &mut TestAppContext, heads: &view::testing::StreamSender<ChainHeads>) {
    for height in [20, 21] {
        heads.send(block(height));
        cx.run_until_parked();
    }
}

#[test]
fn what_was_typed_goes_on_by_itself_once_a_node_tells_how_the_last_edit_ended() {
    let (mut cx, _, chain) = at_plans();
    let heads = cx.host().stream::<ChainHeads>();
    types(&mut cx, "Plans");
    types(&mut cx, "Plans for May");
    chain.refuses_to_read(&cx.host(), READS[0].0, refusal::NODE_FAILED);
    chain.takes_edits_of(&cx.host(), 15);
    cx.host().answer_held::<Send>();
    cx.run_until_parked();
    assert_eq!(chain.title(PLANS), "Plans");
    assert!(!says_no_answer(&cx), "{:?}", cx.texts());
    chain.answers(&cx.host());
    blocks_land(&mut cx, &heads);
    assert_eq!(chain.title(PLANS), "Plans for May");
    assert_eq!(chain.0.borrow()[&PLANS].feed.len(), 2);
    assert!(cx.has_text(&words::SAVED), "{:?}", cx.texts());
}

#[test]
fn an_edit_that_never_landed_goes_again_by_itself_once_a_node_says_so() {
    let (mut cx, _, chain) = at_plans();
    types(&mut cx, "Plans");
    let host = cx.host();
    let saved = cx.snapshot().expect("the view is saved");
    chain.takes_edits_of(&host, 15);
    comes_back(&mut cx, &saved);
    outbox_is_empty(&mut cx);
    chain.refuses_to_read(&host, READS[0].0, refusal::NODE_FAILED);
    no_block_can_carry_it_any_more(&mut cx);
    assert_eq!(chain.0.borrow()[&PLANS].feed.len(), 0);
    assert!(!says_no_answer(&cx), "{:?}", cx.texts());
    chain.answers(&host);
    let heads = host.stream::<ChainHeads>();
    blocks_land(&mut cx, &heads);
    assert_eq!(chain.title(PLANS), "Plans");
    assert_eq!(chain.0.borrow()[&PLANS].feed.len(), 1);
    assert!(cx.has_text(&words::SAVED), "{:?}", cx.texts());
}

#[test]
fn an_edit_refused_as_the_network_went_away_is_judged_once_a_node_answers() {
    for (read, tells) in READS {
        let (mut cx, _, chain) = at_plans();
        let host = cx.host();
        let heads = host.stream::<ChainHeads>();
        types(&mut cx, "Plans");
        chain.edits(16, vec![put_in_front_of_the_title("Team ")]);
        tells(&chain);
        chain.refuses_to_read(&host, read, refusal::NODE_FAILED);
        refuses(&cx, "page 3 has moved");
        host.answer_held::<Send>();
        cx.run_until_parked();
        assert!(!says_no_answer(&cx), "{:?}", cx.texts());
        assert!(!cx.has_text("page 3 has moved"), "{:?}", cx.texts());
        chain.takes_edits_of(&host, 15);
        chain.answers(&host);
        blocks_land(&mut cx, &heads);
        let title = chain.title(PLANS);
        assert!(title.contains("Team") & title.contains("Plans"), "{title}");
        assert_eq!(chain.0.borrow()[&PLANS].feed.len(), 2);
    }
}

#[test]
fn a_page_that_could_not_be_read_again_is_read_at_its_next_change() {
    let (mut cx, _, chain) = at_plans();
    let host = cx.host();
    let (node, heads) = (host.stand::<pages::Pages>(), host.stream::<ChainHeads>());
    types(&mut cx, "Plans");
    leaves_in_doubt(&mut cx);
    chain.is_unreadable(&host, "the page could not be read");
    chain.edits(16, vec![put_in_front_of_the_title("Team ")]);
    heads.send(block(UNTIL + 1));
    cx.run_until_parked();
    let said = cx.texts();
    let why = said.iter().any(|text| text.contains("could not be read"));
    assert!(why, "{said:?}");
    chain.forgets(&host);
    chain.edits(16, vec![put_in_front_of_the_title("Our ")]);
    node.moved();
    cx.run_until_parked();
    assert!(cx.has_text(&words::MAY_HAVE_LANDED), "{:?}", cx.texts());
}

#[test]
fn what_someone_wrote_as_the_network_went_away_is_read_once_a_node_answers() {
    for (read, tells) in READS {
        let (mut cx, _, chain) = at_plans();
        let host = cx.host();
        let (node, heads) = (host.stand::<pages::Pages>(), host.stream::<ChainHeads>());
        chain.refuses_to_read(&host, read, refusal::NODE_FAILED);
        chain.edits(16, vec![put_in_front_of_the_title("Team ")]);
        tells(&chain);
        node.moved();
        cx.run_until_parked();
        for height in [10, 11] {
            heads.send(block(height));
            cx.run_until_parked();
        }
        let title = cx.field_text(TITLE_FIELD).unwrap_or_default();
        assert!(!title.contains("Team"), "{title}");
        assert!(!says_no_answer(&cx), "{:?}", cx.texts());
        chain.answers(&host);
        blocks_land(&mut cx, &heads);
        let title = cx.field_text(TITLE_FIELD).unwrap_or_default();
        assert!(title.contains("Team"), "{title}");
    }
}

const TO_KEEP_IT: &str = "Create an account to keep what you write here";

const PANES: [(bool, f32); 2] = [(true, 390.), (false, 1200.)];

#[test]
fn what_is_written_with_no_account_says_so_and_goes_out_as_the_first_ones_there() {
    for (touch, wide) in PANES {
        let mut cx = TestAppContext::new();
        let host = cx.host();
        quiet(&host);
        let chain = Chain::new(&host);
        chain.takes_edits_of(&host, 15);
        let (session, key) = (host.stream::<HostSession>(), host.stream::<WatchKey>());
        cx.simulate_resize(wide, 844.);
        let pages = cx.open::<Pages>();
        cx.simulate_touch(touch);
        session.send(Session {
            account: None,
            ..seated(15)
        });
        key.send(KeyState::Open("0102".into()));
        cx.run_until_parked();
        goes_to(&mut cx, &pages, PLANS);
        assert!(cx.has_text(TO_KEEP_IT), "touch {touch}: {:?}", cx.texts());
        types(&mut cx, "Plans for May");
        goes_to(&mut cx, &pages, NOTES);
        types(&mut cx, "Notes for May");
        let sent = host.requests::<Send>();
        let edits = sent
            .iter()
            .filter(|op| matches!(op, pages::Op::Edit { .. }));
        assert_eq!(edits.count(), 0, "nobody signs it yet: {sent:?}");
        session.send(seated(15));
        cx.run_until_parked();
        let titles = [PLANS, NOTES].map(|page| chain.title(page));
        assert_eq!(titles, ["Plans for May", "Notes for May"], "touch {touch}");
        assert!(!cx.has_text(TO_KEEP_IT), "touch {touch}");
    }
}

#[test]
fn an_edit_refused_on_a_phone_says_why_under_the_pages_title() {
    let (mut cx, _, _) = at_plans();
    cx.simulate_resize(390., 844.);
    cx.simulate_touch(true);
    cx.run_until_parked();
    assert!(cx.find("pages-page-caption").is_none());
    types(&mut cx, "Plans for May");
    refuses(&cx, "only its maker edits this page");
    cx.host().answer_held::<Send>();
    cx.run_until_parked();
    assert!(cx.find("pages-page-caption").is_some(), "{:?}", cx.texts());
    assert!(cx.has_text("only its maker edits this page"));
}

#[test]
fn what_is_written_under_a_locked_key_goes_out_beside_a_refused_edit_of_the_same_page() {
    let (mut cx, pages, chain) = at_plans_of(1);
    let host = cx.host();
    let (session, key) = (host.stream::<HostSession>(), host.stream::<WatchKey>());
    types(&mut cx, "Plans for May");
    refuses(&cx, "only its maker edits this page");
    host.answer_held::<Send>();
    cx.run_until_parked();
    session.send(Session {
        account: None,
        ..seated(15)
    });
    key.send(KeyState::Locked);
    cx.run_until_parked();
    let sent = host.requests::<Send>().len();
    cx.simulate_input(&crate::hand::field_id(line_id(0)), "written under lock");
    cx.run_until_parked();
    assert_eq!(host.requests::<Send>().len(), sent, "nobody signs it yet");
    chain.takes_edits_of(&host, 15);
    session.send(seated(15));
    cx.run_until_parked();
    let written = chain.0.borrow()[&PLANS].blocks.clone();
    let says: Vec<&str> = written.iter().map(|block| block.text.as_str()).collect();
    assert_eq!(says, ["Plans for May", "written under lock"]);
    let is_let_go = cx.update(&pages, |view, _, _| view.held((None, PLANS)).is_none());
    assert!(is_let_go, "it never heard its own edit land");
}
