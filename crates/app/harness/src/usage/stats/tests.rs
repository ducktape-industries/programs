use super::*;
use crate::usage::insert;
use crate::{Timing, Usage, UsageCause, UsageKind};
use program::{MockHost, Work};

pub(in crate::usage) fn model(
    agent: u64,
    conversation: u64,
    time: u64,
    input: u64,
    took: Option<u64>,
) -> UsageRecord {
    UsageRecord {
        agent,
        conversation,
        frame: None,
        event: 0,
        height: 1,
        time,
        started: took.map(|took| time - took),
        finished: took.map(|_| time),
        kind: UsageKind::Model {
            model: "m1".into(),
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

pub(in crate::usage) fn tool(
    time: u64,
    failed: Option<bool>,
    finished: Option<u64>,
) -> UsageRecord {
    UsageRecord {
        started: Some(time),
        finished,
        kind: UsageKind::Tool {
            id: "call".into(),
            name: "pod_exec".into(),
            failed,
        },
        ..model(21, 7, time, 0, None)
    }
}

fn sums(ctx: &program::ExecCtx, from: u64, to: u64, facets: UsageFacets) -> Vec<UsageStatRow> {
    read(ctx, 21, from, to, facets, None, &PageRequest::every())
        .unwrap()
        .rows
        .items
}

fn whole(ctx: &program::ExecCtx, from: u64, to: u64) -> UsageStat {
    sums(ctx, from, to, UsageFacets::Whole)
        .pop()
        .map(|row| row.stat)
        .unwrap_or_default()
}

fn by_agent_pages(ctx: &program::ExecCtx, from: u64, to: u64, limit: u64) -> Vec<Vec<(u64, u64)>> {
    let mut pages = Vec::new();
    let mut after = None;
    loop {
        let page = PageRequest {
            after,
            limit: Some(limit),
        };
        let read = by_agent(ctx, from, to, &page).unwrap();
        assert!(read.complete, "no records older than the stats");
        let rows = read.rows.items.iter();
        pages.push(rows.map(|row| (row.agent, row.stat.usage.input)).collect());
        match read.rows.next {
            None => return pages,
            next => after = next,
        }
    }
}

#[test]
fn by_agent_sums_each_agent_over_the_range_a_page_of_agents_at_a_time() {
    let host = MockHost::default();
    let ctx = host.exec(MockHost::env(crate::PROGRAM));
    crate::usage::COMPLETE.put(&ctx, &true);
    FILL_DONE.put(&ctx, &true);
    insert(&ctx, model(21, 7, DAY + HOUR, 10, None)).unwrap();
    insert(&ctx, model(21, 8, 2 * DAY + HOUR, 20, None)).unwrap();
    insert(&ctx, model(22, 9, 3 * DAY, 40, None)).unwrap();
    insert(&ctx, model(23, 4, DAY + 2 * HOUR, 80, None)).unwrap();
    insert(&ctx, model(u64::MAX, 5, DAY, 160, None)).unwrap();
    assert_eq!(
        by_agent_pages(&ctx, DAY, 3 * DAY, 10),
        [vec![(21, 30), (23, 80), (u64::MAX, 160)]],
        "agent 22 spent nothing in the range"
    );
    assert_eq!(
        by_agent_pages(&ctx, DAY, 3 * DAY, 2),
        [vec![(21, 30)], vec![(23, 80), (u64::MAX, 160)]],
        "a page walks two agents, one of them empty"
    );
    assert_eq!(
        by_agent_pages(&ctx, 0, 4 * DAY, 4),
        [vec![(21, 30), (22, 40), (23, 80), (u64::MAX, 160)]]
    );
    assert_eq!(by_agent_pages(&ctx, 5 * DAY, 6 * DAY, 4), [Vec::new()]);
}

#[test]
fn a_sum_of_all_an_agent_did_reads_a_day_of_hours_in_as_many_scans_as_two() {
    let host = MockHost::default();
    let ctx = host.exec(MockHost::env(crate::PROGRAM));
    for hour in 1..24 {
        insert(&ctx, model(21, 7, DAY + hour * HOUR, 10, None)).unwrap();
    }
    insert(&ctx, model(21, 7, 2 * DAY, 10, None)).unwrap();
    let summed = |hours: u64| {
        let asked = UsageSum {
            agent: 21,
            facet: UsageFacet::Whole,
            from: DAY + HOUR,
            to: DAY + (1 + hours) * HOUR,
        };
        host.borrow_mut().work = Work::default();
        let stat = sum(&ctx, &asked).unwrap();
        (stat.usage.input, host.borrow().work.scans)
    };
    let ((two, few), (all, many)) = (summed(2), summed(23));
    assert_eq!((two, all), (20, 230));
    assert_eq!(few, many);
}

#[test]
fn a_quantile_reads_within_a_slot_of_the_durations_counted() {
    let mut timing = Timing::default();
    for ms in 1..=1000 {
        timing.count(ms, true);
    }
    let p50 = timing.quantile(500).unwrap();
    let p95 = timing.quantile(950).unwrap();
    assert!((470..=530).contains(&p50), "p50 {p50}");
    assert!((900..=1000).contains(&p95), "p95 {p95}");
    assert_eq!(Timing::default().quantile(500), None);
    for ms in 1..=1000 {
        timing.count(ms, false);
    }
    assert_eq!(
        timing,
        Timing::default(),
        "taking every duration back empties it"
    );
}

#[test]
fn a_range_sums_its_edge_hours_and_whole_days_once_each() {
    let host = MockHost::default();
    let ctx = host.exec(MockHost::env(crate::PROGRAM));
    insert(&ctx, model(21, 7, DAY - HOUR / 2, 10, Some(2_000))).unwrap();
    insert(&ctx, model(21, 8, DAY + 12 * HOUR, 20, Some(4_000))).unwrap();
    insert(&ctx, model(21, 7, 2 * DAY + HOUR / 2, 40, None)).unwrap();
    insert(&ctx, model(22, 9, DAY + 12 * HOUR, 80, None)).unwrap();
    let all = whole(&ctx, DAY - HOUR + 1, 2 * DAY + HOUR);
    assert_eq!((all.responses, all.usage.input), (3, 70));
    assert_eq!(all.response_time.count, 2);
    let middle = whole(&ctx, DAY, 2 * DAY);
    assert_eq!((middle.responses, middle.usage.input), (1, 20));
    let conversations: Vec<(UsageFacet, u64)> = sums(&ctx, 0, 3 * DAY, UsageFacets::Conversations)
        .into_iter()
        .map(|row| (row.facet, row.stat.usage.input))
        .collect();
    assert_eq!(
        conversations,
        [
            (UsageFacet::Conversation { conversation: 7 }, 50),
            (UsageFacet::Conversation { conversation: 8 }, 20),
        ],
        "the most tokens first, one agent's only"
    );
    let series: Vec<(u64, u64)> = read(
        &ctx,
        21,
        DAY - HOUR,
        3 * DAY,
        UsageFacets::Whole,
        Some(DAY),
        &PageRequest::every(),
    )
    .unwrap()
    .rows
    .items
    .into_iter()
    .map(|row| (row.start, row.stat.responses))
    .collect();
    assert_eq!(series, [(DAY - HOUR, 2), (2 * DAY - HOUR, 1)]);
    let mut pages = Vec::new();
    let mut after = None;
    loop {
        let page = read(
            &ctx,
            21,
            0,
            3 * DAY,
            UsageFacets::Whole,
            Some(DAY),
            &PageRequest::resume(after, 1),
        )
        .unwrap()
        .rows;
        pages.push(
            page.items
                .iter()
                .map(|row| (row.start, row.stat.responses))
                .collect::<Vec<_>>(),
        );
        match page.next {
            Some(next) => after = Some(next),
            None => break,
        }
    }
    assert_eq!(
        pages,
        [vec![(0, 1)], vec![(DAY, 1)], vec![(2 * DAY, 1)]],
        "a page holds its limit of buckets, a whole day read from its day sum"
    );
    assert!(
        read(
            &ctx,
            21,
            0,
            DAY,
            UsageFacets::Whole,
            Some(HOUR / 2),
            &PageRequest::every()
        )
        .is_err()
    );
}

#[test]
fn a_page_of_buckets_ends_once_their_rows_spend_what_a_page_may_and_the_next_goes_on() {
    let host = MockHost::default();
    let ctx = host.exec(MockHost::env(crate::PROGRAM));
    for hour in 0..3 {
        for conversation in 0..2_000 {
            let (family, name) = named(&UsageFacet::Conversation { conversation });
            let key = (21, (HOURLY, family.family()), hour * HOUR, name);
            STATS.put(&ctx, &key, &UsageStat::default());
        }
    }
    let page = |after| {
        let page = PageRequest::resume(after, 10);
        let facets = UsageFacets::Conversations;
        let read = read(&ctx, 21, 0, 3 * HOUR, facets, Some(HOUR), &page);
        read.unwrap().rows
    };
    let hours = |rows: &[UsageStatRow]| -> Vec<u64> {
        let mut hours: Vec<u64> = rows.iter().map(|row| row.start / HOUR).collect();
        hours.dedup();
        hours
    };
    let first = page(None);
    assert_eq!(hours(&first.items), [0, 1]);
    let rest = page(first.next);
    assert_eq!((hours(&rest.items), rest.next), (vec![2], None));
}

#[test]
fn a_sum_of_hours_that_have_not_come_is_refused_as_the_calls_of_them_are() {
    let host = MockHost::default();
    let ctx = host.exec(MockHost::env(crate::PROGRAM));
    let from = ctx.env().time + 2 * HOUR;
    let ahead = UsageSum {
        agent: 21,
        facet: UsageFacet::Whole,
        from,
        to: from + HOUR,
    };
    let refused = asked(&ctx, &[ahead], &PageRequest::every()).unwrap_err();
    assert!(refused.message.contains("has not come"), "{refused:?}");
}

#[test]
fn a_tool_that_finishes_moves_its_counts_to_its_outcome_and_reason() {
    let host = MockHost::default();
    let ctx = host.exec(MockHost::env(crate::PROGRAM));
    insert(&ctx, tool(HOUR, None, None)).unwrap();
    let saved = RECORDS
        .scan(&ctx, program::Range::prefix(RECORDS.key(&())))
        .unwrap();
    let before = saved[0].1.clone();
    let after = UsageRecord {
        finished: Some(HOUR + 3_000),
        kind: UsageKind::Tool {
            id: "call".into(),
            name: "pod_exec".into(),
            failed: Some(true),
        },
        ..before.clone()
    };
    changed(&ctx, &before, &after).unwrap();
    let tools = sums(&ctx, 0, DAY, UsageFacets::Tools);
    assert_eq!(tools.len(), 1);
    let stat = &tools[0].stat;
    assert_eq!(
        (
            stat.tool_runs,
            stat.tool_failed,
            stat.tool_outcome_unknown,
            stat.run_time.count
        ),
        (1, 1, 0, 1)
    );
    let reasons = sums(&ctx, 0, DAY, UsageFacets::Reasons);
    assert_eq!(
        reasons
            .iter()
            .map(|row| row.facet.clone())
            .collect::<Vec<_>>(),
        [UsageFacet::Reason {
            cause: UsageCause::ToolFailed,
            reason: String::new(),
            place: "pod_exec".into(),
        }]
    );
}

#[test]
fn a_fill_counts_older_records_once_and_a_change_waits_for_it() {
    let host = MockHost::default();
    let ctx = host.exec(MockHost::env(crate::PROGRAM));
    let older = UsageRecord {
        event: 1,
        ..tool(10, None, None)
    };
    let oldest = UsageRecord {
        event: 2,
        ..model(21, 7, 20, 100, None)
    };
    EVENTS.put(&ctx, &2);
    RECORDS.put(&ctx, &(21, 10, 7, 1), &older);
    RECORDS.put(&ctx, &(21, 20, 7, 2), &oldest);
    insert(&ctx, model(21, 7, HOUR, 10, None)).unwrap();
    let finished = UsageRecord {
        kind: UsageKind::Tool {
            id: "call".into(),
            name: "pod_exec".into(),
            failed: Some(false),
        },
        finished: Some(500),
        ..older.clone()
    };
    changed(&ctx, &older, &finished).unwrap();
    assert_eq!(
        whole(&ctx, 0, DAY).tool_runs,
        0,
        "a change to an uncounted record waits for the fill"
    );
    RECORDS.put(&ctx, &(21, 10, 7, 1), &finished);
    assert!(fill_page(&ctx, 2).unwrap());
    assert!(!fill_page(&ctx, 2).unwrap());
    assert!(!fill_page(&ctx, 2).unwrap(), "a finished fill adds nothing");
    let all = whole(&ctx, 0, DAY);
    assert_eq!(
        (
            all.responses,
            all.usage.input,
            all.tool_runs,
            all.tool_outcome_unknown
        ),
        (2, 110, 1, 0)
    );
    let refailed = UsageRecord {
        kind: UsageKind::Tool {
            id: "call".into(),
            name: "pod_exec".into(),
            failed: Some(true),
        },
        ..finished.clone()
    };
    changed(&ctx, &finished, &refailed).unwrap();
    assert_eq!(
        whole(&ctx, 0, DAY).tool_failed,
        1,
        "a counted record's change moves its counts"
    );
    let stats = read(
        &ctx,
        21,
        0,
        DAY,
        UsageFacets::Whole,
        None,
        &PageRequest::every(),
    );
    assert!(
        !stats.unwrap().complete,
        "history still being indexed is not complete"
    );
}

#[test]
fn calls_walk_newest_first_and_keep_one_facet() {
    let host = MockHost::default();
    let ctx = host.exec(MockHost::env(crate::PROGRAM));
    insert(&ctx, model(21, 7, 10, 1, None)).unwrap();
    insert(&ctx, tool(20, Some(false), Some(30))).unwrap();
    insert(&ctx, model(21, 8, 40, 2, None)).unwrap();
    let first = calls(&ctx, 21, 0, DAY, None, &PageRequest::first(2)).unwrap();
    let times: Vec<u64> = first
        .records
        .items
        .iter()
        .map(|record| record.time)
        .collect();
    assert_eq!(times, [40, 20]);
    let rest = calls(
        &ctx,
        21,
        0,
        DAY,
        None,
        &PageRequest::resume(first.records.next, 2),
    )
    .unwrap();
    assert_eq!(
        rest.records
            .items
            .iter()
            .map(|record| record.time)
            .collect::<Vec<_>>(),
        [10]
    );
    assert!(rest.records.next.is_none());
    let seven = Some(UsageFacet::Conversation { conversation: 7 });
    let kept = calls(&ctx, 21, 0, DAY, seven, &PageRequest::first(2)).unwrap();
    assert_eq!(
        kept.records
            .items
            .iter()
            .map(|record| record.time)
            .collect::<Vec<_>>(),
        [20]
    );
    assert!(
        kept.records.next.is_some(),
        "a page walks limit records and resumes after them"
    );
}

#[test]
fn a_sum_named_alone_equals_the_row_of_its_range_and_its_hours_name_what_was_used() {
    let host = MockHost::default();
    let ctx = host.exec(MockHost::env(crate::PROGRAM));
    for (conversation, time) in [
        (7, HOUR),
        (7, DAY - 1),
        (8, DAY + HOUR),
        (7, 2 * DAY + 3 * HOUR),
        (9, 5 * DAY),
    ] {
        insert(&ctx, model(21, conversation, time, time / HOUR + 1, None)).unwrap();
    }
    let (from, to) = (HOUR / 2, 5 * DAY + 2 * HOUR);
    let named = |facet: UsageFacet| UsageSum {
        agent: 21,
        facet,
        from,
        to,
    };
    let conversation = |conversation| UsageFacet::Conversation { conversation };
    let nothing = conversation(12);
    let mut expected = Vec::new();
    for facets in [UsageFacets::Whole, UsageFacets::Conversations] {
        expected.extend(sums(&ctx, from, to, facets));
    }
    let mut asks: Vec<UsageSum> = (expected.iter())
        .map(|row| named(row.facet.clone()))
        .collect();
    asks.push(named(nothing.clone()));
    expected.push(UsageStatRow {
        start: 0,
        facet: nothing,
        stat: UsageStat::default(),
    });
    let (mut read, mut after) = (Vec::new(), None);
    loop {
        let page = asked(&ctx, &asks, &PageRequest::resume(after, 2)).unwrap();
        read.extend(page.rows.items);
        match page.rows.next {
            Some(next) => after = Some(next),
            None => break,
        }
    }
    assert_eq!(read, expected);

    let names = |after: Option<&UsageFacet>, limit| {
        names(
            &ctx,
            21,
            (from, to),
            UsageFacets::Conversations,
            after,
            limit,
        )
        .unwrap()
    };
    let first = names(None, Some(2));
    assert_eq!(first.facets, [conversation(7), conversation(8)]);
    assert_eq!(first.next, Some(conversation(8)));
    let rest = names(first.next.as_ref(), Some(2));
    assert_eq!((rest.facets, rest.next), (vec![conversation(9)], None));
}
