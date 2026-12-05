//! pages' search natively over `program::MockHost`: the pages whose title holds every word come
//! first, then the first block holding them, newest page first; edits and removes keep the index,
//! a removed page is left out, and IndexWords writes the index of the pages made before it.
use ::program::{Env, Error, MockHost, Program, QueryCtx, Range};

use crate::state::{TITLE_WORDS, WORDS};
use crate::*;

const ADA: u64 = 1;

fn env(height: u64) -> Env {
    Env {
        height,
        ..MockHost::env(PROGRAM).signed([ADA as u8; 32], Some(ADA))
    }
}

fn run(host: &MockHost, height: u64, op: Op) -> Result<(), Error> {
    Pages::execute(&host.exec(env(height)), op)
}

fn paragraph(block: BlockId, parent: Option<BlockId>, text: &str) -> BlockEdit {
    BlockEdit::Insert {
        block,
        parent,
        after: None,
        kind: Kind::Paragraph,
        text: text.into(),
        marks: Vec::new(),
    }
}

fn edit(host: &MockHost, page: PageId, edits: Vec<BlockEdit>) {
    let op = Op::Edit {
        page,
        tag: 0,
        edits,
    };
    run(host, 60, op).unwrap();
}

fn make(host: &MockHost, page: PageId, height: u64, title: &str, body: &[&str]) {
    let made = Op::CreatePage {
        page,
        place: Place::Shared,
        parent: None,
        title: title.into(),
    };
    run(host, height, made).unwrap();
    let lines = (body.iter().enumerate()).map(|(at, text)| (at as BlockId + 1, *text));
    let edits: Vec<BlockEdit> = lines
        .map(|(block, text)| paragraph(block, None, text))
        .collect();
    if !edits.is_empty() {
        edit(host, page, edits);
    }
}

fn search_page(host: &MockHost, text: &str, list: PageRequest) -> Result<PageResponse<Hit>, Error> {
    let ctx: QueryCtx = host.query(MockHost::env(PROGRAM));
    let asked = Query::Search {
        place: Place::Shared,
        text: text.into(),
        list,
    };
    match Pages::query(&ctx, asked)? {
        Reply::Hits(hits) => Ok(hits),
        _ => panic!("Search answers Hits"),
    }
}

fn found(host: &MockHost, text: &str) -> Vec<(PageId, Option<BlockId>)> {
    let hits = search_page(host, text, PageRequest::every()).unwrap().items;
    let rows = hits.into_iter();
    rows.map(|hit| (hit.page.id, hit.block.map(|block| block.id)))
        .collect()
}

fn four_pages(host: &MockHost) {
    make(host, 1, 10, "Listening rules", &["nothing here"]);
    make(
        host,
        2,
        20,
        "Agents",
        &["who wakes", "the listening rules say who wakes"],
    );
    make(host, 3, 30, "Listening rules for agents", &[]);
    make(host, 4, 40, "Other", &["rules about listening"]);
}

#[test]
fn titles_come_first_then_the_first_block_holding_every_word_newest_page_first() {
    let host = MockHost::default();
    four_pages(&host);
    let expected = vec![(3, None), (1, None), (4, Some(1)), (2, Some(2))];
    assert_eq!(found(&host, "listening rules"), expected);
    assert_eq!(
        found(&host, "Listening RU"),
        expected,
        "the last word is a start"
    );
    assert_eq!(found(&host, "wakes"), vec![(2, Some(1))]);
    let hits = search_page(&host, "agents", PageRequest::every()).unwrap();
    let titles: Vec<(String, bool)> = (hits.items.into_iter())
        .map(|hit| (hit.title, hit.in_title))
        .collect();
    let expected = [
        (String::from("Listening rules for agents"), true),
        (String::from("Agents"), true),
    ];
    assert_eq!(titles, expected);
}

