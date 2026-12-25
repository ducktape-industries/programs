//! pages' history natively over `program::MockHost`: runs open and close by block and author before
//! each edit lands, versions keep every block, cursors read back what changed, comments tell mentions.
use ::program::{Env, Error, MockHost, Program, QueryCtx};

use crate::state::{AUTHORS, BLOCK_RUNS, BLOCKS, SHAPES};
use crate::*;

const ADA: u64 = 1;
const BO: u64 = 2;
const PAGE: PageId = 7;

fn env(account: u64, height: u64) -> Env {
    Env {
        height,
        roles: MockHost::roles_with(notifications_contract::ROLE, attribution::PROGRAM),
        ..MockHost::env(PROGRAM).signed([account as u8; 32], Some(account))
    }
}

fn run(host: &MockHost, account: u64, height: u64, op: Op) -> Result<(), Error> {
    Pages::execute(&host.exec(env(account, height)), op)?;
    host.take_output();
    Ok(())
}

fn ask(host: &MockHost, query: Query) -> Reply {
    let ctx: QueryCtx = host.query(MockHost::env(PROGRAM));
    Pages::query(&ctx, query).unwrap()
}

fn paragraph(block: BlockId, text: &str) -> BlockEdit {
    BlockEdit::Insert {
        block,
        parent: None,
        after: None,
        kind: Kind::Paragraph,
        text: text.into(),
        marks: Vec::new(),
    }
}

fn child(block: BlockId, parent: BlockId, text: &str) -> BlockEdit {
    BlockEdit::Insert {
        block,
        parent: Some(parent),
        after: None,
        kind: Kind::Paragraph,
        text: text.into(),
        marks: Vec::new(),
    }
}

fn rev_of(host: &MockHost, block: BlockId) -> u64 {
    let Reply::Blocks(page) = ask(
        host,
        Query::Blocks {
            page: PAGE,
            list: PageRequest::every(),
        },
    ) else {
        panic!()
    };
    page.items
        .into_iter()
        .find(|row| row.id == block)
        .unwrap()
        .rev
}

fn typing(host: &MockHost, block: BlockId, insert: &str) -> BlockEdit {
    BlockEdit::EditText {
        block,
        rev: rev_of(host, block),
        edits: vec![Splice {
            at: 0,
            delete: 0,
            insert: insert.into(),
        }],
    }
}

fn edit(host: &MockHost, account: u64, height: u64, edits: Vec<BlockEdit>) -> Result<(), Error> {
    let op = Op::Edit {
        page: PAGE,
        tag: 0,
        edits,
    };
    run(host, account, height, op)
}

fn shared_page(host: &MockHost) {
    let made = Op::CreatePage {
        page: PAGE,
        place: Place::Shared,
        parent: None,
        title: "Notes".into(),
    };
    run(host, ADA, 1, made).unwrap();
}

fn runs(host: &MockHost) -> Vec<Run> {
    let Reply::Runs(page) = ask(
        host,
        Query::Runs {
            page: PAGE,
            list: PageRequest::first(100),
        },
    ) else {
        panic!()
    };
    page.items
}

fn shape(host: &MockHost, hash: Hash) -> Option<Shape> {
    let Reply::Shapes(page) = ask(
        host,
        Query::Shapes {
            hashes: vec![hash],
            list: PageRequest::first(20),
        },
    ) else {
        panic!()
    };
    page.items.into_iter().next().unwrap().shape
}

fn after_text(host: &MockHost, after: &After) -> Option<String> {
    match after {
        After::Shape(hash) => shape(host, *hash).map(|shape| shape.text),
        After::Open | After::Removed => None,
    }
}

fn before_text(host: &MockHost, before: &Before) -> Option<String> {
    match before {
        Before::Shape(hash) => shape(host, *hash).map(|shape| shape.text),
        Before::New => None,
    }
}

fn shape_count(host: &MockHost) -> usize {
    let ctx: QueryCtx = host.query(MockHost::env(PROGRAM));
    SHAPES.all(&ctx).unwrap().len()
}

#[test]
fn one_author_typing_in_one_block_is_one_open_run_that_keeps_no_middle_shape() {
    let host = MockHost::default();
    shared_page(&host);
    edit(&host, ADA, 2, vec![paragraph(11, "a")]).unwrap();
    for (height, letter) in [(3, "b"), (4, "c"), (5, "d")] {
        edit(&host, ADA, height, vec![typing(&host, 11, letter)]).unwrap();
    }
    let runs = runs(&host);
    assert_eq!(runs.len(), 1);
    let only = &runs[0];
    assert_eq!((only.by, only.from_seq, only.to_seq), (ADA, 1, 4));
    assert_eq!(only.state, RunState::Open);
    assert_eq!(only.blocks, vec![(11, Before::New, After::Open)]);
    assert_eq!(shape_count(&host), 0);
}

