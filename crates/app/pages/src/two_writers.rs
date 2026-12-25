//! Two writers of one page at one moment, natively over `program::MockHost`: whichever lands first,
//! nobody's words are gone or doubled, a wish already true is no refusal, and a removal stops at
//! what its remover had not read.
use ::program::{Env, Error, MockHost, Program, QueryCtx, code};

use crate::*;

const ADA: u64 = 1;
const BO: u64 = 2;
const PAGE: PageId = 7;

fn env(account: u64, height: u64) -> Env {
    Env {
        height,
        ..MockHost::env(PROGRAM).signed([account as u8; 32], Some(account))
    }
}

fn send(host: &MockHost, account: u64, op: Op) -> Result<Vec<u64>, Error> {
    Pages::execute(&host.exec(env(account, 3)), op)?;
    Ok(abi::decode(&host.take_output()).unwrap_or_default())
}

fn edits(host: &MockHost, account: u64, edits: Vec<BlockEdit>) -> Result<Vec<u64>, Error> {
    let edit = Op::Edit {
        page: PAGE,
        tag: 0,
        edits,
    };
    send(host, account, edit)
}

fn ask(host: &MockHost, query: Query) -> Reply {
    let ctx: QueryCtx = host.query(MockHost::env(PROGRAM));
    Pages::query(&ctx, query).unwrap()
}

fn under(block: BlockId, parent: Option<BlockId>, kind: Kind, text: &str) -> BlockEdit {
    BlockEdit::Insert {
        block,
        parent,
        after: None,
        kind,
        text: text.into(),
        marks: Vec::new(),
    }
}

fn paragraph(block: BlockId, after: Option<BlockId>, text: &str) -> BlockEdit {
    BlockEdit::Insert {
        block,
        parent: None,
        after,
        kind: Kind::Paragraph,
        text: text.into(),
        marks: Vec::new(),
    }
}

fn typed(block: BlockId, at: u32, delete: u32, insert: &str) -> BlockEdit {
    BlockEdit::EditText {
        block,
        rev: 0,
        edits: vec![Splice {
            at,
            delete,
            insert: insert.into(),
        }],
    }
}

fn split(block: BlockId, at: u32, new: BlockId) -> BlockEdit {
    BlockEdit::Split {
        block,
        rev: 0,
        at,
        new,
        parent: None,
        after: Some(block),
        kind: Kind::Paragraph,
    }
}

fn marked(start: u32, end: u32, style: Style) -> Marked {
    Marked { start, end, style }
}

fn page_of(texts: &[&str]) -> MockHost {
    let host = MockHost::default();
    let made = Op::CreatePage {
        page: PAGE,
        place: Place::Shared,
        parent: None,
        title: "Notes".into(),
    };
    send(&host, ADA, made).unwrap();
    let blocks = (1..).zip(texts);
    let blocks = blocks.map(|(id, text): (BlockId, _)| {
        paragraph(id, id.checked_sub(1).filter(|id| *id > 0), text)
    });
    edits(&host, ADA, blocks.collect()).unwrap();
    host
}

fn blocks(host: &MockHost) -> Vec<PageBlock> {
    let every = Query::Blocks {
        page: PAGE,
        list: PageRequest::every(),
    };
    let Reply::Blocks(page) = ask(host, every) else {
        panic!()
    };
    page.items
}

fn block(host: &MockHost, id: BlockId) -> Option<PageBlock> {
    blocks(host).into_iter().find(|block| block.id == id)
}

fn texts_under(host: &MockHost, parent: Option<BlockId>) -> Vec<String> {
    let mut rows = blocks(host);
    rows.retain(|block| (block.parent == parent) & (block.id != TITLE));
    rows.sort_by(|a, b| a.pos.cmp(&b.pos));
    rows.into_iter().map(|block| block.text).collect()
}

fn texts(host: &MockHost) -> Vec<String> {
    texts_under(host, None)
}

fn seq(host: &MockHost) -> u64 {
    let Reply::Page(Some(page)) = ask(host, Query::Page { page: PAGE }) else {
        panic!()
    };
    page.seq
}

fn runs(host: &MockHost) -> Vec<Run> {
    let every = Query::Runs {
        page: PAGE,
        list: PageRequest::every(),
    };
    let Reply::Runs(runs) = ask(host, every) else {
        panic!()
    };
    runs.items
}

