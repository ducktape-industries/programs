//! pages' search natively over `program::MockHost`: the pages whose title holds every word come
//! first, then the first block holding them, newest page first; edits and removes keep the index,
//! a removed page is left out, an upgrade's walk writes the index of the pages made before it
//! and ends each of its own pages by the word rows it wrote.
use ::program::{Env, Error, ExecCtx, MockHost, Program, QueryCtx, Range};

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
fn a_half_typed_word_reads_a_few_words_that_begin_so_and_goes_on_to_the_rest() {
    let first = PageRequest::first(20);
    for in_title in [true, false] {
        let host = MockHost::default();
        let write = |page: PageId, words: &[&str]| match in_title {
            true => make(&host, page, page, &words.join(" "), &[]),
            false => make(&host, page, page, "Other", words),
        };
        for n in 0..50 {
            write(n + 1, &[&format!("sa{n:02}")]);
        }
        write(90, &["sa00", "sa49"]);
        let read = |list: PageRequest| {
            host.borrow_mut().work = ::program::Work::default();
            let page = search_page(&host, "sa", list).unwrap();
            let work = host.borrow().work;
            (page, work.gets + work.scanned)
        };
        let (page, cost) = read(first.clone());
        let ids: Vec<PageId> = page.items.iter().map(|hit| hit.page.id).collect();
        let newest_of_the_first_words: Vec<PageId> =
            [90].into_iter().chain((2..=20).rev()).collect();
        assert_eq!(ids, newest_of_the_first_words);

        let mut walked = Vec::new();
        let mut after = None;
        loop {
            let (page, _) = read(PageRequest::resume(after, 20));
            walked.extend(page.items.into_iter().map(|hit| hit.page.id));
            after = page.next;
            if after.is_none() {
                break;
            }
        }
        walked.sort_unstable();
        let every: Vec<PageId> = (1..=50).chain([90]).collect();
        assert_eq!(walked, every, "in a title: {in_title}: each page once");

        for n in 0..100 {
            write(100 + n, &[&format!("saz{n:03}")]);
        }
        let (_, grown) = read(first.clone());
        assert_eq!(grown, cost, "however many more words begin so");
    }
}

#[test]
fn a_common_word_costs_what_the_start_beside_it_holds() {
    for in_title in [true, false] {
        let host = MockHost::default();
        let write = |page: PageId, words: &str| match in_title {
            true => make(&host, page, page, words, &[]),
            false => make(&host, page, page, "Other", &[words]),
        };
        write(1, "no ferry today");
        write(2, "no fern here");
        let asked = || {
            ["no fer", "no regret"].map(|text| {
                host.borrow_mut().work = ::program::Work::default();
                let found = found(&host, text);
                let work = host.borrow().work;
                let ids: Vec<PageId> = found.into_iter().map(|(page, _)| page).collect();
                (ids, work.gets + work.scanned)
            })
        };
        let before = asked();
        assert_eq!(
            before.each_ref().map(|(ids, _)| ids.clone()),
            [vec![2, 1], vec![]]
        );
        for page in 3..203 {
            write(page, "no more");
        }
        for (was, is) in before.iter().zip(&asked()) {
            assert_eq!(was.0, is.0, "the same pages");
            assert!(is.1 <= 2 * was.1, "{} before, {} after", was.1, is.1);
        }
    }
}

// As many of one text as a page of a search has fuel to read.
fn that_fill_a_page(text: &str) -> usize {
    let mut budget = words::Budget::of_a_page();
    std::iter::from_fn(|| (!budget.is_spent()).then(|| budget.read(text))).count()
}