#[test]
fn moving_to_another_block_closes_the_run_with_its_after() {
    let host = MockHost::default();
    shared_page(&host);
    edit(&host, ADA, 2, vec![paragraph(11, "one")]).unwrap();
    edit(&host, ADA, 3, vec![paragraph(12, "two")]).unwrap();
    let first_two = runs(&host);
    assert_eq!(first_two.len(), 2);
    assert_eq!(first_two[1].state, RunState::Closed);
    let (block, before, after) = &first_two[1].blocks[0];
    assert_eq!((*block, before), (11, &Before::New));
    assert_eq!(after_text(&host, after), Some("one".to_owned()));
    assert_eq!(first_two[0].state, RunState::Open);
    edit(&host, ADA, 4, vec![typing(&host, 11, "x")]).unwrap();
    let all = runs(&host);
    assert_eq!(all.len(), 3);
    assert_eq!(
        after_text(&host, &all[1].blocks[0].2),
        Some("two".to_owned())
    );
    assert_eq!(
        before_text(&host, &all[0].blocks[0].1),
        Some("one".to_owned())
    );
}

#[test]
fn two_people_in_different_blocks_keep_one_run_each() {
    let host = MockHost::default();
    shared_page(&host);
    edit(&host, ADA, 2, vec![paragraph(11, "ada")]).unwrap();
    edit(&host, BO, 3, vec![paragraph(12, "bo")]).unwrap();
    for height in 4..10 {
        edit(&host, ADA, height, vec![typing(&host, 11, "a")]).unwrap();
        edit(&host, BO, height, vec![typing(&host, 12, "b")]).unwrap();
    }
    let runs = runs(&host);
    assert_eq!(runs.len(), 2);
    assert!(runs.iter().all(|run| run.state == RunState::Open));
}

#[test]
fn two_people_taking_turns_in_one_block_close_each_others_runs_before_their_edit() {
    let host = MockHost::default();
    shared_page(&host);
    edit(&host, ADA, 2, vec![paragraph(11, "ada")]).unwrap();
    edit(&host, BO, 3, vec![typing(&host, 11, "bo ")]).unwrap();
    edit(&host, ADA, 4, vec![typing(&host, 11, "ada ")]).unwrap();
    let runs = runs(&host);
    assert_eq!(runs.len(), 3);
    let ada_first = &runs[2];
    assert_eq!(ada_first.state, RunState::Closed);
    assert_eq!(
        after_text(&host, &ada_first.blocks[0].2),
        Some("ada".to_owned())
    );
    let bo = &runs[1];
    assert_eq!(bo.by, BO);
    assert_eq!(
        after_text(&host, &bo.blocks[0].2),
        Some("bo ada".to_owned())
    );
    assert_eq!(runs[0].state, RunState::Open);
}

#[test]
fn removing_a_block_with_children_puts_each_child_in_the_run_and_closes_them_removed() {
    let host = MockHost::default();
    shared_page(&host);
    let toggle = BlockEdit::Insert {
        block: 11,
        parent: None,
        after: None,
        kind: Kind::Toggle { open: true },
        text: "heading".into(),
        marks: Vec::new(),
    };
    edit(
        &host,
        ADA,
        2,
        vec![toggle, child(12, 11, "c1"), child(13, 11, "c2")],
    )
    .unwrap();
    edit(&host, BO, 3, vec![BlockEdit::Remove { block: 11 }]).unwrap();
    let freeze = Op::Freeze {
        page: PAGE,
        note: String::new(),
        marks: Vec::new(),
    };
    run(&host, BO, 4, freeze).unwrap();
    let runs = runs(&host);
    let removal = &runs[0];
    assert_eq!(removal.by, BO);
    let mut blocks: Vec<_> = removal.blocks.iter().map(|(block, ..)| *block).collect();
    blocks.sort();
    assert_eq!(blocks, vec![11, 12, 13]);
    assert!(
        removal
            .blocks
            .iter()
            .all(|(_, before, after)| matches!(before, Before::Shape(_))
                & (*after == After::Removed))
    );
    assert_eq!(runs[1].state, RunState::Closed);
}

#[test]
fn a_block_from_before_history_opens_its_first_run_with_its_shape() {
    let host = MockHost::default();
    shared_page(&host);
    let old = PageBlock {
        id: 11,
        parent: None,
        pos: vec![128],
        kind: Kind::Paragraph,
        text: "kept from before".into(),
        marks: Vec::new(),
        checked: false,
        rev: 0,
        by: ADA,
    };
    BLOCKS.put(&host.exec(env(ADA, 2)), &(PAGE, 11), &old);
    edit(&host, BO, 3, vec![typing(&host, 11, "!")]).unwrap();
    let runs = runs(&host);
    assert_eq!(
        before_text(&host, &runs[0].blocks[0].1),
        Some("kept from before".to_owned())
    );
}