fn in_either_order(texts: &[&str], ada: BlockEdit, bo: BlockEdit) -> [MockHost; 2] {
    let first = page_of(texts);
    edits(&first, ADA, vec![ada.clone()]).unwrap();
    edits(&first, BO, vec![bo.clone()]).unwrap();
    let second = page_of(texts);
    edits(&second, BO, vec![bo]).unwrap();
    edits(&second, ADA, vec![ada]).unwrap();
    [first, second]
}

#[test]
fn two_splits_of_one_paragraph_leave_its_words_once() {
    for host in in_either_order(&["one two three"], split(1, 4, 11), split(1, 8, 12)) {
        assert_eq!(texts(&host).concat(), "one two three", "{:?}", texts(&host));
        assert_eq!(texts(&host).len(), 3);
        assert_eq!(texts(&host)[0], "one ");
    }
    for host in in_either_order(&["one two"], split(1, 4, 11), split(1, 4, 12)) {
        assert_eq!(texts(&host), ["one ", "", "two"]);
    }
}

#[test]
fn a_split_takes_the_words_as_they_stand_when_it_lands() {
    let host = page_of(&["one two three"]);
    edits(&host, ADA, vec![typed(1, 7, 6, " four")]).unwrap();
    let revs = edits(&host, BO, vec![split(1, 4, 11)]).unwrap();
    assert_eq!(texts(&host), ["one ", "two four"]);
    assert_eq!(revs, [block(&host, 1).unwrap().rev]);

    let host = page_of(&["one two"]);
    edits(&host, ADA, vec![typed(1, 4, 0, "new ")]).unwrap();
    edits(&host, BO, vec![split(1, 4, 11)]).unwrap();
    assert_eq!(
        texts(&host),
        ["one new ", "two"],
        "written at the cut stays"
    );
}

#[test]
fn words_typed_past_a_split_that_landed_first_are_not_lost() {
    let host = page_of(&["one two"]);
    edits(&host, ADA, vec![split(1, 4, 11)]).unwrap();
    edits(&host, BO, vec![typed(1, 7, 0, " more")]).unwrap();
    assert_eq!(texts(&host), ["one  more", "two"]);
}

#[test]
fn a_split_carries_its_words_styles_and_never_cuts_a_mention() {
    let host = page_of(&[]);
    let ada = marked(0, 4, Style::Mention("<@1>".into()));
    let bold = marked(2, 8, Style::Strong);
    let greeting = BlockEdit::Insert {
        block: 1,
        parent: None,
        after: None,
        kind: Kind::Paragraph,
        text: "@Ada, hi".into(),
        marks: vec![ada.clone(), bold],
    };
    edits(&host, ADA, vec![greeting]).unwrap();
    edits(&host, BO, vec![split(1, 2, 11)]).unwrap();
    assert_eq!(texts(&host), ["@Ada", ", hi"]);
    let head = block(&host, 1).unwrap().marks;
    assert_eq!(head, [ada, marked(2, 4, Style::Strong)]);
    let tail = block(&host, 11).unwrap().marks;
    assert_eq!(tail, [marked(0, 4, Style::Strong)]);
}

#[test]
fn a_split_of_a_block_that_is_gone_is_refused_by_name() {
    let host = page_of(&["one two", "three"]);
    edits(&host, ADA, vec![BlockEdit::Remove { block: 1 }]).unwrap();
    let refused = host.refused(|| edits(&host, BO, vec![split(1, 4, 11)]));
    assert_eq!(refused.code, code::NOT_FOUND);
    assert!(refused.message.contains("no block 1"), "{refused:?}");
    assert_eq!(texts(&host), ["three"]);
}

#[test]
fn a_join_takes_the_words_as_they_stand_when_it_lands() {
    let host = page_of(&["one", " two"]);
    edits(&host, ADA, vec![typed(2, 4, 0, " three")]).unwrap();
    let revs = edits(&host, BO, vec![BlockEdit::Join { block: 2, into: 1 }]).unwrap();
    assert_eq!(texts(&host), ["one two three"]);
    assert_eq!(revs, [block(&host, 1).unwrap().rev]);

    let host = page_of(&["one", " two"]);
    edits(&host, BO, vec![BlockEdit::Join { block: 2, into: 1 }]).unwrap();
    let refused = host.refused(|| edits(&host, ADA, vec![typed(2, 4, 0, " three")]));
    assert_eq!(refused.code, code::NOT_FOUND);
    assert_eq!(texts(&host), ["one two"]);
}

