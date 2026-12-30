use std::collections::BTreeMap;

use super::hours::{HOUR, PROVIDERS, by_model, by_stretch, by_thread, fill_page};
use super::*;
use crate::state::{PACES, PRICES};
use crate::{ModelPrice, Price};
use abi::open::Later;
use abi::spread::bucket_of;
use model_wire::pace::Pace;
use program::{MockHost, Principal};

fn record(agent: u64, conversation: u64, time: u64, model: &str, input: u64) -> UsageRecord {
    UsageRecord {
        agent,
        conversation,
        frame: None,
        event: 0,
        height: 1,
        time,
        started: None,
        finished: None,
        kind: UsageKind::Model {
            model: model.into(),
            usage: Usage {
                input,
                ..Usage::default()
            },
            tools: Vec::new(),
        },
        execution: None,
        attribution_known: true,
    }
}

#[test]
fn records_sum_per_hour_by_agent_and_model_and_by_conversation_and_a_fill_counts_only_older_ones() {
    let host = MockHost::default();
    let ctx = host.exec(MockHost::env(crate::PROGRAM));
    let older = UsageRecord {
        event: 1,
        ..record(21, 7, 10, "m1", 100)
    };
    EVENTS.put(&ctx, &1);
    RECORDS.put(&ctx, &(21, 10, 7, 1), &older);
    insert(&ctx, record(21, 7, HOUR + 5, "m1", 10)).unwrap();
    insert(&ctx, record(21, 8, HOUR + 6, "m1", 20)).unwrap();
    insert(&ctx, record(22, 9, HOUR + 7, "m2", 40)).unwrap();
    let input = |ctx: &program::ExecCtx| -> Vec<(u64, u64, String, u64, u64)> {
        by_model(ctx, 0, 2 * HOUR, &PageRequest::default())
            .unwrap()
            .items
            .into_iter()
            .map(|row| {
                let summed = row.summed;
                (
                    row.hour,
                    row.agent,
                    row.model,
                    summed.usage.input,
                    summed.calls,
                )
            })
            .collect()
    };
    assert_eq!(
        input(&ctx),
        [
            (HOUR, 21, "m1".to_owned(), 30, 2),
            (HOUR, 22, "m2".to_owned(), 40, 1),
        ]
    );
    assert!(
        fill_page(&ctx, 2).unwrap(),
        "two of four records leave more to fill"
    );
    assert!(!fill_page(&ctx, 2).unwrap());
    assert!(!fill_page(&ctx, 2).unwrap(), "a finished fill adds nothing");
    let filled = [
        (0, 21, "m1".to_owned(), 100, 1),
        (HOUR, 21, "m1".to_owned(), 30, 2),
        (HOUR, 22, "m2".to_owned(), 40, 1),
    ];
    assert_eq!(input(&ctx), filled);
    let threads: Vec<(u64, u64, u64)> =
        by_thread(&ctx, 21, HOUR, 2 * HOUR, &PageRequest::default())
            .unwrap()
            .items
            .into_iter()
            .map(|row| (row.hour, row.conversation, row.summed.usage.input))
            .collect();
    assert_eq!(threads, [(HOUR, 7, 10), (HOUR, 8, 20)]);
    let paged = by_model(
        &ctx,
        0,
        2 * HOUR,
        &PageRequest {
            after: None,
            limit: Some(2),
        },
    )
    .unwrap();
    assert_eq!(paged.items.len(), 2);
    let rest = by_model(
        &ctx,
        0,
        2 * HOUR,
        &PageRequest {
            after: paged.next,
            limit: Some(2),
        },
    )
    .unwrap();
    assert_eq!(rest.items.len(), 1);
    assert!(rest.next.is_none());
}