fn changed(before: &Before, after: &After) -> bool {
    match (before, after) {
        (Before::Shape(was), After::Shape(is)) => was != is,
        other => panic!("not two shapes: {other:?}"),
    }
}

#[test]
fn a_mark_and_a_move_among_siblings_change_the_shape() {
    let host = MockHost::default();
    shared_page(&host);
    edit(
        &host,
        ADA,
        2,
        vec![paragraph(11, "bold"), paragraph(12, "two")],
    )
    .unwrap();
    let bold = BlockEdit::Mark {
        block: 11,
        rev: rev_of(&host, 11),
        start: 0,
        end: 4,
        style: Style::Strong,
        on: true,
    };
    edit(&host, BO, 3, vec![bold]).unwrap();
    let moved = BlockEdit::Move {
        block: 12,
        parent: None,
        after: Some(11),
    };
    edit(&host, ADA, 4, vec![moved]).unwrap();
    let freeze = Op::Freeze {
        page: PAGE,
        note: String::new(),
        marks: Vec::new(),
    };
    run(&host, ADA, 5, freeze).unwrap();
    let runs = runs(&host);
    assert_eq!(runs.len(), 3);
    let (moving, marking) = (&runs[0], &runs[1]);
    assert_eq!((moving.by, marking.by), (ADA, BO));
    let (_, before, after) = &marking.blocks[0];
    assert!(changed(before, after));
    let (_, before, after) = &moving.blocks[0];
    assert!(changed(before, after));
}

#[test]
fn a_refused_edit_leaves_the_history_as_it_was() {
    let host = MockHost::default();
    shared_page(&host);
    edit(&host, ADA, 2, vec![paragraph(11, "한글")]).unwrap();
    let inside = BlockEdit::EditText {
        block: 11,
        rev: 0,
        edits: vec![Splice {
            at: 1,
            delete: 0,
            insert: "x".into(),
        }],
    };
    host.refused(|| edit(&host, BO, 3, vec![inside]));
    assert_eq!(runs(&host)[0].state, RunState::Open);
}

#[test]
fn freeze_closes_every_open_run_keeps_every_block_and_shares_unchanged_shapes() {
    let host = MockHost::default();
    shared_page(&host);
    edit(&host, ADA, 2, vec![paragraph(11, "ada")]).unwrap();
    edit(&host, BO, 3, vec![paragraph(12, "bo")]).unwrap();
    let freeze = |n: &str| Op::Freeze {
        page: PAGE,
        note: n.into(),
        marks: Vec::new(),
    };
    run(&host, ADA, 4, freeze("v1")).unwrap();
    assert!(runs(&host).iter().all(|run| run.state == RunState::Closed));
    let kept = shape_count(&host);
    edit(&host, BO, 5, vec![typing(&host, 12, "!")]).unwrap();
    run(&host, BO, 6, freeze("v2")).unwrap();
    assert_eq!(shape_count(&host), kept + 1);
    let Reply::Versions(versions) = ask(
        &host,
        Query::Versions {
            page: PAGE,
            list: PageRequest::first(20),
        },
    ) else {
        panic!()
    };
    let numbers: Vec<_> = versions
        .items
        .iter()
        .map(|v| (v.n, v.seq, v.note.clone()))
        .collect();
    assert_eq!(numbers, vec![(2, 3, "v2".into()), (1, 2, "v1".into())]);
    let frozen = |n| {
        let Reply::Frozen(page) = ask(
            &host,
            Query::Frozen {
                page: PAGE,
                n,
                list: PageRequest::first(20),
            },
        ) else {
            panic!()
        };
        page.items
    };
    let (one, two) = (frozen(1), frozen(2));
    let blocks: Vec<_> = two.iter().map(|kept| kept.block).collect();
    assert_eq!(blocks, vec![TITLE, 11, 12]);
    assert_eq!(one[1], two[1]);
    assert_ne!(one[2], two[2]);
}

#[test]
fn runs_and_versions_outlive_the_feed() {
    let host = MockHost::default();
    shared_page(&host);
    edit(&host, ADA, 2, vec![paragraph(11, "ada")]).unwrap();
    let freeze = Op::Freeze {
        page: PAGE,
        note: "v1".into(),
        marks: Vec::new(),
    };
    run(&host, ADA, 3, freeze).unwrap();
    let late = 3 + KEPT_FOR_THE_FRAME_ANCHOR_WINDOW + 10;
    edit(&host, BO, late, vec![paragraph(12, "bo")]).unwrap();
    let Reply::Since(since) = ask(
        &host,
        Query::Since {
            page: PAGE,
            after: 0,
            limit: None,
        },
    ) else {
        panic!()
    };
    assert_eq!(since, Since::Behind { seq: 2 });
    assert_eq!(runs(&host).len(), 2);
}