#[test]
fn two_joins_of_one_block_put_its_words_once() {
    let join = BlockEdit::Join { block: 2, into: 1 };
    for host in in_either_order(&["one", " two"], join.clone(), join) {
        assert_eq!(texts(&host), ["one two"]);
    }
}

#[test]
fn a_join_into_a_block_that_is_gone_is_refused_by_name_and_keeps_its_words() {
    let host = page_of(&["one", " two", " three"]);
    edits(&host, ADA, vec![BlockEdit::Join { block: 2, into: 1 }]).unwrap();
    let late = vec![BlockEdit::Join { block: 3, into: 2 }];
    let refused = host.refused(|| edits(&host, BO, late));
    assert_eq!(refused.code, code::NOT_FOUND);
    assert_eq!(texts(&host), ["one two", " three"]);

    let host = page_of(&["one", " two", " three"]);
    edits(&host, BO, vec![BlockEdit::Join { block: 3, into: 2 }]).unwrap();
    edits(&host, ADA, vec![BlockEdit::Join { block: 2, into: 1 }]).unwrap();
    assert_eq!(texts(&host), ["one two three"]);
}

#[test]
fn a_join_brings_the_styles_and_the_children_and_bold_does_not_run_on() {
    let host = page_of(&[]);
    let bold = BlockEdit::Insert {
        block: 1,
        parent: None,
        after: None,
        kind: Kind::Paragraph,
        text: "bold".into(),
        marks: vec![marked(0, 4, Style::Strong)],
    };
    let plain = BlockEdit::Insert {
        block: 2,
        parent: None,
        after: Some(1),
        kind: Kind::Toggle { open: true },
        text: " a link".into(),
        marks: vec![marked(3, 7, Style::Link("https://example.com".into()))],
    };
    let first = under(3, Some(2), Kind::Paragraph, "first");
    let second = BlockEdit::Insert {
        block: 4,
        parent: Some(2),
        after: Some(3),
        kind: Kind::Paragraph,
        text: "second".into(),
        marks: Vec::new(),
    };
    let own = under(5, Some(1), Kind::Paragraph, "own");
    edits(&host, ADA, vec![bold, plain, first, second, own]).unwrap();
    edits(&host, BO, vec![BlockEdit::Join { block: 2, into: 1 }]).unwrap();
    let joined = block(&host, 1).unwrap();
    assert_eq!(joined.text, "bold a link");
    let link = Style::Link("https://example.com".into());
    assert_eq!(
        joined.marks,
        [marked(0, 4, Style::Strong), marked(7, 11, link)]
    );
    assert_eq!(texts_under(&host, Some(1)), ["own", "first", "second"]);
    assert_eq!(texts(&host), ["bold a link"]);
}

#[test]
fn what_stood_under_a_block_joined_into_the_title_stands_first_on_the_page() {
    let host = page_of(&["first", "second"]);
    let inside = under(3, Some(1), Kind::Paragraph, "inside");
    let join = BlockEdit::Join {
        block: 1,
        into: TITLE,
    };
    edits(&host, ADA, vec![inside, join]).unwrap();
    assert_eq!(block(&host, TITLE).unwrap().text, "Notesfirst");
    assert_eq!(texts(&host), ["inside", "second"]);
}

#[test]
fn a_block_is_never_joined_into_one_under_it() {
    let host = page_of(&["one"]);
    edits(&host, ADA, vec![under(2, Some(1), Kind::Paragraph, "two")]).unwrap();
    for into in [1, 2] {
        let looped = vec![BlockEdit::Join { block: 1, into }];
        let refused = host.refused(|| edits(&host, BO, looped));
        assert_eq!(refused.code, code::INVALID_INPUT);
    }
    let title = vec![BlockEdit::Join {
        block: TITLE,
        into: 1,
    }];
    let refused = host.refused(|| edits(&host, BO, title));
    assert_eq!(refused.code, code::INVALID_INPUT);
    assert_eq!(texts_under(&host, Some(1)), ["two"]);
}

fn toggle_and_its_paragraph() -> MockHost {
    let host = page_of(&["before"]);
    let toggle = under(5, None, Kind::Toggle { open: true }, "Plan");
    let inside = under(6, Some(5), Kind::Paragraph, "inside");
    edits(&host, ADA, vec![toggle, inside]).unwrap();
    host
}