#[test]
fn a_page_of_a_search_ends_by_what_it_read_and_goes_on_where_it_stood() {
    let long = format!("no {}", "-".repeat(30_000));
    for in_title in [true, false] {
        let host = MockHost::default();
        let write = |page: PageId, words: &str| match in_title {
            true => make(&host, page, page, words, &[]),
            false => make(&host, page, page, "Other", &[words]),
        };
        for page in 1..=25 {
            write(page, &format!("no sa{page:02}"));
        }
        for page in (26..).take(that_fill_a_page(&long)) {
            write(page, &long);
        }
        let mut pages: Vec<Vec<PageId>> = Vec::new();
        let mut after = None;
        loop {
            let page = search_page(&host, "no sa", PageRequest::resume(after, 20)).unwrap();
            pages.push(page.items.into_iter().map(|hit| hit.page.id).collect());
            after = page.next;
            if after.is_none() {
                break;
            }
        }
        assert!(
            pages[0].is_empty(),
            "in a title: {in_title}: none is read yet"
        );
        let newest_first: Vec<PageId> = (1..=25).rev().collect();
        assert_eq!(pages.concat(), newest_first, "in a title: {in_title}");
    }
}

#[test]
fn a_long_page_a_later_word_finds_is_read_by_an_answer_that_can_pay_for_it() {
    let host = MockHost::default();
    for page in 1..=20 {
        make(&host, page, page, "Other", &[&format!("sa{page:02}")]);
    }
    let long = "-".repeat(100_000);
    let body = [vec!["sa99"], vec![long.as_str(); 20]].concat();
    for page in 21..=23 {
        make(&host, page, page, "Long", &body);
    }
    let mut answers: Vec<Vec<PageId>> = Vec::new();
    let mut after = None;
    loop {
        let answer = search_page(&host, "sa", PageRequest::resume(after, 20)).unwrap();
        answers.push(answer.items.into_iter().map(|hit| hit.page.id).collect());
        after = answer.next;
        if after.is_none() {
            break;
        }
    }
    let first: Vec<PageId> = (1..=20).rev().collect();
    assert_eq!(answers, [first, vec![23], vec![22], vec![21]]);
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
fn the_words_walk_writes_the_index_of_pages_made_before_it() {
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
        after = crate::search::index_words_until(&host.exec(env(90)), after, 2).unwrap();
        if after.is_none() {
            break;
        }
    }
    assert_eq!(found(&host, "listening rules"), before);
}

#[test]
fn a_page_of_the_words_walk_ends_with_the_block_that_reaches_its_rows() {
    const LONGEST: usize = 900;
    let text = |words: usize| {
        let letter = |at: usize| char::from(b'a' + (at % 26) as u8);
        let each = (0..words)
            .map(|at| String::from_iter([letter(at / 26 / 26), letter(at / 26), letter(at)]));
        each.collect::<Vec<_>>().join(" ")
    };
    let lengths = [vec![1; 40], vec![400; 3], vec![LONGEST], vec![1; 40]].concat();
    let every_word: usize = lengths.iter().sum();
    let texts: Vec<String> = lengths.into_iter().map(text).collect();
    let body: Vec<&str> = texts.iter().map(String::as_str).collect();
    let host = MockHost::default();
    make(&host, 1, 10, "Trees", &body);
    let written = |ctx: &ExecCtx| {
        let rows = WORDS.scan(ctx, Range::prefix(WORDS.prefix()));
        rows.unwrap()
    };
    let ctx = host.exec(env(80));
    let every = written(&ctx);
    assert_eq!(every.len(), every_word);
    for key in &every {
        WORDS.remove(&ctx, key);
    }
    drop(ctx);
    let walk = (crate::upgrade::MOVES.iter())
        .find(|each| each.name == "words")
        .unwrap();
    let mut after = None;
    let mut before = 0;
    loop {
        let ctx = host.exec(env(90));
        after = (walk.page)(&ctx, after).unwrap();
        drop(ctx);
        let now = written(&host.exec(env(91))).len();
        let most = crate::upgrade::WORD_ROWS_A_PAGE + LONGEST;
        assert!(now - before < most, "{} rows", now - before);
        before = now;
        if after.is_none() {
            break;
        }
    }
    assert_eq!(before, every.len());
}