#[test]
fn runs_page_with_a_limit_and_a_cursor() {
    let host = MockHost::default();
    shared_page(&host);
    for block in 11..16 {
        edit(&host, ADA, block, vec![paragraph(block, "x")]).unwrap();
    }
    let mut seen = Vec::new();
    let mut after = None;
    loop {
        let Reply::Runs(page) = ask(
            &host,
            Query::Runs {
                page: PAGE,
                list: PageRequest::resume(after, 2),
            },
        ) else {
            panic!()
        };
        assert!(page.items.len() <= 2);
        seen.extend(page.items.iter().map(|run| run.to_seq));
        match page.next {
            Some(next) => after = Some(next),
            None => break,
        }
    }
    assert_eq!(seen, vec![5, 4, 3, 2, 1]);
}

#[test]
fn a_cursor_reads_back_what_changed_since_and_moves_only_forward() {
    let host = MockHost::default();
    shared_page(&host);
    edit(&host, ADA, 2, vec![paragraph(11, "ada")]).unwrap();
    edit(&host, ADA, 3, vec![paragraph(12, "ada")]).unwrap();
    edit(&host, BO, 4, vec![paragraph(13, "bo")]).unwrap();
    let unseen = |host: &MockHost| {
        let Reply::Unseen(page) = ask(
            host,
            Query::Unseen {
                account: BO,
                page: PAGE,
                list: PageRequest::first(20),
            },
        ) else {
            panic!()
        };
        page.items.iter().map(|run| run.to_seq).collect::<Vec<_>>()
    };
    let behind = |host: &MockHost| {
        let Reply::Unread(page) = ask(
            host,
            Query::Behind {
                account: BO,
                place: Place::Shared,
                list: PageRequest::first(20),
            },
        ) else {
            panic!()
        };
        page.items
            .iter()
            .map(|unread| (unread.page.id, unread.seen))
            .collect::<Vec<_>>()
    };
    assert_eq!(unseen(&host), vec![3, 2, 1]);
    assert_eq!(behind(&host), vec![(PAGE, 0)]);
    run(&host, BO, 5, Op::Seen { page: PAGE, seq: 2 }).unwrap();
    assert_eq!(unseen(&host), vec![3]);
    run(&host, BO, 6, Op::Seen { page: PAGE, seq: 1 }).unwrap();
    assert_eq!(unseen(&host), vec![3]);
    run(&host, BO, 7, Op::Seen { page: PAGE, seq: 4 }).unwrap_err();
    run(&host, BO, 8, Op::Seen { page: PAGE, seq: 3 }).unwrap();
    assert_eq!(unseen(&host), Vec::<u64>::new());
    assert_eq!(behind(&host), Vec::new());
    edit(&host, ADA, 9, vec![typing(&host, 11, "!")]).unwrap();
    assert_eq!(unseen(&host), vec![4]);
}

fn mention(start: u32, end: u32, account: u64) -> Marked {
    Marked {
        start,
        end,
        style: Style::Mention(format!("<@{account}>")),
    }
}

fn told(host: &MockHost) -> Vec<(String, Vec<u64>)> {
    host.take_emissions()
        .into_iter()
        .filter(|message| message.target == attribution::PROGRAM)
        .map(|message| {
            let sent = abi::decode(&message.payload).unwrap();
            let notifications_contract::Op::ReportWorded { report: update, .. } = sent else {
                panic!()
            };
            let recipients = update.relations.iter().map(|r| r.recipient).collect();
            (
                format!("{}/{}", update.object.kind(), update.object.id()),
                recipients,
            )
        })
        .collect()
}

#[test]
fn a_freeze_note_tells_whom_it_mentions_and_a_home_page_freezes_only_for_its_account() {
    let host = MockHost::default();
    shared_page(&host);
    host.take_emissions();
    let freeze = Op::Freeze {
        page: PAGE,
        note: "@bo v1".into(),
        marks: vec![mention(0, 3, BO)],
    };
    run(&host, ADA, 2, freeze).unwrap();
    assert_eq!(told(&host), vec![("version/7.v1".to_owned(), vec![BO])]);
    let home = Op::CreatePage {
        page: 8,
        place: Place::Home(ADA),
        parent: None,
        title: "Mine".into(),
    };
    run(&host, ADA, 3, home).unwrap();
    let not_mine = Op::Freeze {
        page: 8,
        note: String::new(),
        marks: Vec::new(),
    };
    run(&host, BO, 4, not_mine).unwrap_err();
}

