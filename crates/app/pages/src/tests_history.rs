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
    let old = Block {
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
        .map(|message| {
            assert_eq!(message.target, attribution::PROGRAM);
            let attribution::Op::Attribute(update) = abi::decode(&message.payload).unwrap() else {
                panic!()
            };
            let recipients = update.relations.iter().map(|r| r.recipient).collect();
            (
                format!("{}/{}", update.object.kind, update.object.id),
                recipients,
            )
        })
        .collect()
}

#[test]
fn a_comment_threads_on_its_block_and_tells_attribution_whom_its_notes_mention() {
    let host = MockHost::default();
    shared_page(&host);
    edit(
        &host,
        ADA,
        2,
        vec![paragraph(11, "ada"), paragraph(12, "two")],
    )
    .unwrap();
    host.take_emissions();
    let comment = Op::Comment {
        page: PAGE,
        block: 11,
        text: "@bo look".into(),
        marks: vec![mention(0, 3, BO)],
    };
    run(&host, ADA, 3, comment).unwrap();
    assert_eq!(told(&host), vec![("note/7.1.0".to_owned(), vec![BO])]);
    let reply = Op::Reply {
        page: PAGE,
        thread: 1,
        text: "@ada done".into(),
        marks: vec![mention(0, 4, ADA), mention(5, 9, BO)],
    };
    run(&host, BO, 4, reply).unwrap();
    assert_eq!(told(&host), vec![("note/7.1.1".to_owned(), vec![ADA])]);
    let other = Op::Comment {
        page: PAGE,
        block: 12,
        text: "plain".into(),
        marks: Vec::new(),
    };
    run(&host, BO, 5, other).unwrap();
    assert_eq!(told(&host), vec![("note/7.2.0".to_owned(), vec![ADA])]);
    let own = Op::Reply {
        page: PAGE,
        thread: 2,
        text: "noted".into(),
        marks: Vec::new(),
    };
    run(&host, ADA, 6, own).unwrap();
    assert_eq!(told(&host), vec![("note/7.2.1".to_owned(), vec![BO])]);
    let to_self = Op::Reply {
        page: PAGE,
        thread: 2,
        text: "@bo again".into(),
        marks: vec![mention(0, 3, BO)],
    };
    run(&host, BO, 7, to_self).unwrap();
    assert_eq!(told(&host), vec![("note/7.2.2".to_owned(), vec![ADA])]);
    let threads = |block| {
        let Reply::Threads(page) = ask(
            &host,
            Query::Threads {
                page: PAGE,
                block,
                list: PageRequest::first(20),
            },
        ) else {
            panic!()
        };
        page.items
            .iter()
            .map(|t| {
                (
                    t.thread.thread,
                    t.thread.block,
                    t.thread.notes,
                    t.opening.text.clone(),
                )
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(
        threads(None),
        vec![
            (2, 12, 3, "plain".to_owned()),
            (1, 11, 2, "@bo look".to_owned())
        ]
    );
    assert_eq!(threads(Some(11)), vec![(1, 11, 2, "@bo look".to_owned())]);
    let Reply::Notes(notes) = ask(
        &host,
        Query::Notes {
            page: PAGE,
            thread: 1,
            list: PageRequest::first(20),
        },
    ) else {
        panic!()
    };
    let said: Vec<_> = notes.items.iter().map(|note| (note.n, note.by)).collect();
    assert_eq!(said, vec![(0, ADA), (1, BO)]);
    let missing = Op::Comment {
        page: PAGE,
        block: 99,
        text: "x".into(),
        marks: Vec::new(),
    };
    run(&host, ADA, 9, missing).unwrap_err();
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
fn a_comment_on_a_block_with_a_discussion_joins_it() {
    let host = MockHost::default();
    shared_page(&host);
    edit(&host, ADA, 2, vec![paragraph(11, "ada")]).unwrap();
    let comment = |text: &str, marks: Vec<Marked>| Op::Comment {
        page: PAGE,
        block: 11,
        text: text.into(),
        marks,
    };
    run(&host, ADA, 3, comment("first", Vec::new())).unwrap();
    host.take_emissions();
    let again = comment("@ada again", vec![mention(0, 4, ADA)]);
    run(&host, BO, 5, again).unwrap();
    assert_eq!(told(&host), vec![("note/7.1.1".to_owned(), vec![ADA])]);
    let Reply::Threads(page) = ask(
        &host,
        Query::Threads {
            page: PAGE,
            block: Some(11),
            list: PageRequest::first(20),
        },
    ) else {
        panic!()
    };
    let threads: Vec<_> = page
        .items
        .iter()
        .map(|t| (t.thread.thread, t.thread.notes))
        .collect();
    assert_eq!(threads, vec![(1, 2)]);
}

#[test]
fn resolve_keeps_tag_6_and_the_ops_after_it_keep_their_tags() {
    let resolving = abi::encode(&Op::Resolve {
        page: PAGE,
        thread: 1,
        resolved: true,
    });
    assert_eq!(resolving[0], 6);
    let removing = abi::encode(&Op::RemovePage { page: PAGE });
    assert_eq!(removing[0], 7);
    let moving = abi::encode(&Op::MoveThreads {
        list: PageRequest::first(1),
    });
    assert_eq!(moving[0], 11);
}

fn resolved_threads(host: &MockHost) -> Vec<u64> {
    let Reply::Threads(page) = ask(
        host,
        Query::Threads {
            page: PAGE,
            block: None,
            list: PageRequest::first(20),
        },
    ) else {
        panic!()
    };
    (page.items.iter())
        .filter(|t| t.resolved)
        .map(|t| t.thread.thread)
        .collect()
}

#[test]
fn a_resolved_thread_opens_again_on_resolve_false_or_on_a_new_note() {
    let host = MockHost::default();
    shared_page(&host);
    edit(&host, ADA, 2, vec![paragraph(11, "a")]).unwrap();
    let comment = Op::Comment {
        page: PAGE,
        block: 11,
        text: "look".into(),
        marks: Vec::new(),
    };
    run(&host, ADA, 3, comment.clone()).unwrap();
    let resolve = |resolved| Op::Resolve {
        page: PAGE,
        thread: 1,
        resolved,
    };
    run(&host, BO, 4, resolve(true)).unwrap();
    assert_eq!(resolved_threads(&host), [1]);
    run(&host, BO, 5, resolve(false)).unwrap();
    assert_eq!(resolved_threads(&host), Vec::<u64>::new());
    run(&host, BO, 6, resolve(true)).unwrap();
    run(&host, ADA, 7, comment).unwrap();
    assert_eq!(resolved_threads(&host), Vec::<u64>::new());
    let missing = Op::Resolve {
        page: PAGE,
        thread: 9,
        resolved: true,
    };
    assert!(run(&host, BO, 8, missing).is_err());
}

fn kept_before_threads_lost_resolve(host: &MockHost) {
    let ctx = host.exec(env(ADA, 20));
    let moved = state::THREADS.range(&ctx, &PageRequest::every()).unwrap();
    for (key, row) in moved.items {
        let kept = state::ResolvableThread {
            thread: row.thread,
            block: row.block,
            by: row.by,
            height: row.height,
            resolved: row.thread == 1,
            notes: row.notes,
        };
        state::RESOLVABLE_THREADS.put(&ctx, &key, &kept);
        state::THREADS.remove(&ctx, &key);
    }
}

fn move_threads(host: &MockHost, after: Option<Vec<u8>>) -> Option<Vec<u8>> {
    let op = Op::MoveThreads {
        list: PageRequest::resume(after, 1),
    };
    Pages::execute(&host.exec(env(BO, 30)), op).unwrap();
    abi::decode(&host.take_output()).unwrap()
}

fn listed_threads(host: &MockHost) -> Vec<(u64, BlockId, u64)> {
    let Reply::Threads(page) = ask(
        host,
        Query::Threads {
            page: PAGE,
            block: None,
            list: PageRequest::first(20),
        },
    ) else {
        panic!()
    };
    (page.items.iter())
        .map(|t| (t.thread.thread, t.thread.block, t.thread.notes))
        .collect()
}

#[test]
fn move_threads_keeps_every_kept_thread_and_comments_wait_until_their_page_moved() {
    let host = MockHost::default();
    shared_page(&host);
    let blocks = vec![paragraph(11, "a"), paragraph(12, "b"), paragraph(13, "c")];
    edit(&host, ADA, 2, blocks).unwrap();
    let comment = |block: BlockId| Op::Comment {
        page: PAGE,
        block,
        text: "look".into(),
        marks: Vec::new(),
    };
    run(&host, ADA, 3, comment(11)).unwrap();
    run(&host, BO, 4, comment(12)).unwrap();
    kept_before_threads_lost_resolve(&host);
    assert_eq!(listed_threads(&host), []);
    let refused = run(&host, BO, 21, comment(13)).unwrap_err();
    assert_eq!(refused.code, ::program::code::WRONG_STATE);
    let reply = Op::Reply {
        page: PAGE,
        thread: 1,
        text: "too".into(),
        marks: Vec::new(),
    };
    run(&host, BO, 21, reply.clone()).unwrap_err();
    let mut calls = 1;
    let mut after = move_threads(&host, None);
    while after.is_some() {
        after = move_threads(&host, after);
        calls += 1;
    }
    assert!(calls <= 3);
    assert_eq!(listed_threads(&host), [(2, 12, 1), (1, 11, 1)]);
    assert_eq!(resolved_threads(&host), [1]);
    let left = state::RESOLVABLE_THREADS.range(&host.exec(env(BO, 31)), &PageRequest::every());
    assert!(left.unwrap().items.is_empty());
    run(&host, BO, 32, reply).unwrap();
    assert_eq!(resolved_threads(&host), Vec::<u64>::new());
    run(&host, BO, 33, comment(13)).unwrap();
    assert_eq!(listed_threads(&host), [(3, 13, 1), (2, 12, 1), (1, 11, 2)]);
    assert_eq!(move_threads(&host, None), None);
}

fn timed(account: u64, height: u64, time: u64) -> Env {
    Env {
        time,
        ..env(account, height)
    }
}

fn listed_notes(host: &MockHost, thread: u64) -> Vec<(u64, Option<u64>)> {
    let Reply::Notes(page) = ask(
        host,
        Query::Notes {
            page: PAGE,
            thread,
            list: PageRequest::first(20),
        },
    ) else {
        panic!()
    };
    (page.items.iter())
        .map(|note| (note.n, note.time))
        .collect()
}

fn kept_before_notes_kept_their_time(host: &MockHost) {
    let ctx = host.exec(env(ADA, 40));
    let moved = state::NOTES.range(&ctx, &PageRequest::every()).unwrap();
    for (key, note) in moved.items {
        let kept = state::KeptNote {
            n: note.n,
            by: note.by,
            height: note.height,
            text: note.text,
            marks: note.marks,
        };
        state::KEPT_NOTES.put(&ctx, &key, &kept);
        state::NOTES.remove(&ctx, &key);
    }
}

fn reads_wait_for_the_move(host: &MockHost) {
    let ctx: QueryCtx = host.query(MockHost::env(PROGRAM));
    let threads = Query::Threads {
        page: PAGE,
        block: None,
        list: PageRequest::first(20),
    };
    let notes = Query::Notes {
        page: PAGE,
        thread: 1,
        list: PageRequest::first(20),
    };
    for read in [threads, notes] {
        match Pages::query(&ctx, read) {
            Err(refused) => assert_eq!(refused.code, ::program::code::WRONG_STATE),
            Ok(_) => panic!("a read before the move"),
        }
    }
}

fn move_notes(host: &MockHost, after: Option<Vec<u8>>) -> Option<Vec<u8>> {
    let op = Op::MoveNotes {
        list: PageRequest::resume(after, 1),
    };
    Pages::execute(&host.exec(env(BO, 50)), op).unwrap();
    abi::decode(&host.take_output()).unwrap()
}

#[test]
fn a_note_keeps_its_blocks_time_and_a_note_kept_before_moves_without_one() {
    let host = MockHost::default();
    shared_page(&host);
    edit(&host, ADA, 2, vec![paragraph(11, "a")]).unwrap();
    let comment = Op::Comment {
        page: PAGE,
        block: 11,
        text: "look".into(),
        marks: Vec::new(),
    };
    Pages::execute(&host.exec(timed(ADA, 3, 3_000)), comment.clone()).unwrap();
    host.take_output();
    let reply = Op::Reply {
        page: PAGE,
        thread: 1,
        text: "too".into(),
        marks: Vec::new(),
    };
    Pages::execute(&host.exec(timed(BO, 4, 4_000)), reply.clone()).unwrap();
    host.take_output();
    assert_eq!(listed_notes(&host, 1), [(0, Some(3_000)), (1, Some(4_000))]);
    kept_before_notes_kept_their_time(&host);
    reads_wait_for_the_move(&host);
    let refused = run(&host, BO, 41, comment).unwrap_err();
    assert_eq!(refused.code, ::program::code::WRONG_STATE);
    run(&host, BO, 41, reply.clone()).unwrap_err();
    let mut after = move_notes(&host, None);
    assert!(after.is_some());
    reads_wait_for_the_move(&host);
    while after.is_some() {
        after = move_notes(&host, after);
    }
    assert_eq!(listed_notes(&host, 1), [(0, None), (1, None)]);
    let left = state::KEPT_NOTES.range(&host.exec(env(BO, 51)), &PageRequest::every());
    assert!(left.unwrap().items.is_empty());
    Pages::execute(&host.exec(timed(BO, 52, 52_000)), reply).unwrap();
    host.take_output();
    assert_eq!(
        listed_notes(&host, 1),
        [(0, None), (1, None), (2, Some(52_000))]
    );
    assert_eq!(move_notes(&host, None), None);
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

#[test]
fn removing_a_block_forgets_who_wrote_it_and_under_it_and_keeps_their_runs() {
    let host = MockHost::default();
    two_authors_on_two_pages(&host);
    edit(&host, ADA, 6, vec![child(13, 12, "c")]).unwrap();
    edit(&host, BO, 7, vec![BlockEdit::Remove { block: 12 }]).unwrap();
    let left = vec![(11, ADA, 1, 1), (11, BO, 3, 2)];
    assert_eq!(authors(&host, PAGE), left);
    assert!(!runs_of_block(&host, 12).is_empty());
    assert!(!runs_of_block(&host, 13).is_empty());
    forget_block_history(&host);
    index_every_run(&host, 20);
    assert_eq!(authors(&host, PAGE), vec![(11, ADA, 2, 1), (11, BO, 3, 2)]);
    assert!(!runs_of_block(&host, 13).is_empty());
}

const CY: u64 = 3;

fn told_why(host: &MockHost) -> Vec<(u64, String, attribution::Placed)> {
    host.take_emissions()
        .into_iter()
        .flat_map(|message| {
            let attribution::Op::Attribute(update) = abi::decode(&message.payload).unwrap() else {
                panic!()
            };
            update
                .relations
                .into_iter()
                .map(|relation| {
                    let why = match relation.reason {
                        attribution::Reason::Mention => "mention".to_owned(),
                        attribution::Reason::Defined(name) => name,
                        other => format!("{other:?}"),
                    };
                    (
                        relation.recipient,
                        why,
                        abi::decode(&relation.detail).unwrap(),
                    )
                })
                .collect::<Vec<_>>()
        })
        .collect()
}

fn plain_reply(thread: u64) -> Op {
    Op::Reply {
        page: PAGE,
        thread,
        text: "plain".into(),
        marks: Vec::new(),
    }
}

fn followers(host: &MockHost) -> Vec<u64> {
    let Reply::Followers(page) = ask(
        host,
        Query::Followers {
            page: PAGE,
            list: PageRequest::first(20),
        },
    ) else {
        panic!()
    };
    page.items
}

#[test]
fn a_note_tells_whom_it_mentions_in_order_else_whom_it_answers_and_every_other_follower() {
    let host = MockHost::default();
    shared_page(&host);
    edit(&host, ADA, 2, vec![paragraph(11, "ada")]).unwrap();
    host.take_emissions();
    let placed = |mentioned: Vec<u64>| attribution::Placed {
        key: format!("{PAGE}.1"),
        mentioned,
    };
    let comment = Op::Comment {
        page: PAGE,
        block: 11,
        text: "why".into(),
        marks: Vec::new(),
    };
    run(&host, BO, 3, comment).unwrap();
    assert_eq!(
        told_why(&host),
        vec![(ADA, "answer".into(), placed(vec![]))]
    );
    let both = Op::Reply {
        page: PAGE,
        thread: 1,
        text: "@cy @bo".into(),
        marks: vec![mention(4, 7, BO), mention(0, 3, CY)],
    };
    run(&host, ADA, 4, both).unwrap();
    assert_eq!(
        told_why(&host),
        vec![
            (CY, "mention".into(), placed(vec![CY, BO])),
            (BO, "mention".into(), placed(vec![CY, BO])),
        ]
    );
    assert_eq!(followers(&host), vec![ADA, BO, CY]);
    run(&host, CY, 5, plain_reply(1)).unwrap();
    assert_eq!(
        told_why(&host),
        vec![
            (ADA, "answer".into(), placed(vec![])),
            (BO, "follow".into(), placed(vec![])),
        ]
    );
    run(&host, CY, 6, plain_reply(1)).unwrap();
    assert_eq!(
        told_why(&host),
        vec![
            (ADA, "answer".into(), placed(vec![])),
            (BO, "follow".into(), placed(vec![])),
        ]
    );
    run(&host, BO, 7, plain_reply(1)).unwrap();
    assert_eq!(
        told_why(&host),
        vec![
            (CY, "answer".into(), placed(vec![])),
            (ADA, "follow".into(), placed(vec![])),
        ]
    );
}

#[test]
fn the_view_and_the_program_tell_the_same_accounts_of_a_note() {
    let marks = vec![mention(0, 3, CY)];
    let previous = Previous {
        by: BO,
        said_to: None,
    };
    assert_eq!(
        told_of_note(ADA, BO, &[], None, &[BO, CY]),
        vec![(ADA, Told::Answered), (CY, Told::Following)]
    );
    assert_eq!(
        told_of_note(ADA, ADA, &marks, Some(&previous), &[BO]),
        vec![(CY, Told::Mentioned), (BO, Told::Following)]
    );
    assert_eq!(
        told_of_note(ADA, BO, &[], Some(&previous), &[]),
        vec![(ADA, Told::Answered)]
    );
    assert_eq!(told_of_note(ADA, ADA, &[], None, &[]), Vec::new());
}