#[test]
fn a_models_totals_only_grow_and_hold_its_answers_its_failures_and_its_time() {
    let host = MockHost::default();
    let ctx = host.exec(MockHost::env(crate::PROGRAM));
    let kept = crate::ModelKept {
        model: "m1".into(),
        max_tokens: 1_000,
        thinking: None,
        compact_at: None,
        provider: "anthropic".into(),
        service: None,
    };
    crate::state::MODEL_KEPT.put(&ctx, &7, &kept);
    let asked = record(21, 7, HOUR, "m1", 100);
    let timed = UsageRecord {
        started: Some(1_000),
        finished: Some(3_500),
        ..asked.clone()
    };
    let failed = UsageRecord {
        kind: UsageKind::ModelFailure {
            reason: "overloaded".into(),
        },
        ..asked.clone()
    };
    let unattributed = UsageRecord {
        attribution_known: false,
        ..asked.clone()
    };
    insert(&ctx, asked).unwrap();
    insert(&ctx, timed).unwrap();
    insert(&ctx, failed).unwrap();
    insert(&ctx, unattributed).unwrap();
    insert(&ctx, record(22, 9, 3 * HOUR, "m2", 5)).unwrap();
    let totals = totals::totals(&ctx, &PageRequest::default()).unwrap().items;
    let totals: Vec<(String, crate::AskedOfAModel)> = totals
        .iter()
        .map(|total| -> crate::UsageTotal { total.read().unwrap() })
        .map(|total| (total.model, total.asked))
        .collect();
    let of = |answers, failed, input, took: &[u64]| crate::AskedOfAModel {
        answers,
        failed,
        usage: Usage {
            input,
            ..Usage::default()
        },
        timed: took.len() as u64,
        took_us: took.iter().sum(),
        took: Later(took.iter().map(|took| (bucket_of(*took), 1)).collect()),
    };
    let expected = [
        ("m1".to_owned(), of(2, 1, 200, &[2_500_000])),
        ("m2".to_owned(), of(1, 0, 5, &[])),
    ];
    assert_eq!(totals, expected);
}

#[test]
fn an_answers_time_is_parted_by_the_computer_that_received_it_and_counted_once() {
    let host = MockHost::default();
    host.sibling::<halo::Halo>(halo::PROGRAM, &MockHost::default());
    let ctx = host.exec(MockHost::env(crate::PROGRAM));
    let answered = |output| UsageRecord {
        started: Some(1_000),
        finished: Some(3_500),
        kind: UsageKind::Model {
            model: "m1".into(),
            usage: Usage {
                output,
                ..Usage::default()
            },
            tools: Vec::new(),
        },
        ..record(21, 7, HOUR, "m1", 100)
    };
    let received = |on: &str| Pace {
        first_us: 400_000,
        whole_us: 2_000_000,
        on: on.to_owned(),
    };
    for (on, output) in [("ab", 100), ("ab", 60), ("cd", 7)] {
        PACES.put(&ctx, &7, &received(on));
        insert(&ctx, answered(output)).unwrap();
    }
    insert(&ctx, answered(1_000)).unwrap();
    let paces = totals::paces(&ctx, &PageRequest::default()).unwrap().items;
    let paces: Vec<crate::UsagePace> = paces.iter().map(|pace| pace.read().unwrap()).collect();
    let of = |of: &str, outputs: &[u64]| {
        let answers = outputs.len() as u64;
        let mut token = BTreeMap::new();
        for output in outputs {
            *token.entry(bucket_of(1_600_000 / output)).or_default() += output;
        }
        crate::UsagePace {
            of: of.to_owned(),
            paced: crate::Paced {
                answers,
                first_us: answers * 400_000,
                written_us: answers * 1_600_000,
                ours_us: answers * 500_000,
                output: outputs.iter().sum(),
                spread: Later(crate::PacedSpread {
                    first: [(bucket_of(400_000), answers)].into(),
                    token,
                    ours: [(bucket_of(500_000), answers)].into(),
                }),
            },
        }
    };
    assert_eq!(paces, [of("m1 ab", &[100, 60]), of("m1 cd", &[7])]);
}

const DAY: u64 = 24 * HOUR;

fn costs(ctx: &ExecCtx, model: &str, from: u64) {
    let row = ModelPrice {
        provider: "p".into(),
        model: model.into(),
        from,
        price: Price::default(),
        source: "https://example.com/pricing".into(),
        by: Principal::Account(1),
        set_at: 0,
    };
    PRICES.put(ctx, &(row.provider.clone(), row.model.clone(), from), &row);
}

/// A row's first hour, whose and of which model it is, its input and its calls.
type Told = (u64, u64, String, u64, u64);

fn told(rows: Vec<hours::UsageHour>) -> Vec<Told> {
    let told = rows.into_iter().map(|row| {
        let summed = row.summed;
        let hour = row.hour / HOUR;
        (hour, row.agent, row.model, summed.usage.input, summed.calls)
    });
    told.collect()
}