#[test]
fn the_view_hashes_a_block_as_the_program_kept_it() {
    let host = MockHost::default();
    shared_page(&host);
    edit(&host, ADA, 2, vec![paragraph(11, "same")]).unwrap();
    let freeze = Op::Freeze {
        page: PAGE,
        note: String::new(),
        marks: Vec::new(),
    };
    run(&host, ADA, 3, freeze).unwrap();
    let Reply::Frozen(page) = ask(
        &host,
        Query::Frozen {
            page: PAGE,
            n: 1,
            list: PageRequest::first(20),
        },
    ) else {
        panic!()
    };
    let Reply::Blocks(blocks) = ask(
        &host,
        Query::Blocks {
            page: PAGE,
            list: PageRequest::every(),
        },
    ) else {
        panic!()
    };
    for (kept, block) in page.items.iter().zip(&blocks.items) {
        assert_eq!(kept.hash, shape_hash(&Shape::of(block)));
    }
}

#[test]
fn a_mention_an_edit_adds_to_a_block_is_told_once_and_one_it_takes_out_is_withdrawn() {
    let host = MockHost::default();
    shared_page(&host);
    host.take_emissions();
    let mentioning = BlockEdit::Insert {
        block: 11,
        parent: None,
        after: None,
        kind: Kind::Paragraph,
        text: "@bo look".into(),
        marks: vec![mention(0, 3, BO)],
    };
    edit(&host, ADA, 2, vec![mentioning, paragraph(12, "two")]).unwrap();
    assert_eq!(told(&host), vec![("block/7.11".to_owned(), vec![BO])]);
    edit(&host, BO, 3, vec![typing(&host, 11, "so ")]).unwrap();
    let moved = BlockEdit::Move {
        block: 11,
        parent: None,
        after: Some(12),
    };
    edit(&host, ADA, 4, vec![moved]).unwrap();
    let self_mention = BlockEdit::Mark {
        block: 12,
        rev: rev_of(&host, 12),
        start: 0,
        end: 3,
        style: Style::Mention(format!("<@{ADA}>")),
        on: true,
    };
    edit(&host, ADA, 5, vec![self_mention]).unwrap();
    assert_eq!(told(&host), Vec::new());
    let cut = BlockEdit::EditText {
        block: 11,
        rev: rev_of(&host, 11),
        edits: vec![Splice {
            at: 4,
            delete: 1,
            insert: String::new(),
        }],
    };
    edit(&host, BO, 6, vec![cut]).unwrap();
    assert_eq!(told(&host), vec![("block/7.11".to_owned(), Vec::new())]);
}

#[test]
fn the_blocks_being_edited_name_whose_open_run_holds_each() {
    let host = MockHost::default();
    shared_page(&host);
    edit(&host, ADA, 2, vec![paragraph(11, "a"), paragraph(12, "b")]).unwrap();
    let editing = |host: &MockHost| {
        let Reply::Editing(page) = ask(
            host,
            Query::Editing {
                page: PAGE,
                list: PageRequest::first(20),
            },
        ) else {
            panic!()
        };
        page.items
            .iter()
            .filter(|editor| editor.block != TITLE)
            .map(|editor| (editor.block, editor.by))
            .collect::<Vec<_>>()
    };
    assert_eq!(editing(&host), vec![(11, ADA), (12, ADA)]);
    edit(&host, BO, 3, vec![typing(&host, 12, "x")]).unwrap();
    assert_eq!(editing(&host), vec![(12, BO)]);
    let asked = Query::EditingOf {
        page: PAGE,
        blocks: vec![12, 11],
        list: PageRequest::first(20),
    };
    let Reply::Editing(of) = ask(&host, asked) else {
        panic!()
    };
    let of: Vec<_> = of
        .items
        .iter()
        .map(|editor| (editor.block, editor.by))
        .collect();
    assert_eq!(of, vec![(12, BO)], "of the blocks asked, the one held open");
    let freeze = Op::Freeze {
        page: PAGE,
        note: String::new(),
        marks: Vec::new(),
    };
    run(&host, ADA, 4, freeze).unwrap();
    assert_eq!(editing(&host), Vec::new());
}

fn block_runs(host: &MockHost, page: PageId, block: BlockId) -> Vec<BlockRun> {
    let list = PageRequest::first(100);
    let Reply::BlockRuns(answered) = ask(host, Query::BlockRuns { page, block, list }) else {
        panic!()
    };
    answered.items
}

fn authors(host: &MockHost, page: PageId) -> Vec<(BlockId, u64, u64, u64)> {
    let list = PageRequest::first(100);
    let Reply::Authors(answered) = ask(host, Query::Authors { page, list }) else {
        panic!()
    };
    (answered.items.into_iter())
        .map(|author| (author.block, author.by, author.to_seq, author.run))
        .collect()
}

fn runs_of_block(host: &MockHost, block: BlockId) -> Vec<(u64, u64, u64, u64, RunState)> {
    (block_runs(host, PAGE, block).into_iter())
        .map(|run| (run.run, run.by, run.from_seq, run.to_seq, run.state))
        .collect()
}

