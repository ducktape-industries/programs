//! What the side draws and asks for of a page's history follows what is on screen, whatever the page
//! or one run of it holds.
use super::left::{Chain, Send, at_plans_of, line_id};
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

/// Version 1 of a page of so many lines, which held them as they were.
fn kept_of(lines: u64, query: Query) -> Reply {
    match query {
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
        query => panic!("not asked of a version: {query:?}"),
    }
}

fn changed_since(lines: &[u64]) -> Reply {
    let changed = |line: &u64| pages::ChangedBlock {
        block: line_id(*line),
        by: 18,
    };
    Reply::Changed(PageRows {
        items: lines.iter().map(changed).collect(),
        next: None,
    })
}

/// A page of so many lines with its history beside it: run 9, which wrote all of them, over
/// version 1, since which only line 7 changed.
pub(super) fn beside_its_history(lines: u64) -> TestAppContext {
    beside_a_version_of(5, lines)
}

fn beside_a_version_of(seq: u64, lines: u64) -> TestAppContext {
    let (mut cx, pages, chain) = at_plans_of(lines);
    cx.simulate_resize(1800., 1000.);
    keeps_a_history(&cx.host(), &chain, seq, lines);
    cx.update(&pages, |view, _, cx| view.show_history(cx));
    cx.run_until_parked();
    cx
}

pub(super) fn keeps_a_history(host: &view::testing::FakeHost, chain: &Chain, seq: u64, lines: u64) {
    let chain = chain.clone();
    host.handle::<Asked>(move |query| {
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
                seq,
                by: 15,
                height: 5,
                note: String::new(),
                marks: Vec::new(),
            }])),
            query @ (Query::Frozen { .. } | Query::Shapes { .. }) => kept_of(lines, query),
            Query::ChangedSince { .. } => changed_since(&[7]),
            query => return chain.answer(query),
        })
    });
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
fn a_run_is_new_where_someone_else_wrote_it_and_an_open_one_says_nobody_is_editing() {
    let (mut cx, pages, chain) = at_plans_of(SHORT);
    cx.simulate_resize(1800., 1000.);
    cx.host().handle::<Asked>(move |query| {
        Ok(match query {
            Query::RunHeads { .. } => {
                let mine = pages::RunHead {
                    by: 15,
                    state: pages::RunState::Open,
                    ..ran(9)
                };
                return heads(vec![mine, ran(8)], None);
            }
            Query::Versions { .. } => Reply::Versions(answered(Vec::new())),
            Query::Cursor { .. } => Reply::Cursor(7),
            query => return chain.answer(query),
        })
    });
    cx.host().handle::<Send>(|_| {
        Ok(Submitted::Applied {
            frame: FRAME,
            until: UNTIL,
            output: Vec::new(),
        })
    });
    cx.update(&pages, |view, _, cx| view.show_history(cx));
    cx.run_until_parked();
    assert!(cx.find("pages-run-8-new").is_some());
    assert!(cx.find("pages-run-9-open").is_some());
    assert!(cx.find("pages-run-9-new").is_none(), "the reader's own");
    assert!(!cx.has_text("Editing"));
}

