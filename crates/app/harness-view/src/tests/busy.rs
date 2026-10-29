//! A week of an agent's calls: responses, tool runs (some failing), egress (a 503 with each failure),
//! retries and compaction summaries, for the dashboard's renders.
use super::*;

const HOUR_MS: u64 = 3_600_000;

pub(super) fn busy() -> Vec<harness::UsageRecord> {
    let mut records = Vec::new();
    let mut event = 100;
    let mut push = |time: u64, conversation: u64, took: u64, kind: harness::UsageKind| {
        event += 1;
        records.push(harness::UsageRecord {
            agent: SCOUT,
            conversation,
            frame: Some(event),
            event,
            height: 9000 + event,
            time,
            started: Some(time - took),
            finished: Some(time),
            execution: Some(format!("call-{event}")),
            attribution_known: true,
            kind,
        });
    };
    let tool = |name: &str, failed: bool| harness::UsageKind::Tool {
        id: format!("{name}-call"),
        name: name.into(),
        failed: Some(failed),
    };
    for day in 0..7u64 {
        for (slot, hour) in [1u64, 3, 5, 9].into_iter().enumerate() {
            let at = LAST_TIME - day * 24 * HOUR_MS - hour * HOUR_MS;
            let busy = 1 + (day * 3 + slot as u64) % 5;
            let conversation = if slot % 2 == 0 { 7 } else { 3 };
            for turn in 0..busy {
                let time = at + turn * 60_000;
                push(
                    time,
                    conversation,
                    6_000 + 2_500 * ((day + turn) % 7),
                    harness::UsageKind::Model {
                        model: "claude-sonnet-5-5".into(),
                        usage: Usage {
                            input: 400 + 90 * turn,
                            output: 900 + 300 * (turn % 3),
                            cache_read: 52_000 + 4_000 * turn,
                            cache_write: 1_800,
                        },
                        tools: Vec::new(),
                    },
                );
                push(time + 2_000, conversation, 200, tool("files_read", false));
                let fails = (day + turn) % 6 == 5;
                push(
                    time + 9_000,
                    conversation,
                    2_400 + 900 * turn,
                    tool("pod_exec", fails),
                );
                push(
                    time + 9_500,
                    conversation,
                    2_100,
                    harness::UsageKind::Egress {
                        call: "pod_exec-call".into(),
                        request: harness::UsageEgress {
                            service: "pods".into(),
                            method: "POST".into(),
                            target: "/v1/pods/run/exec".into(),
                            started: time + 7_400,
                            answered: time + 9_500,
                            status: Some(if fails { 503 } else { 200 }),
                            failed: Some(fails),
                        },
                    },
                );
                push(time + 11_000, conversation, 400, tool("chat_post", false));
            }
        }
        if day % 3 == 1 {
            let at = LAST_TIME - day * 24 * HOUR_MS - 7 * HOUR_MS;
            push(
                at,
                7,
                0,
                harness::UsageKind::Retry {
                    reason: "overloaded_error".into(),
                },
            );
            push(
                at + 30_000,
                7,
                9_800,
                harness::UsageKind::Summary {
                    model: Some("claude-haiku-4-5".into()),
                    usage: Some(Usage {
                        input: 2_000,
                        output: 800,
                        cache_read: 0,
                        cache_write: 0,
                    }),
                },
            );
        }
    }
    records
}