fn two_authors_on_two_pages(host: &MockHost) {
    shared_page(host);
    let more = Op::CreatePage {
        page: PAGE + 1,
        place: Place::Shared,
        parent: None,
        title: "More".into(),
    };
    run(host, BO, 1, more).unwrap();
    edit(host, ADA, 2, vec![paragraph(11, "a"), paragraph(12, "b")]).unwrap();
    edit(host, ADA, 3, vec![typing(host, 12, "x")]).unwrap();
    edit(host, BO, 4, vec![typing(host, 11, "y")]).unwrap();
    let on_more = Op::Edit {
        page: PAGE + 1,
        tag: 0,
        edits: vec![paragraph(21, "c")],
    };
    run(host, BO, 5, on_more).unwrap();
}

fn index_history(host: &MockHost, after: Option<Vec<u8>>, limit: u64) -> Option<Vec<u8>> {
    let op = Op::IndexHistory {
        list: PageRequest::resume(after, limit),
    };
    Pages::execute(&host.exec(env(BO, 60)), op).unwrap();
    abi::decode(&host.take_output()).unwrap()
}

fn index_every_run(host: &MockHost, limit: u64) -> usize {
    let mut calls = 1;
    let mut after = index_history(host, None, limit);
    while after.is_some() {
        after = index_history(host, after, limit);
        calls += 1;
    }
    calls
}

fn forget_block_history(host: &MockHost) {
    let ctx = host.exec(env(ADA, 50));
    for (key, _) in BLOCK_RUNS.all(&ctx).unwrap() {
        BLOCK_RUNS.remove(&ctx, &key);
    }
    for (key, _) in AUTHORS.all(&ctx).unwrap() {
        AUTHORS.remove(&ctx, &key);
    }
}

#[test]
fn each_block_names_its_runs_and_who_edited_it_with_the_seq_of_their_last_edit() {
    let host = MockHost::default();
    two_authors_on_two_pages(&host);
    assert_eq!(
        authors(&host, PAGE),
        vec![(11, ADA, 1, 1), (11, BO, 3, 2), (12, ADA, 2, 1)]
    );
    assert_eq!(authors(&host, PAGE + 1), vec![(21, BO, 1, 1)]);
    assert_eq!(
        runs_of_block(&host, 11),
        vec![
            (2, BO, 3, 3, RunState::Open),
            (1, ADA, 1, 1, RunState::Closed)
        ]
    );
    assert_eq!(
        runs_of_block(&host, 12),
        vec![(1, ADA, 1, 2, RunState::Closed)]
    );
    let on_11 = block_runs(&host, PAGE, 11);
    assert_eq!(on_11[0].after, After::Open);
    assert_eq!(before_text(&host, &on_11[0].before).as_deref(), Some("a"));
    assert_eq!(on_11[1].before, Before::New);
    assert_eq!(after_text(&host, &on_11[1].after).as_deref(), Some("a"));
    let on_12 = block_runs(&host, PAGE, 12);
    assert_eq!(after_text(&host, &on_12[0].after).as_deref(), Some("xb"));
}

#[test]
fn a_block_s_runs_and_authors_page_with_a_limit_and_a_cursor() {
    let host = MockHost::default();
    two_authors_on_two_pages(&host);
    let first = PageRequest::first(1);
    let Reply::BlockRuns(page_one) = ask(
        &host,
        Query::BlockRuns {
            page: PAGE,
            block: 11,
            list: first.clone(),
        },
    ) else {
        panic!()
    };
    assert_eq!(
        page_one.items.iter().map(|run| run.run).collect::<Vec<_>>(),
        [2]
    );
    let Reply::BlockRuns(page_two) = ask(
        &host,
        Query::BlockRuns {
            page: PAGE,
            block: 11,
            list: PageRequest::resume(page_one.next, 1),
        },
    ) else {
        panic!()
    };
    assert_eq!(
        page_two.items.iter().map(|run| run.run).collect::<Vec<_>>(),
        [1]
    );
    assert!(page_two.next.is_none());
    let Reply::Authors(authors_one) = ask(
        &host,
        Query::Authors {
            page: PAGE,
            list: first,
        },
    ) else {
        panic!()
    };
    assert_eq!(authors_one.items.len(), 1);
    assert!(authors_one.next.is_some());
}

#[test]
fn index_history_walks_every_pages_runs_a_call_at_a_time_from_what_the_runs_say() {
    let host = MockHost::default();
    two_authors_on_two_pages(&host);
    forget_block_history(&host);
    assert!(authors(&host, PAGE).is_empty());
    assert_eq!(index_every_run(&host, 1), 3);
    assert_eq!(
        authors(&host, PAGE),
        vec![(11, ADA, 2, 1), (11, BO, 3, 2), (12, ADA, 2, 1)]
    );
    assert_eq!(authors(&host, PAGE + 1), vec![(21, BO, 1, 1)]);
    assert_eq!(
        runs_of_block(&host, 11),
        vec![
            (2, BO, 3, 3, RunState::Open),
            (1, ADA, 1, 2, RunState::Closed)
        ]
    );
    assert_eq!(index_every_run(&host, 20), 1);
    assert_eq!(
        authors(&host, PAGE),
        vec![(11, ADA, 2, 1), (11, BO, 3, 2), (12, ADA, 2, 1)]
    );
}

