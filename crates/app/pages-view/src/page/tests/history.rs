//! What the side draws and asks for of a page's history follows what is on screen, whatever the page
//! or one run of it holds.
use super::left::{at_plans_of, line_id};
use super::*;

type Asked = view::methods::Query<pages::Pages>;

const SHORT: u64 = 100;
const LONG: u64 = 3_000;
/// How many blocks of a run pages answers at once.
const ANSWERED: u64 = 20;
const ROWS: &str = "pages-history-rows";

fn hash_of(line: u64) -> pages::Hash {
    let mut hash = [0; 32];
    hash[..8].copy_from_slice(&line.to_be_bytes());
    hash
}

fn shape_of(hash: pages::Hash) -> pages::KeptShape {
    let number = hash.first_chunk().map(|line| u64::from_be_bytes(*line));
    let line = number.expect("a line's hash");
    let shape = pages::Shape {
        parent: None,
        pos: vec![(line / 250) as u8 + 1, (line % 250) as u8 + 1],
        kind: pages::Kind::Paragraph,
        text: format!("was {line}"),
        marks: Vec::new(),
        checked: false,
    };
    pages::KeptShape {
        hash,
        shape: Some(shape),
    }
}

/// The blocks of a run over `lines` lines, from where the last answer left off.
fn blocks_of_a_run(lines: u64, after: Option<Vec<u8>>) -> PageRows<pages::RunBlock> {
    let from = after.map_or(0, |after| {
        u64::from_be_bytes(after.try_into().expect("a line's number"))
    });
    let to = lines.min(from + ANSWERED);
    let block = |line| pages::RunBlock {
        block: line_id(line),
        before: pages::Before::Shape(hash_of(line)),
        after: pages::After::Open,
    };
    PageRows {
        items: (from..to).map(block).collect(),
        next: (to < lines).then(|| to.to_be_bytes().to_vec()),
    }
}

/// A page of so many lines with its history beside it: run 9, which wrote all of them, over
/// version 1, since which only line 7 changed.
fn beside_its_history(lines: u64) -> TestAppContext {
    let (mut cx, pages, chain) = at_plans_of(lines);
    cx.simulate_resize(1800., 1000.);
    cx.host().handle::<Asked>(move |query| {
        Ok(match query {
            Query::RunHeads { .. } => Reply::RunHeads(PageRows {
                items: vec![pages::RunHead {
                    first: Some(line_id(0)),
                    blocks: lines,
                    ..ran(9)
                }],
                next: None,
            }),
            Query::RunBlocks { list, .. } => Reply::RunBlocks(blocks_of_a_run(lines, list.after)),
            Query::Versions { .. } => Reply::Versions(answered(vec![pages::Version {
                n: 1,
                seq: 5,
                by: 15,
                height: 5,
                note: String::new(),
                marks: Vec::new(),
            }])),
            Query::Frozen { .. } => {
                let kept = |line| pages::FrozenBlock {
                    block: line_id(line),
                    hash: hash_of(line),
                };
                Reply::Frozen(answered((0..lines).map(kept).collect()))
            }
            Query::Shapes { hashes, .. } => {
                Reply::Shapes(answered(hashes.into_iter().map(shape_of).collect()))
            }
            Query::ChangedSince { .. } => Reply::Changed(PageRows {
                items: vec![pages::ChangedBlock {
                    block: line_id(7),
                    by: 18,
                }],
                next: None,
            }),
            query => return chain.answer(query),
        })
    });
    cx.update(&pages, |view, _, cx| view.show_history(cx));
    cx.run_until_parked();
    cx
}

fn lowered(cx: &TestAppContext) -> usize {
    cx.reports().iter().map(|tick| tick.lowered).sum()
}

fn pages_of_the_run(cx: &TestAppContext) -> usize {
    let asked = cx.host().requests::<Asked>();
    let of_the_run = |query: &&Query| matches!(query, Query::RunBlocks { .. });
    asked.iter().filter(of_the_run).count()
}

#[test]
fn a_run_opens_on_what_is_on_screen_and_is_read_as_far_as_it_is_scrolled() {
    let [short, long] = [SHORT, LONG].map(|lines| {
        let mut cx = beside_its_history(lines);
        assert_eq!(pages_of_the_run(&cx), 0, "none is read before it is opened");
        cx.simulate_click("pages-run-9-open");
        let opened = (lowered(&cx), pages_of_the_run(&cx));
        assert!(cx.has_text("was"), "what the first line said");
        assert!(cx.find("pages-run-line-1059").is_none());
        cx.simulate_range(ROWS, 50..64);
        assert!(
            cx.find("pages-run-line-1059").is_some(),
            "where it scrolled"
        );
        (opened, (lowered(&cx), pages_of_the_run(&cx)))
    });
    assert_eq!(short, long, "nodes lowered and pages read");
    let ((_, opened), (_, scrolled)) = short;
    assert!((opened, scrolled) <= (2, 4), "{short:?}");
}

#[test]
fn a_version_of_a_long_page_draws_what_is_on_screen() {
    let [short, long] = [SHORT, LONG].map(|lines| {
        let mut cx = beside_its_history(lines);
        cx.simulate_click("pages-version-1-view");
        assert!(cx.has_text("was 0"));
        assert!(!cx.has_text("was 90"));
        lowered(&cx)
    });
    assert_eq!(short, long, "nodes lowered");
}

#[test]
fn a_page_compared_with_a_version_draws_the_lines_that_changed_since() {
    let [short, long] = [SHORT, LONG].map(|lines| {
        let mut cx = beside_its_history(lines);
        cx.simulate_click("pages-version-1-since");
        lowered(&cx)
    });
    assert_eq!(short, long, "nodes lowered");
}