#[test]
fn a_run_opens_on_what_is_on_screen_and_is_read_as_far_as_it_is_scrolled() {
    let [short, long] = [SHORT, LONG].map(|lines| {
        let mut cx = beside_its_history(lines);
        assert_eq!(pages_of_the_run(&cx), 0, "none is read before it is opened");
        cx.simulate_click("pages-run-9-open");
        let opened = (lowered(&cx), pages_of_the_run(&cx));
        assert!(
            cx.has_text("wasline 0"),
            "what the first line said and says"
        );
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

fn says(cx: &TestAppContext, words: &str) -> bool {
    cx.texts().iter().any(|text| text.contains(words))
}

/// On a phone the history lies over the page, and a change may be of a block that is gone or folded
/// away: the marks on the page alone would answer a press with nothing.
#[test]
fn a_comparison_says_under_its_version_what_it_found_and_that_it_is_reading() {
    const WROTE_NOTHING_SINCE: u64 = 9;
    const WROTE_SINCE: u64 = 5;
    for (touch, wide) in [(false, 1800.), (true, 390.)] {
        for (seq, changed, found) in [
            (WROTE_NOTHING_SINCE, &[][..], "Nothing has changed since v1"),
            (
                WROTE_SINCE,
                &[],
                "Nothing still on the page has changed since v1",
            ),
            (WROTE_SINCE, &[7, 8, 9], "3 blocks changed since v1"),
        ] {
            let mut cx = beside_a_version_of(seq, SHORT);
            cx.simulate_touch(touch);
            cx.simulate_resize(wide, 844.);
            cx.host().never::<Asked>();
            cx.simulate_click("pages-version-1-since");
            cx.run_until_parked();
            assert!(cx.is_reading("Reading what changed since v1"), "{found}");
            assert!(!says(&cx, found));
            let answer = move |query| match query {
                Query::ChangedSince { .. } => Ok(changed_since(changed)),
                query => panic!("not asked by a comparison: {query:?}"),
            };
            cx.host().handle::<Asked>(answer);
            cx.host().answer_held::<Asked>();
            cx.run_until_parked();
            assert!(cx.has_text(found), "{touch} {:?}", cx.texts());
            cx.simulate_click("pages-version-1-since");
            cx.run_until_parked();
            assert!(!cx.has_text(found), "compared no more, it says nothing");
        }
    }
}

#[test]
fn a_version_takes_the_lists_place_once_it_is_read_and_one_refused_says_why_until_asked_again() {
    const VIEW: &str = "pages-version-1-view";
    let is_listed = |cx: &TestAppContext| cx.find("pages-history-list").is_some();
    let says_why = |cx: &TestAppContext| says(cx, "ersion 1 is not kept here");
    let asks = |cx: &mut TestAppContext| {
        cx.host().never::<Asked>();
        cx.simulate_click(VIEW);
        cx.run_until_parked();
        assert!(is_listed(cx));
        assert!(cx.interactivity(VIEW).aria.busy);
        assert!(!says_why(cx), "{:?}", cx.texts());
    };
    let mut cx = beside_its_history(SHORT);
    asks(&mut cx);
    cx.host()
        .refuse::<Asked>("pruned", "version 1 is not kept here");
    cx.host().answer_held::<Asked>();
    cx.run_until_parked();
    assert!(is_listed(&cx));
    assert!(!cx.interactivity(VIEW).aria.busy);
    assert!(says_why(&cx), "{:?}", cx.texts());

    asks(&mut cx);
    cx.host().handle::<Asked>(|query| Ok(kept_of(SHORT, query)));
    cx.host().answer_held::<Asked>();
    cx.run_until_parked();
    assert!(!is_listed(&cx));
    assert!(cx.has_text("was 0"));
    cx.simulate_click("pages-version-back");
    cx.run_until_parked();
    assert!(is_listed(&cx));
    assert!(!says_why(&cx), "{:?}", cx.texts());
}

#[test]
fn a_line_of_a_run_leads_to_its_block_and_the_sheet_over_the_page_goes() {
    for (touch, wide) in [(false, 1800.), (true, 390.)] {
        let mut cx = beside_its_history(SHORT);
        cx.simulate_touch(touch);
        cx.simulate_resize(wide, 844.);
        cx.simulate_click("pages-run-9-open");
        cx.run_until_parked();
        cx.simulate_click("pages-run-line-1003");
        cx.run_until_parked();
        let field = crate::hand::field_id(1003);
        let types = cx.focused().and_then(view::wire::Node::key) == Some(field.as_str());
        assert_eq!(types, !touch, "touch {touch}");
        let still_there = cx.find("pages-history-list").is_some();
        assert_eq!(still_there, !touch, "touch {touch}");
    }
}

#[test]
fn a_line_of_a_run_is_one_text_and_a_block_without_words_says_what_it_is() {
    use pages::{After, Before, Kind};
    let (mut cx, pages, chain) = at_plans_of(SHORT);
    cx.simulate_resize(1800., 1000.);
    let blocks = [
        (
            Before::Shape(hash_of(0)),
            After::Shape(hash_of(1)),
            "Buy milkbread today",
        ),
        (Before::New, After::Shape(hash_of(2)), "Added Divider"),
        (Before::New, After::Shape(hash_of(3)), "Added Empty line"),
        (
            Before::Shape(hash_of(4)),
            After::Removed,
            "Removed Table cell",
        ),
        (Before::New, After::Removed, "Added, then removed"),
    ];
    let shapes = [
        (Kind::Paragraph, "Buy milk today"),
        (Kind::Paragraph, "Buy bread today"),
        (Kind::Divider, ""),
        (Kind::Paragraph, ""),
        (Kind::Cell, ""),
    ];
    let (count, held) = (blocks.len() as u64, blocks.clone());
    cx.host().handle::<Asked>(move |query| {
        Ok(match query {
            Query::RunHeads { .. } => {
                let run = pages::RunHead {
                    blocks: count,
                    ..ran(9)
                };
                return heads(vec![run], None);
            }
            Query::RunBlocks { .. } => {
                let ran = held.iter().enumerate();
                let ran = ran.map(|(at, (before, after, _))| pages::RunBlock {
                    block: 1 + at as u64,
                    before: before.clone(),
                    after: after.clone(),
                });
                Reply::RunBlocks(PageRows {
                    items: ran.collect(),
                    next: None,
                })
            }
            Query::Versions { .. } => Reply::Versions(answered(Vec::new())),
            Query::Shapes { hashes, .. } => {
                let kept = hashes.into_iter().map(|hash| {
                    let at = shapes.iter().zip(0..).find(|(_, at)| hash_of(*at) == hash);
                    let ((kind, text), _) = at.expect("a shape of this test");
                    pages::KeptShape {
                        hash,
                        shape: Some(pages::Shape {
                            parent: None,
                            pos: vec![1],
                            kind: kind.clone(),
                            text: (*text).into(),
                            marks: Vec::new(),
                            checked: false,
                        }),
                    }
                });
                Reply::Shapes(answered(kept.collect()))
            }
            query => return chain.answer(query),
        })
    });
    cx.update(&pages, |view, _, cx| view.show_history(cx));
    cx.run_until_parked();
    cx.simulate_click("pages-run-9-open");
    cx.run_until_parked();
    for (at, (.., said)) in blocks.iter().enumerate() {
        assert!(cx.has_text(said), "{said}");
        let line = format!("pages-run-line-{}", 1 + at);
        let leads = cx.interactivity(&line).on_click.is_some();
        assert!(!leads, "{said}: the page has no such block");
    }
}

#[test]
fn a_version_reads_as_the_document_it_was_and_its_links_open() {
    use pages::{Kind, Show};
    const TASK: &str = "duck://elsewhere-00000001/@ducktape-industries/task/7";
    let numbered = Kind::Numbered {
        indent: 0,
        number: 1,
    };
    let embed = Kind::Embed {
        link: TASK.to_owned(),
        show: Show::Card,
    };
    let was = [
        (Kind::Heading(2), "Moving house"),
        (numbered, "Pack the kitchen"),
        (embed, ""),
    ];
    for (touch, wide) in [(false, 1800.), (true, 390.)] {
        let (mut cx, pages, chain) = at_plans_of(SHORT);
        cx.simulate_touch(touch);
        cx.simulate_resize(wide, 844.);
        let written = was.clone();
        cx.host().handle::<Asked>(move |query| {
            Ok(match query {
                Query::RunHeads { .. } => return heads(Vec::new(), None),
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
                    Reply::Frozen(answered((0..3).map(kept).collect()))
                }
                Query::Shapes { .. } => {
                    let kept = (0..).zip(&written).map(|(line, (kind, text))| {
                        let shape = pages::Shape {
                            parent: None,
                            pos: vec![line as u8 + 1],
                            kind: kind.clone(),
                            text: (*text).into(),
                            marks: Vec::new(),
                            checked: false,
                        };
                        pages::KeptShape {
                            hash: hash_of(line),
                            shape: Some(shape),
                        }
                    });
                    Reply::Shapes(answered(kept.collect()))
                }
                query => return chain.answer(query),
            })
        });
        cx.update(&pages, |view, _, cx| view.show_history(cx));
        cx.run_until_parked();
        cx.simulate_click("pages-version-1-view");
        cx.run_until_parked();
        let heading = cx.interactivity("pages-read-block-0-h").aria.level;
        assert_eq!(heading, Some(2), "a heading, touch {touch}");
        for said in [
            "Moving house",
            "1.",
            "Pack the kitchen",
            crate::words::UNTITLED.said(),
        ] {
            assert!(cx.has_text(said), "{said}, touch {touch}");
        }
        let texts = cx.texts();
        assert!(texts.iter().any(|said| said.contains("Task · 7")));
        assert!(!texts.iter().any(|said| said.contains("duck://")));
        cx.simulate_rich_click("pages-read-block-2", 0);
        assert_eq!(cx.host().visited(view::methods::LinkPlace::Here), [TASK]);
    }
}
