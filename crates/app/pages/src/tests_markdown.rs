//! write_markdown over `program::MockHost`: the blocks land in document order where they were put,
//! with the ids pages picked and answered, and an id a removed block had is never given again.
use ::program::{Env, Error, MockHost, Program, QueryCtx};

use crate::*;

const ADA: u64 = 1;
const PAGE: PageId = 7;

fn env(account: u64, height: u64) -> Env {
    Env {
        height,
        ..MockHost::env(PROGRAM).signed([account as u8; 32], Some(account))
    }
}

fn run(host: &MockHost, height: u64, op: Op) -> Result<Vec<u64>, Error> {
    Pages::execute(&host.exec(env(ADA, height)), op)?;
    Ok(abi::decode(&host.take_output()).unwrap_or_default())
}

fn page_with_one_paragraph(host: &MockHost) {
    let made = Op::CreatePage {
        page: PAGE,
        place: Place::Shared,
        parent: None,
        title: "Notes".into(),
    };
    run(host, 1, made).unwrap();
    let typed = Op::Edit {
        page: PAGE,
        tag: 0,
        edits: vec![BlockEdit::Insert {
            block: 5,
            parent: None,
            after: None,
            kind: Kind::Paragraph,
            text: "before".into(),
            marks: Vec::new(),
        }],
    };
    run(host, 2, typed).unwrap();
}

fn write(host: &MockHost, height: u64, after: Option<BlockId>, text: &str) -> Vec<u64> {
    let op = Op::WriteMarkdown {
        page: PAGE,
        parent: None,
        after,
        tag: 3,
        text: text.into(),
    };
    run(host, height, op).unwrap()
}

fn blocks(host: &MockHost) -> Vec<PageBlock> {
    let ctx: QueryCtx = host.query(MockHost::env(PROGRAM));
    let asked = Query::Blocks {
        page: PAGE,
        list: PageRequest::every(),
    };
    let Reply::Blocks(page) = Pages::query(&ctx, asked).unwrap() else {
        panic!()
    };
    page.items
}

fn under(host: &MockHost, parent: Option<BlockId>) -> Vec<PageBlock> {
    let mut rows: Vec<PageBlock> = blocks(host)
        .into_iter()
        .filter(|block| (block.parent == parent) & (block.id != TITLE))
        .collect();
    rows.sort_by(|a, b| a.pos.cmp(&b.pos));
    rows
}

#[test]
fn markdown_lands_as_blocks_after_the_one_named_with_the_ids_it_answers() {
    let host = MockHost::default();
    page_with_one_paragraph(&host);
    let made = write(
        &host,
        3,
        Some(5),
        "## Sources\n\n- [NSA](https://www.nsa.gov/a)\n- [x] read it\n\n| a |\n| --- |\n| 1 |",
    );
    assert_eq!(made, [6, 7, 8, 9, 10, 11, 12, 13]);
    let top = under(&host, None);
    let ids: Vec<BlockId> = top.iter().map(|block| block.id).collect();
    assert_eq!(ids, [5, 6, 7, 8, 9]);
    assert_eq!(top[1].kind, Kind::Heading(2));
    assert_eq!(top[2].text, "NSA");
    assert_eq!(
        top[2].marks,
        [Marked {
            start: 0,
            end: 3,
            style: Style::Link("https://www.nsa.gov/a".into()),
        }]
    );
    assert!(top[3].checked);
    let rows = under(&host, Some(9));
    assert_eq!(rows.iter().map(|row| row.id).collect::<Vec<_>>(), [10, 12]);
    let cells: Vec<String> = [10, 12]
        .iter()
        .flat_map(|row| under(&host, Some(*row)))
        .map(|cell| cell.text)
        .collect();
    assert_eq!(cells, ["a", "1"]);
}

#[test]
fn an_id_a_removed_block_had_is_never_given_again() {
    let host = MockHost::default();
    page_with_one_paragraph(&host);
    let removed = Op::Edit {
        page: PAGE,
        tag: 0,
        edits: vec![BlockEdit::Remove { block: 5 }],
    };
    run(&host, 3, removed).unwrap();
    assert_eq!(write(&host, 4, None, "again"), [6]);
}

#[test]
fn markdown_with_no_blocks_writes_nothing() {
    let host = MockHost::default();
    page_with_one_paragraph(&host);
    assert_eq!(write(&host, 3, None, "\n\n"), Vec::<u64>::new());
    assert_eq!(under(&host, None).len(), 1);
}
