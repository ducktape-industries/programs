use super::*;
use harness::{Usage, UsageKind, UsageRecord};

fn record(kind: UsageKind) -> UsageRecord {
    UsageRecord {
        agent: 21,
        conversation: 7,
        frame: None,
        event: 1,
        height: 3,
        time: 100,
        started: None,
        finished: None,
        kind,
        execution: None,
        attribution_known: true,
    }
}

#[test]
fn grouping_does_not_allocate_response_tokens_to_generated_tools() {
    let response = record(UsageKind::Model {
        model: "actual".into(),
        usage: Usage {
            input: 100,
            output: 10,
            cache_read: 5,
            cache_write: 2,
        },
        tools: vec![],
    });
    let tool = record(UsageKind::Tool {
        id: "child".into(),
        name: "network_call".into(),
        failed: Some(false),
    });
    let mut report = Report::new(21, Interval { from: 0, to: 200 });
    report.records = vec![response, tool];
    let groups = report.groups(Group::Kind);
    assert_eq!(groups["Model response"].usage.input, 100);
    assert_eq!(groups["Tool · network_call"].usage.input, 0);
    let total = Report::totals(report.records.iter());
    assert_eq!(
        (total.usage.input, total.responses, total.tools),
        (100, 1, 1)
    );
}

#[test]
fn retry_time_and_unknowns_are_not_silently_lost() {
    let mut retry = record(UsageKind::Retry {
        reason: "attempt".into(),
    });
    retry.started = Some(100);
    retry.finished = Some(140);
    let unknown = record(UsageKind::Retry {
        reason: "old".into(),
    });
    let total = Report::totals([&retry, &unknown].into_iter());
    assert_eq!(
        (total.retries, total.work_ms, total.untimed_work),
        (2, 40, 1)
    );
    retry.attribution_known = false;
    let total = Report::totals([&retry].into_iter());
    assert_eq!((total.events, total.work_ms, total.unattributed), (0, 0, 1));
}

#[test]
fn week_is_monday_utc_and_crosses_calendar_year_without_lifetime_data() {
    let now = millis(NaiveDate::from_ymd_opt(2027, 1, 1).unwrap()).unwrap();
    let range = week(now).unwrap();
    assert_eq!(date(range.from).to_string(), "2026-12-28");
    assert_eq!(date(range.to).to_string(), "2027-01-04");
    assert!(range.from <= now);
    assert!(range.to > now);
}