fn removed_as_read_after(theirs: Vec<BlockEdit>) -> MockHost {
    let host = toggle_and_its_paragraph();
    let read = seq(&host);
    edits(&host, BO, theirs).unwrap();
    let removal = BlockEdit::RemoveAsRead {
        block: 5,
        seq: read,
    };
    edits(&host, ADA, vec![removal]).unwrap();
    host
}

#[test]
fn a_removal_leaves_what_someone_wrote_in_since_and_all_it_stands_in() {
    let wrote_in_it = vec![
        vec![typed(6, 6, 0, " new")],
        vec![typed(5, 4, 0, " B")],
        vec![under(7, Some(6), Kind::Paragraph, "")],
        vec![BlockEdit::Move {
            block: 1,
            parent: Some(5),
            after: Some(6),
        }],
    ];
    for theirs in wrote_in_it {
        let host = removed_as_read_after(theirs.clone());
        assert!(block(&host, 5).is_some(), "{theirs:?}");
        assert!(block(&host, 6).is_some(), "{theirs:?}");
        let newest = &runs(&host)[0];
        assert_eq!(newest.by, BO, "a removal that took nothing is no edit");
    }
}

#[test]
fn a_removal_goes_through_when_nobody_wrote_in_the_block_since() {
    let wrote_elsewhere = vec![
        vec![typed(1, 0, 0, "x")],
        vec![typed(6, 0, 2, "")],
        vec![BlockEdit::Move {
            block: 5,
            parent: None,
            after: Some(1),
        }],
        vec![BlockEdit::SetKind {
            block: 5,
            kind: Kind::Quote,
        }],
    ];
    for theirs in wrote_elsewhere {
        let host = removed_as_read_after(theirs.clone());
        assert!(block(&host, 5).is_none(), "{theirs:?}");
        assert!(block(&host, 6).is_none(), "{theirs:?}");
        let newest = &runs(&host)[0];
        assert_eq!(newest.by, ADA);
        let gone: Vec<BlockId> = newest.blocks.iter().map(|(block, ..)| *block).collect();
        assert_eq!(gone, [5, 6]);
    }
}

#[test]
fn a_removal_leaves_what_was_first_taken_out_of_it() {
    let host = toggle_and_its_paragraph();
    let read = seq(&host);
    edits(&host, BO, vec![typed(6, 6, 0, " new")]).unwrap();
    let taken_out = BlockEdit::Move {
        block: 6,
        parent: None,
        after: Some(5),
    };
    let removal = BlockEdit::RemoveAsRead {
        block: 5,
        seq: read,
    };
    edits(&host, ADA, vec![taken_out, removal]).unwrap();
    assert_eq!(texts(&host), ["inside new", "before"]);
    let newest = &runs(&host)[0];
    let gone: Vec<BlockId> = newest.blocks.iter().map(|(block, ..)| *block).collect();
    assert_eq!(gone, [6, 5]);
}

#[test]
fn a_removal_leaves_words_the_same_op_cut_or_joined_into_what_it_takes_away() {
    let removal = |block, seq| BlockEdit::RemoveAsRead { block, seq };
    let host = page_of(&["one two"]);
    let read = seq(&host);
    edits(&host, BO, vec![typed(1, 7, 0, " new")]).unwrap();
    edits(&host, ADA, vec![split(1, 4, 2), removal(2, read)]).unwrap();
    assert_eq!(texts(&host), ["one ", "two new"]);

    let host = page_of(&["one", " two"]);
    let read = seq(&host);
    edits(&host, BO, vec![typed(2, 4, 0, " new")]).unwrap();
    let join = BlockEdit::Join { block: 2, into: 1 };
    edits(&host, ADA, vec![join, removal(1, read)]).unwrap();
    assert_eq!(texts(&host), ["one two new"]);
}