#[test]
fn index_history_leaves_what_edits_noted_as_they_wrote_it() {
    let host = MockHost::default();
    two_authors_on_two_pages(&host);
    let noted = (authors(&host, PAGE), runs_of_block(&host, 11));
    assert_eq!(index_every_run(&host, 2), 2);
    assert_eq!((authors(&host, PAGE), runs_of_block(&host, 11)), noted);
}

#[test]
fn a_cursor_answers_the_seq_an_account_read_through() {
    let host = MockHost::default();
    two_authors_on_two_pages(&host);
    let cursor = |host: &MockHost| {
        let Reply::Cursor(seq) = ask(
            host,
            Query::Cursor {
                account: BO,
                page: PAGE,
            },
        ) else {
            panic!()
        };
        seq
    };
    assert_eq!(cursor(&host), 0);
    run(&host, BO, 6, Op::Seen { page: PAGE, seq: 2 }).unwrap();
    assert_eq!(cursor(&host), 2);
}

#[test]
fn a_blocks_runs_come_with_its_latest_change_first_so_a_reader_stops_at_its_cursor() {
    let host = MockHost::default();
    shared_page(&host);
    edit(&host, ADA, 2, vec![paragraph(11, "a")]).unwrap();
    for (height, who) in [(3, BO), (4, ADA), (5, BO), (6, ADA)] {
        edit(&host, who, height, vec![typing(&host, 11, "x")]).unwrap();
    }
    let seqs: Vec<u64> = (block_runs(&host, PAGE, 11).iter())
        .map(|run| run.to_seq)
        .collect();
    assert_eq!(seqs, [5, 4, 3, 2, 1]);
}

fn edits_told(host: &MockHost) -> Vec<(u64, Option<String>)> {
    let relayed = host.take_emissions().into_iter().filter_map(|message| {
        let to_conversations = message.target == conversations::PROGRAM;
        let op = to_conversations.then(|| abi::decode::<conversations::Op>(&message.payload));
        match op?.unwrap() {
            conversations::Op::Relay {
                author: ::program::Principal::Account(by),
                write: conversations::Carried::Notify { notice, .. },
                ..
            } => Some((by, notice.link)),
            _ => None,
        }
    });
    relayed.collect()
}

fn run_link(run: u64) -> Option<String> {
    ducklink::path(PROGRAM, &[&PAGE.to_string(), "run", &run.to_string()])
}

#[test]
fn an_edit_entry_is_told_once_each_time_the_pages_editor_changes() {
    let host = MockHost::default();
    shared_page(&host);
    host.take_emissions();
    edit(&host, ADA, 2, vec![paragraph(11, "one")]).unwrap();
    edit(&host, ADA, 3, vec![typing(&host, 11, "a")]).unwrap();
    edit(&host, ADA, 4, vec![paragraph(12, "two")]).unwrap();
    edit(&host, BO, 5, vec![typing(&host, 12, "b")]).unwrap();
    edit(&host, BO, 6, vec![typing(&host, 12, "b")]).unwrap();
    edit(&host, ADA, 7, vec![typing(&host, 11, "a")]).unwrap();
    assert_eq!(runs(&host).len(), 4);
    assert_eq!(
        edits_told(&host),
        vec![(ADA, run_link(1)), (BO, run_link(3)), (ADA, run_link(4))]
    );
}

#[test]
fn a_run_link_is_named_by_its_page() {
    let host = MockHost::default();
    shared_page(&host);
    let ctx: QueryCtx = host.query(MockHost::env(PROGRAM));
    let path = [PAGE.to_string(), "run".into(), "3".into()];
    assert_eq!(
        crate::rules::link_label(&ctx, &path).unwrap(),
        Some("Notes".to_owned())
    );
}

fn lines(blocks: std::ops::Range<BlockId>) -> Vec<BlockEdit> {
    blocks.map(|block| paragraph(block, "a line")).collect()
}

fn heads_of_one_run_over(blocks: u64) -> PageRows<RunHead> {
    let host = MockHost::default();
    shared_page(&host);
    edit(&host, ADA, 2, lines(100..100 + blocks)).unwrap();
    let list = PageRequest::first(20);
    let Reply::RunHeads(heads) = ask(&host, Query::RunHeads { page: PAGE, list }) else {
        panic!()
    };
    heads
}

#[test]
fn a_run_is_listed_at_the_same_size_however_many_blocks_it_holds() {
    let (short, long) = (heads_of_one_run_over(10), heads_of_one_run_over(300));
    let blocks = |heads: &PageRows<RunHead>| heads.items[0].blocks;
    assert_eq!((blocks(&short), blocks(&long)), (10, 300));
    assert_eq!(long.items[0].first, Some(100));
    assert_eq!(abi::encode(&short).len(), abi::encode(&long).len());
}