#[test]
fn a_stretch_sums_its_hours_and_is_parted_only_where_the_price_of_a_model_changes() {
    let host = MockHost::default();
    let ctx = host.exec(MockHost::env(crate::PROGRAM));
    for (agent, hour, model, input) in [
        (21, 5, "m1", 1),
        (21, 6, "m1", 2),
        (22, 6, "m2", 4),
        (21, 28, "m1", 8),
        (21, 29, "m1", 16),
        (21, 30, "m1", 32),
        (22, 30, "m2", 64),
        (21, 53, "m1", 128),
    ] {
        insert(&ctx, record(agent, 7, hour * HOUR + 1, model, input)).unwrap();
    }
    let read = |from: u64, to: u64| {
        let page = by_stretch(&ctx, from, to, DAY, &PageRequest::default()).unwrap();
        assert!(page.next.is_none());
        told(page.items)
    };
    let row =
        |hour, agent, model: &str, input, calls| (hour, agent, model.to_owned(), input, calls);
    let (from, to) = (5 * HOUR, 54 * HOUR);
    let by_the_day = [
        row(5, 21, "m1", 11, 3),
        row(6, 22, "m2", 4, 1),
        row(29, 21, "m1", 48, 2),
        row(30, 22, "m2", 64, 1),
        row(53, 21, "m1", 128, 1),
    ];
    assert_eq!(read(from, to), by_the_day, "days from the hour of `from`");
    for model in ["m1", "m2"] {
        PROVIDERS.put(&ctx, &model.to_owned(), &"p".to_owned());
        costs(&ctx, model, 0);
    }
    assert_eq!(read(from, to), by_the_day, "one price parts nothing");
    costs(&ctx, "m1", 29 * HOUR + 1);
    costs(&ctx, "m1", u64::MAX);
    let parted = [
        row(5, 21, "m1", 11, 3),
        row(6, 22, "m2", 4, 1),
        row(29, 21, "m1", 16, 1),
        row(30, 21, "m1", 32, 1),
        row(30, 22, "m2", 64, 1),
        row(53, 21, "m1", 128, 1),
    ];
    assert_eq!(
        read(from, to),
        parted,
        "an hour costs what held as it began"
    );
    let whole = by_stretch(&ctx, 0, u64::MAX, DAY, &PageRequest::first(2)).unwrap();
    assert_eq!(whole.items.len(), 5, "two days whole: {:?}", whole.items);
}

#[test]
fn a_page_of_stretches_holds_whole_ones_and_the_next_goes_on_from_there() {
    let host = MockHost::default();
    let ctx = host.exec(MockHost::env(crate::PROGRAM));
    for (agent, hour) in [(21, 0), (22, 1), (21, 50), (22, 51)] {
        insert(&ctx, record(agent, 7, hour * HOUR, "m1", 1)).unwrap();
    }
    let hours = |rows: Vec<hours::UsageHour>| -> Vec<u64> {
        rows.into_iter().map(|row| row.hour / HOUR).collect()
    };
    let read = |after, limit| {
        let limit = Some(limit);
        by_stretch(&ctx, 0, 3 * DAY, DAY, &PageRequest { after, limit }).unwrap()
    };
    let first = read(None, 1);
    assert_eq!(hours(first.items), [0, 1]);
    let second = read(first.next, 1);
    assert_eq!(hours(second.items), [0; 0], "a day nothing ran in");
    let third = read(second.next, 1);
    assert_eq!((hours(third.items), third.next), (vec![50, 51], None));
    let every = read(None, u64::MAX);
    assert_eq!((hours(every.items), every.next), (vec![0, 1, 50, 51], None));
    for step in [0, HOUR - 1, HOUR + 1] {
        let refused = by_stretch(&ctx, 0, DAY, step, &PageRequest::default());
        assert!(refused.is_err(), "{step}");
    }
    assert!(by_stretch(&ctx, DAY, 0, DAY, &PageRequest::default()).is_err());
}

#[test]
fn windows_an_earlier_build_kept_by_provider_go_before_the_records_are_walked() {
    let host = MockHost::default();
    let ctx = host.exec(MockHost::env(crate::PROGRAM));
    let kept = UsageRecord {
        event: 1,
        ..record(21, 7, 10, "m1", 100)
    };
    let at = (21, 10, 7, 1);
    EVENTS.put(&ctx, &1);
    RECORDS.put(&ctx, &at, &kept);
    let windows: Map<String, u64> = Map::new("usage/");
    for provider in ["anthropic", "openai"] {
        windows.put(&ctx, &provider.to_owned(), &1);
    }
    assert!(fill_page(&ctx, 64).is_err());
    assert!(stats::fill_page(&ctx, 64).is_err());
    let last = windows_let_go(&ctx, None, 1);
    assert!(last.is_some(), "one of two is left");
    assert!(windows_let_go(&ctx, last, 2).is_none());
    assert!(RECORDS.has(&ctx, &at), "a record stays");
    assert!(!fill_page(&ctx, 64).unwrap());
    assert!(!stats::fill_page(&ctx, 64).unwrap());
}
