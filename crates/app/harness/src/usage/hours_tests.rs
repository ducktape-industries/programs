use super::hours::{HOUR, by_model, by_thread, fill_page};
use super::*;
use program::MockHost;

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