#[test]
fn a_runs_blocks_are_read_a_few_at_a_time_in_the_order_it_edited_them() {
    let host = MockHost::default();
    shared_page(&host);
    edit(&host, ADA, 2, lines(100..117)).unwrap();
    edit(&host, BO, 3, vec![typing(&host, 108, "bo ")]).unwrap();
    let blocks_of = |run: u64, after: Option<Vec<u8>>| {
        let list = PageRequest::resume(after, 5);
        let page = PAGE;
        match ask(&host, Query::RunBlocks { page, run, list }) {
            Reply::RunBlocks(blocks) => blocks,
            _ => panic!(),
        }
    };
    for run in runs(&host) {
        let (mut read, mut after) = (Vec::new(), None);
        loop {
            let some = blocks_of(run.run, after);
            assert!(some.items.len() <= 5);
            let blocks = some.items.into_iter();
            read.extend(blocks.map(|it| (it.block, it.before, it.after)));
            after = some.next;
            if after.is_none() {
                break;
            }
        }
        assert_eq!(read, run.blocks);
    }
    assert_eq!(blocks_of(99, None).items, Vec::new(), "a run it has not");
}

fn changed_since(host: &MockHost, n: u64, limit: u64) -> Vec<(BlockId, u64)> {
    let (mut read, mut after) = (Vec::new(), None);
    loop {
        let list = PageRequest::resume(after, limit);
        let Reply::Changed(some) = ask(
            host,
            Query::ChangedSince {
                page: PAGE,
                n,
                list,
            },
        ) else {
            panic!()
        };
        read.extend(some.items.iter().map(|it| (it.block, it.by)));
        after = some.next;
        if after.is_none() {
            return read;
        }
    }
}

#[test]
fn a_page_says_which_blocks_stand_otherwise_than_a_version_and_who_edited_each_last() {
    let host = MockHost::default();
    shared_page(&host);
    edit(&host, ADA, 2, lines(100..106)).unwrap();
    edit(&host, BO, 3, vec![typing(&host, 101, "bo ")]).unwrap();
    let freeze = Op::Freeze {
        page: PAGE,
        note: String::new(),
        marks: Vec::new(),
    };
    run(&host, ADA, 4, freeze).unwrap();
    assert_eq!(changed_since(&host, 1, 20), Vec::new(), "nothing since");

    edit(&host, ADA, 5, vec![typing(&host, 101, "ada ")]).unwrap();
    edit(&host, ADA, 6, vec![typing(&host, 102, "ada ")]).unwrap();
    edit(&host, BO, 7, vec![typing(&host, 102, "bo ")]).unwrap();
    edit(&host, BO, 8, lines(110..111)).unwrap();
    edit(&host, BO, 9, vec![typing(&host, 103, "bo ")]).unwrap();
    let back = BlockEdit::EditText {
        block: 103,
        rev: rev_of(&host, 103),
        edits: vec![Splice {
            at: 0,
            delete: 3,
            insert: String::new(),
        }],
    };
    edit(&host, BO, 10, vec![back]).unwrap();
    edit(&host, ADA, 11, vec![BlockEdit::Remove { block: 104 }]).unwrap();
    let since = vec![(110, BO), (102, BO), (101, ADA)];
    for limit in [1, 2, 3, 20] {
        assert_eq!(changed_since(&host, 1, limit), since, "{limit} at a time");
    }

    let list = PageRequest::first(20);
    let no_version = Query::ChangedSince {
        page: PAGE,
        n: 2,
        list,
    };
    let refused = Pages::query(&host.query(MockHost::env(PROGRAM)), no_version);
    assert_eq!(refused.unwrap_err().code, ::program::code::NOT_FOUND);
}

#[test]
fn what_changed_since_a_version_is_read_of_the_blocks_that_were_edited_and_no_others() {
    let read_to_say_so = |blocks: u64| {
        let host = MockHost::default();
        shared_page(&host);
        edit(&host, ADA, 2, lines(100..100 + blocks)).unwrap();
        for block in 100..100 + blocks {
            edit(&host, BO, 3, vec![typing(&host, block, "bo ")]).unwrap();
        }
        let freeze = Op::Freeze {
            page: PAGE,
            note: String::new(),
            marks: Vec::new(),
        };
        run(&host, ADA, 4, freeze).unwrap();
        edit(&host, ADA, 5, vec![typing(&host, 101, "ada ")]).unwrap();
        host.borrow_mut().work = ::program::Work::default();
        assert_eq!(changed_since(&host, 1, 1_000), vec![(101, ADA)]);
        let work = host.borrow().work;
        work.gets + work.scanned
    };
    assert_eq!(read_to_say_so(10), read_to_say_so(300));
}
