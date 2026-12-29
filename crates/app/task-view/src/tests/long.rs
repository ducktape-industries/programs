//! A long task: an old place of its flow is reached in one answer, by questions whose number grows with
//! the doublings of the steps, as its links are read whole for the conversations they name, and
//! programs is asked once whatever an answer names.
use conversations::Principal;
use view::methods::BlobSection;

use super::*;

fn steps_of(cx: &TestAppContext, count: u32, what: impl Fn(u32) -> What + 'static) {
    cx.host()
        .handle::<Asked<::task::Task>>(move |query| match query {
            Query::NewestSteps {
                task: 1111,
                page: PageRequest { after, limit },
            } => {
                let below = after.map_or(count, |after| {
                    u32::from_be_bytes(after.try_into().expect("a step's number"))
                });
                let limit = limit.expect("a page says how long it is") as u32;
                let from = below.saturating_sub(limit);
                let items = (from..below)
                    .rev()
                    .map(|seq| step(seq, what(seq), 56, u64::from(seq)));
                Ok(Reply::Steps(PageResponse {
                    height: 140,
                    items: items.collect(),
                    next: (from > 0).then(|| from.to_be_bytes().to_vec()),
                }))
            }
            query => answer(query, false),
        });
}

fn asks_down_to(steps: u32, since: Option<u64>) -> (usize, usize) {
    let mut cx = routed(false, "1111");
    steps_of(&cx, steps, |_| What::Happened {
        link: Some(CHANGE.into()),
        happened: Happened::Reviewed {
            verdict: "approve".into(),
        },
    });
    let ask = RowsAsk {
        since,
        after: None,
        limit: 20,
    };
    let read = rows_answered(&mut cx, 1, ask);
    let asks = reads_of(&cx, |query| matches!(query, Query::NewestSteps { .. }));
    let lines = read
        .items
        .iter()
        .filter(|row| row.key.starts_with("review-"));
    (asks, lines.count())
}

#[test]
fn an_old_place_is_answered_whole_by_questions_that_grow_and_the_newest_by_one() {
    assert_eq!(asks_down_to(100, Some(1)), (1, 100));
    assert_eq!(asks_down_to(800, Some(1)), (4, 800));
    assert_eq!(asks_down_to(800, None), (1, 100));
    let read = asks_down_to(800, Some(700));
    assert_eq!(read, (2, 200), "no further than the place asked");
}

#[test]
fn a_tasks_links_are_read_whole_in_one_question() {
    let asks = |links: usize| {
        let mut cx = hosted(false);
        cx.host()
            .handle::<Asked<::task::Task>>(move |query| match query {
                Query::KindedLinks {
                    task: 1111,
                    page: PageRequest { after, limit },
                } => {
                    let from = after.map_or(0, |after| {
                        usize::from_be_bytes(after.try_into().expect("a place"))
                    });
                    let to =
                        links.min(from.saturating_add(limit.expect("a page's length") as usize));
                    let items = (from..to).map(|n| (format!("{CHANGE}{n}"), None));
                    Ok(Reply::KindedLinks(PageResponse {
                        height: 140,
                        items: items.collect(),
                        next: (to < links).then(|| to.to_be_bytes().to_vec()),
                    }))
                }
                query => answer(query, false),
            });
        cx.open::<Tasks>();
        in_session(&mut cx, false);
        route(&mut cx, "1111");
        reads_of(&cx, |query| matches!(query, Query::KindedLinks { .. }))
    };
    assert_eq!(asks(300), asks(20));
}

#[test]
fn what_forge_is_called_now_is_asked_once_for_every_change_an_answer_names() {
    let asks = |changes: u32| {
        let mut cx = routed(false, "1111");
        cx.host()
            .refuse::<Asked<forge::Forge>>("not_found", "no such change");
        cx.host().handle::<BlobSection>(|_| Ok(None));
        cx.host()
            .handle::<Asked<programs_contract::Contract>>(|query| {
                let programs_contract::Query::Program(asked) = query else {
                    panic!("unexpected programs query: {query:?}");
                };
                let program = match asked == "forge" {
                    true => forge::PROGRAM.to_owned(),
                    false => asked,
                };
                Ok(programs_contract::Reply::Program {
                    height: 1,
                    entry: Some(programs_contract::Entry {
                        program,
                        code: harness::BlobId::Sha256([1; 32]),
                        params: Vec::new(),
                    }),
                })
            });
        steps_of(&cx, changes, |seq| What::Happened {
            link: Some(format!("{CHANGED}{seq}")),
            happened: Happened::Announced {
                address: format!("forge/programs/change/1669{seq}"),
                kind: "head".into(),
                text: "pushed".into(),
                settles: false,
                asks: false,
                event: conversations::frame::encode(&forge::Watched::Head {
                    repo: "programs".into(),
                    n: format!("1669{seq}").parse().expect("a number"),
                    head: "bbbbbbb2".into(),
                    by: Some(Principal::Account(21)),
                }),
            },
        });
        let asked = |cx: &TestAppContext| {
            let asked = cx.host().requests::<Asked<programs_contract::Contract>>();
            asked.len()
        };
        let before = asked(&cx);
        let read = rows_asked(&mut cx, 1, None);
        assert_eq!((read.reached, read.next), (Some(0), None));
        asked(&cx) - before
    };
    assert_eq!(asks(2), asks(20));
}
