use std::cell::RefCell;
use std::collections::BTreeMap;

use pages::{BlockEdit, Change, Event, PageBlock, Since, order};
use view::methods::{ChainHeads, Head, Held, HeldEnd, OpHeld};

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
            other => panic!("no test here makes {other:?}"),
        }
    }
}

/// Two pages the pages program would keep, each edit it applies told on its page's feed.
#[derive(Clone)]
pub(super) struct Chain(pub(super) Rc<RefCell<BTreeMap<PageId, Written>>>);

impl Chain {
    fn new(host: &view::testing::FakeHost) -> Self {
        let chain = Chain(Rc::new(RefCell::new(BTreeMap::from([
            (PLANS, Written::blank()),
            (NOTES, Written::blank()),
        ]))));
        chain.answers(host);
        chain
    }

    fn answers(&self, host: &view::testing::FakeHost) {
        let asked = self.clone();
        host.handle::<view::methods::Query<pages::Pages>>(move |query| asked.answer(query));
    }

    fn tells_no_edits(&self, host: &view::testing::FakeHost, why: &'static str) {
        let asked = self.clone();
        host.handle::<view::methods::Query<pages::Pages>>(move |query| match query {
            Query::Since { .. } => Err(view::host::Error::new("node_failed", why)),
            query => asked.answer(query),
        });
    }

    fn answer(&self, query: Query) -> Result<Reply, view::host::Error> {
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

    fn title(&self, page: PageId) -> String {
        self.0.borrow()[&page].blocks[0].text.clone()
    }
}

fn quiet(host: &view::testing::FakeHost) {
    host.never::<view::methods::Query<identity::Identity>>();
    host.never::<view::methods::Query<chat::Chat>>();
    host.never::<view::methods::Query<conversations::Conversations>>();
    host.never::<view::methods::Query<harness::Harness>>();
    host.never::<view::methods::Query<hierarchy::Hierarchy>>();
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
    let mut cx = TestAppContext::new();
    let host = cx.host();
    quiet(&host);
    let chain = Chain::new(&host);
    host.never::<Send>();
    let session = host.stream::<HostSession>();
    let pages = cx.open::<Pages>();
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

fn refuses(cx: &TestAppContext, why: &'static str) {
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

fn leaves_in_doubt(cx: &mut TestAppContext) {
    cx.host().handle::<Send>(|_| {
        Ok(Submitted::InDoubt {
            frame: FRAME,
            until: UNTIL,
        })
    });
    cx.host().answer_held::<Send>();
    cx.run_until_parked();
}

fn block(height: u64) -> Head {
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
    assert_eq!(chain.title(NOTES), words::UNTITLED);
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
    let note = shown(&mut cx, &pages).0.expect("the refusal is said");
    assert!(note.contains("Plans for May"), "{note}");
    assert!(note.contains("only its maker edits this page"), "{note}");
    goes_to(&mut cx, &pages, PLANS);
    let field = cx.field_text(TITLE_FIELD);
    assert_eq!(field.as_deref(), Some("Plans for May"));
    assert_eq!(chain.title(PLANS), words::UNTITLED);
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
    assert!(cx.has_text(words::SAVED));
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
        words::UNTITLED,
        "the first is still out"
    );
    let answer = Ok(chain.carry(15, first));
    outbox.send(Held::Ended(HeldEnd { call, answer }));
    cx.run_until_parked();
    assert_eq!(chain.title(PLANS), "Plans for May");
}

#[test]
fn a_restored_edit_the_outbox_no_longer_holds_is_looked_for_in_the_feed_and_sent_once() {
    for landed in [true, false] {
        let (mut cx, _, chain) = at_plans();
        types(&mut cx, "Plans");
        let host = cx.host();
        let saved = cx.snapshot().expect("the view is saved");
        let mut sent = host.requests::<Send>();
        let first = sent.pop().expect("the edit is out");
        chain.takes_edits_of(&host, 15);
        let (session, outbox) = (host.stream::<HostSession>(), host.stream::<OpHeld>());
        cx.restore::<Pages>(&saved).expect("the view is back");
        session.send(seated(15));
        cx.run_until_parked();
        if landed {
            chain.carry(15, first);
        }
        outbox.send(Held::Now {
            holding: Vec::new(),
            ended: Vec::new(),
        });
        cx.run_until_parked();
        assert_eq!(chain.title(PLANS), "Plans", "landed before: {landed}");
        assert_eq!(chain.0.borrow()[&PLANS].feed.len(), 1);
    }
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
    assert_eq!(field.as_deref(), Some(words::UNTITLED));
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
    assert!(!cx.has_text(words::NEVER_LANDED), "a block may carry it");
    heads.send(block(UNTIL + 1));
    cx.run_until_parked();
    assert!(cx.has_text(words::NEVER_LANDED), "{:?}", cx.texts());
    let field = cx.field_text(TITLE_FIELD);
    assert_eq!(field.as_deref(), Some("Plans for May"));
    chain.takes_edits_of(&cx.host(), 15);
    types(&mut cx, "Plans for June");
    assert_eq!(chain.title(PLANS), "Plans for June");
    assert_eq!(chain.0.borrow()[&PLANS].feed.len(), 1);
    assert!(cx.has_text(words::SAVED));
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
    assert!(cx.has_text(words::SAVED), "{:?}", cx.texts());
}

#[test]
fn an_edit_that_lands_after_it_was_given_up_is_still_known_for_the_readers_own() {
    let (mut cx, _, chain) = at_plans();
    let heads = cx.host().stream::<ChainHeads>();
    types(&mut cx, "Plans");
    leaves_in_doubt(&mut cx);
    heads.send(block(UNTIL + 1));
    cx.run_until_parked();
    assert!(cx.has_text(words::NEVER_LANDED), "{:?}", cx.texts());
    chain.carry(15, first_edit(&cx));
    chain.takes_edits_of(&cx.host(), 15);
    types(&mut cx, "Plans for June");
    assert_eq!(chain.title(PLANS), "Plans for June");
    assert_eq!(chain.0.borrow()[&PLANS].feed.len(), 2);
    assert!(cx.has_text(words::SAVED));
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
    assert!(note.contains(words::NEVER_LANDED), "{note}");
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
    assert!(cx.has_text(words::NEVER_LANDED), "{:?}", cx.texts());
    chain.takes_edits_of(&host, 15);
    types(&mut cx, "Plans for June");
    assert_eq!(chain.title(PLANS), "Plans for June");
}

#[test]
fn a_feed_that_does_not_answer_is_said_and_saving_again_reads_it_again() {
    let (mut cx, _, chain) = at_plans();
    types(&mut cx, "Plans");
    types(&mut cx, "Plans for May");
    chain.tells_no_edits(&cx.host(), "the node did not answer");
    chain.takes_edits_of(&cx.host(), 15);
    cx.host().answer_held::<Send>();
    cx.run_until_parked();
    let said = cx.texts();
    let why = said.iter().any(|text| text.contains("did not answer"));
    assert!(why, "{said:?}");
    chain.answers(&cx.host());
    types(&mut cx, "Plans for June");
    assert_eq!(chain.title(PLANS), "Plans for June");
    assert_eq!(chain.0.borrow()[&PLANS].feed.len(), 2);
    assert!(cx.has_text(words::SAVED));
}