#[test]
fn a_page_at_a_time_walks_the_same_hits_through_both_phases() {
    let host = MockHost::default();
    four_pages(&host);
    let mut walked = Vec::new();
    let mut after = None;
    loop {
        let page = search_page(&host, "listening rules", PageRequest::resume(after, 1)).unwrap();
        assert!(page.items.len() <= 1);
        walked.extend(page.items.into_iter().map(|hit| hit.page.id));
        let Some(next) = page.next else {
            break;
        };
        after = Some(next);
    }
    assert_eq!(walked, vec![3, 1, 4, 2]);
}

#[test]
fn a_removed_page_is_left_out() {
    let host = MockHost::default();
    four_pages(&host);
    run(&host, 70, Op::RemovePage { page: 1 }).unwrap();
    let expected = vec![(3, None), (4, Some(1)), (2, Some(2))];
    assert_eq!(found(&host, "listening rules"), expected);
}

#[test]
fn edits_keep_the_index() {
    let host = MockHost::default();
    make(&host, 1, 10, "Draft", &["alpha beta"]);
    assert_eq!(found(&host, "alpha"), vec![(1, Some(1))]);
    let typed = BlockEdit::EditText {
        block: 1,
        rev: 0,
        edits: vec![Splice {
            at: 0,
            delete: 5,
            insert: "gamma".into(),
        }],
    };
    edit(&host, 1, vec![typed]);
    assert!(found(&host, "alpha").is_empty());
    assert_eq!(found(&host, "gamma beta"), vec![(1, Some(1))]);
    let titled = BlockEdit::EditText {
        block: TITLE,
        rev: 0,
        edits: vec![Splice {
            at: 0,
            delete: 5,
            insert: "Gamma notes".into(),
        }],
    };
    edit(&host, 1, vec![titled]);
    assert_eq!(found(&host, "gamma"), vec![(1, None)]);
    assert!(found(&host, "draft").is_empty());
    edit(&host, 1, vec![paragraph(2, Some(1), "delta")]);
    assert_eq!(found(&host, "delta"), vec![(1, Some(2))]);
    edit(&host, 1, vec![BlockEdit::Remove { block: 1 }]);
    assert!(found(&host, "delta").is_empty());
    assert!(found(&host, "beta").is_empty());
    let ctx: QueryCtx = host.query(MockHost::env(PROGRAM));
    let body_rows = WORDS.scan(&ctx, Range::prefix(WORDS.prefix())).unwrap();
    assert!(body_rows.is_empty(), "a removed block's words go with it");
}

#[test]
fn scripts_written_without_spaces_are_found_inside_words() {
    let host = MockHost::default();
    make(
        &host,
        1,
        10,
        "듣기 규칙",
        &["에이전트가 여럿인 대화에서 누가 깨어나는가"],
    );
    assert_eq!(found(&host, "듣기 규칙"), vec![(1, None)]);
    assert_eq!(found(&host, "깨어나"), vec![(1, Some(1))]);
    assert_eq!(found(&host, "대화"), vec![(1, Some(1))]);
}

#[test]
fn a_text_with_no_word_is_refused() {
    let host = MockHost::default();
    four_pages(&host);
    assert!(search_page(&host, "->", PageRequest::every()).is_err());
    assert!(search_page(&host, "  ", PageRequest::every()).is_err());
}

#[test]
fn index_words_writes_the_index_of_pages_made_before_it() {
    let host = MockHost::default();
    four_pages(&host);
    let before = found(&host, "listening rules");
    let ctx = host.exec(env(80));
    for key in TITLE_WORDS
        .scan(&ctx, Range::prefix(TITLE_WORDS.prefix()))
        .unwrap()
    {
        TITLE_WORDS.remove(&ctx, &key);
    }
    for key in WORDS.scan(&ctx, Range::prefix(WORDS.prefix())).unwrap() {
        WORDS.remove(&ctx, &key);
    }
    drop(ctx);
    assert!(found(&host, "listening rules").is_empty());
    let mut after = None;
    loop {
        let walk = Op::IndexWords {
            list: PageRequest::resume(after, 2),
        };
        run(&host, 90, walk).unwrap();
        let next: Option<Vec<u8>> = abi::decode(&host.take_output()).unwrap();
        let Some(next) = next else {
            break;
        };
        after = Some(next);
    }
    assert_eq!(found(&host, "listening rules"), before);
}