#[test]
fn a_removal_counts_what_the_same_op_took_out_or_put_in_and_the_history_tells_what_went() {
    let removal = |block, seq| BlockEdit::RemoveAsRead { block, seq };
    let gone = |run: &Run| {
        let gone = (run.blocks.iter()).filter(|(block, ..)| [5, 6].contains(block));
        gone.map(|(block, ..)| *block).collect::<Vec<_>>()
    };
    for as_read in [false, true] {
        let host = toggle_and_its_paragraph();
        let read = seq(&host);
        edits(&host, BO, vec![typed(6, 6, 0, " new")]).unwrap();
        let first = match as_read {
            true => removal(6, seq(&host)),
            false => BlockEdit::Remove { block: 6 },
        };
        edits(&host, ADA, vec![first, removal(5, read)]).unwrap();
        assert_eq!(texts(&host), ["before"]);
        let newest = &runs(&host)[0];
        assert_eq!((newest.by, gone(newest)), (ADA, vec![6, 5]));
        assert!(
            newest
                .blocks
                .iter()
                .all(|(_, before, _)| *before != Before::New)
        );
    }

    let host = page_of(&["mine"]);
    let toggle = under(5, None, Kind::Toggle { open: true }, "Plan");
    edits(&host, ADA, vec![toggle]).unwrap();
    let read = seq(&host);
    edits(&host, BO, vec![typed(1, 4, 0, " new")]).unwrap();
    let put_in = BlockEdit::Move {
        block: 1,
        parent: Some(5),
        after: None,
    };
    edits(&host, ADA, vec![put_in, removal(5, read)]).unwrap();
    assert_eq!(texts_under(&host, Some(5)), ["mine new"]);
    let newest = &runs(&host)[0];
    let touched: Vec<BlockId> = newest.blocks.iter().map(|(block, ..)| *block).collect();
    assert_eq!((newest.by, touched), (ADA, vec![1]));
}

#[test]
fn a_block_removed_by_both_is_no_refusal() {
    let host = toggle_and_its_paragraph();
    let removal = BlockEdit::RemoveAsRead {
        block: 5,
        seq: seq(&host),
    };
    edits(&host, ADA, vec![removal.clone()]).unwrap();
    let before = runs(&host);
    assert_eq!(edits(&host, BO, vec![removal]).unwrap(), [0]);
    assert_eq!(runs(&host), before);
    assert_eq!(texts(&host), ["before"]);
}

#[test]
fn a_removal_names_a_seq_the_page_has_had_and_the_feed_still_tells() {
    let host = toggle_and_its_paragraph();
    let read = seq(&host);
    let removal = |seq| vec![BlockEdit::RemoveAsRead { block: 5, seq }];
    let refused = host.refused(|| edits(&host, ADA, removal(read + 1)));
    assert_eq!(refused.code, code::INVALID_INPUT);
    for height in [4, 400, 401] {
        let typing = Op::Edit {
            page: PAGE,
            tag: 0,
            edits: vec![paragraph(height, None, "later")],
        };
        Pages::execute(&host.exec(env(BO, height)), typing).unwrap();
    }
    let late = Op::Edit {
        page: PAGE,
        tag: 0,
        edits: removal(read),
    };
    let refused = host.refused(|| Pages::execute(&host.exec(env(ADA, 401)), late));
    assert_eq!(refused.code, code::STALE);
    assert!(block(&host, 5).is_some());
}

#[test]
fn a_value_that_stands_already_writes_no_revision_and_is_still_told() {
    let host = page_of(&[]);
    let to_do = under(1, None, Kind::Todo { indent: 0 }, "milk");
    edits(&host, ADA, vec![to_do]).unwrap();
    let ticked = BlockEdit::SetChecked {
        block: 1,
        checked: true,
    };
    let same_kind = BlockEdit::SetKind {
        block: 1,
        kind: Kind::Todo { indent: 0 },
    };
    assert_eq!(edits(&host, ADA, vec![ticked.clone()]).unwrap(), [1]);
    let read = seq(&host);
    let before = runs(&host);
    assert_eq!(edits(&host, BO, vec![ticked, same_kind]).unwrap(), [1, 1]);
    assert_eq!(block(&host, 1).unwrap().rev, 1);
    assert_eq!(runs(&host), before, "nothing changed");
    let since = Query::Since {
        page: PAGE,
        after: read,
        limit: None,
    };
    let Reply::Since(Since::Events { events, .. }) = ask(&host, since) else {
        panic!()
    };
    assert_eq!(events.len(), 1);
    assert_eq!((events[0].by, events[0].changes.len()), (BO, 2));
}

#[test]
fn a_page_its_maker_removes_twice_is_removed_once() {
    let host = page_of(&["one"]);
    send(&host, ADA, Op::RemovePage { page: PAGE }).unwrap();
    send(&host, ADA, Op::RemovePage { page: PAGE }).unwrap();
    let by_another = send(&host, BO, Op::RemovePage { page: PAGE }).unwrap_err();
    assert_eq!(by_another.code, code::NOT_FOUND);
}
