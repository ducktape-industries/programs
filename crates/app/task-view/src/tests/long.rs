//! A long task: an old place of its flow is reached in one answer, by questions whose number grows with
//! the doublings of the steps, as its links are read whole for the conversations they name, and
//! programs is asked once whatever an answer names.
use messaging_trait::Principal;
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

fn asks_down_to(steps: u32, since: Option<u64>) -> (usize, Option<u64>) {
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
    (asks, read.reached)
}

#[test]
fn an_old_place_is_answered_whole_by_questions_that_grow_and_the_newest_by_one() {
    assert_eq!(asks_down_to(100, Some(1)), (1, Some(0)));
    assert_eq!(asks_down_to(800, Some(1)), (4, Some(0)));
    assert_eq!(asks_down_to(800, None), (1, Some(700)));
    let read = asks_down_to(800, Some(700));
    assert_eq!(read, (2, Some(600)), "no further than the place asked");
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
fn what_keeps_the_code_is_asked_for_once_for_every_change_an_answer_names() {
    let asks = |changes: u32| {
        let mut cx = routed(false, "1111");
        cx.host()
            .refuse::<Asked<resource_trait::Asked>>("not_found", "no such commit");
        cx.host().handle::<BlobSection>(|_| Ok(None));
        cx.host().handle::<Asked<programs_role::Contract>>(|query| {
            let programs_role::Query::Program(asked) = query else {
                panic!("unexpected programs query: {query:?}");
            };
            let program = match asked == "forge" {
                true => forge::PROGRAM.to_owned(),
                false => asked,
            };
            Ok(programs_role::Reply::Program {
                height: 1,
                entry: Some(programs_role::Entry {
                    program,
                    code: abi::BlobId::Sha256([1; 32]),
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
                event: conversation::frame::encode(&forge::Watched::Head {
                    repo: "programs".into(),
                    n: format!("1669{seq}").parse().expect("a number"),
                    head: "bbbbbbb2".into(),
                    by: Some(Principal::Account(21)),
                }),
            },
        });
        let asked = |cx: &TestAppContext| {
            let asked = cx.host().requests::<Asked<programs_role::Contract>>();
            asked.len()
        };
        let before = asked(&cx);
        let read = rows_asked(&mut cx, 1, None);
        assert_eq!((read.reached, read.next), (Some(0), None));
        asked(&cx) - before
    };
    assert_eq!(asks(2), asks(20));
}

#[test]
fn what_a_task_was_asked_for_in_is_read_from_the_press_on_and_once() {
    let mut cx = opened_with(false, false);
    cx.host()
        .handle_or_hold::<Asked<::task::Task>>(|query| match query {
            Query::NewestSteps { .. } => None,
            query => Some(answer(query, false)),
        });
    cx.host().stream::<HostRoute>().send("1111".into());
    cx.run_until_parked();
    let read = |cx: &TestAppContext| {
        let messages = cx.host().requests::<Asked<messaging_trait::Asked>>();
        let asking = |query: &&messaging_trait::Query| {
            use messaging_trait::Query::Messages;
            matches!(
                query,
                Messages {
                    around: Some(7),
                    ..
                }
            )
        };
        let links = reads_of(cx, |query| matches!(query, Query::LinkStamps { .. }));
        (links, messages.iter().filter(asking).count())
    };
    assert_eq!(read(&cx), (1, 1), "before its conversation asks for a row");
    steps_of(&cx, 2, |_| What::Title("Op cards".into()));
    cx.host().answer_held::<Asked<::task::Task>>();
    for ask in 1..=2 {
        assert_eq!(rows_asked(&mut cx, ask, None).items.len(), 1);
    }
    assert_eq!(read(&cx), (1, 1));
}
