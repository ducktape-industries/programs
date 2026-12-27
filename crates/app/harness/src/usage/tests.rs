use super::*;
use crate::UsageEgress;
use program::MockHost;

fn row() -> ThreadRow {
    ThreadRow {
        id: 7,
        agent: 21,
        manager: 15,
        place: String::new(),
        title: String::new(),
        opened: 1,
        closed: false,
        frames: 0,
        last_input: 0,
        seen: 0,
        last_stop: None,
        asking: crate::Asking::Idle,
        open_calls: 0,
        held: 0,
        sealed: 0,
        base: 1,
        tail_from: 1,
        summary: None,
        context: crate::Context::Measured(0),
        compact_before: None,
        last_height: 1,
        last_time: 0,
    }
}

fn turn(seq: u64, time: u64) -> Frame {
    Frame {
        seq,
        time,
        height: 3,
        body: Body::Turn {
            model: "actual-model".into(),
            config: program::BlobId::Sha256([0; 32]),
            said: ["one", "two"]
                .into_iter()
                .map(|id| Said::ToolUse {
                    id: id.into(),
                    name: "network_query".into(),
                    input: "private input".into(),
                })
                .collect(),
            stop: crate::Stop::ToolUse,
            usage: Usage {
                input: 11,
                output: 7,
                cache_read: 5,
                cache_write: 3,
            },
        },
    }
}

#[test]
fn response_tokens_are_not_multiplied_by_tools_or_reindexing() {
    let host = MockHost::default();
    let ctx = host.exec(MockHost::env(crate::PROGRAM));
    let frame = turn(1, 100);
    recorded(&ctx, &row(), &frame).unwrap();
    recorded(&ctx, &row(), &frame).unwrap();
    let result = read(&ctx, 21, 100, 101, &PageRequest::default()).unwrap();
    assert_eq!(result.records.items.len(), 1);
    let UsageKind::Model {
        usage,
        tools,
        model,
    } = &result.records.items[0].kind
    else {
        panic!()
    };
    assert_eq!(
        *usage,
        Usage {
            input: 11,
            output: 7,
            cache_read: 5,
            cache_write: 3
        }
    );
    assert_eq!(tools.len(), 2);
    assert_eq!(model, "actual-model");
    assert_eq!(result.records.items[0].execution, None);
    assert!(!result.history_complete);
}

#[test]
fn intervals_page_without_lifetime_or_inherited_usage() {
    let host = MockHost::default();
    let ctx = host.exec(MockHost::env(crate::PROGRAM));
    let mut source = row();
    for seq in 1..=3 {
        recorded(&ctx, &source, &turn(seq, seq * 100)).unwrap();
    }
    source.id = 8;
    source.opened = 4;
    recorded(&ctx, &source, &turn(1, 100)).unwrap();
    let first = read(&ctx, 21, 100, 300, &PageRequest::first(1)).unwrap();
    assert_eq!(first.records.items[0].time, 100);
    let next = PageRequest::resume(first.records.next, 1);
    let second = read(&ctx, 21, 100, 300, &next).unwrap();
    assert_eq!(second.records.items[0].time, 200);
    assert!(second.records.next.is_none());
    assert!(read(&ctx, 21, 200, 300, &next).is_err());
    assert!(read(&ctx, 21, 300, 100, &PageRequest::default()).is_err());
    assert!(
        read(&ctx, 21, 300, 300, &PageRequest::default())
            .unwrap()
            .records
            .items
            .is_empty()
    );
}

#[test]
fn summary_tokens_and_historical_duration_stay_unknown() {
    let host = MockHost::default();
    let ctx = host.exec(MockHost::env(crate::PROGRAM));
    let frame = Frame {
        seq: 1,
        height: 3,
        time: 100,
        body: Body::Compaction {
            wire: crate::Wire::AnthropicMessages,
            block: "not a token usage record".into(),
        },
    };
    recorded(&ctx, &row(), &frame).unwrap();
    let record = read(&ctx, 21, 0, 200, &PageRequest::default())
        .unwrap()
        .records
        .items
        .remove(0);
    assert!(matches!(
        record.kind,
        UsageKind::Summary { usage: None, .. }
    ));
    assert_eq!(record.started, None);
    assert_eq!(record.finished, None);
    assert_eq!(record.execution, None);
}

#[test]
fn execution_clock_ends_when_work_finishes_not_when_output_is_delivered() {
    let host = MockHost::default();
    let mut env = MockHost::env(crate::PROGRAM);
    env.time = 100;
    let ctx = host.exec(env.clone());
    tools::started(&ctx, &row(), "one", "egress_tool").unwrap();
    env.time = 160;
    tools::finished(&host.exec(env), &row(), "one", "egress_tool", true).unwrap();
    let frame = Frame {
        seq: 2,
        height: 3,
        time: 200,
        body: Body::Arrived {
            call: "one".into(),
            tool: "egress_tool".into(),
            text: "unposted result".into(),
            failed: true,
        },
    };
    recorded(&ctx, &row(), &frame).unwrap();
    let record = read(&ctx, 21, 0, 201, &PageRequest::default())
        .unwrap()
        .records
        .items
        .remove(0);
    assert_eq!(record.started, Some(100));
    assert_eq!(record.finished, Some(160));
    assert!(matches!(
        record.kind,
        UsageKind::Tool {
            failed: Some(true),
            ..
        }
    ));
}

#[test]
fn egress_has_its_own_time_and_no_duplicated_model_tokens() {
    let host = MockHost::default();
    let mut env = MockHost::env(crate::PROGRAM);
    env.time = 500;
    let ctx = host.exec(env);
    crate::state::THREADS.put(&ctx, &7, &row());
    recorded(&ctx, &row(), &turn(1, 100)).unwrap();
    egress::keep(
        &ctx,
        7,
        "tool",
        UsageEgress {
            service: "pods".into(),
            method: "Post".into(),
            target: "/v1/pods".into(),
            started: 450,
            answered: 500,
            failed: None,
            status: None,
        },
    )
    .unwrap();
    let records = read(&ctx, 21, 500, 501, &PageRequest::default())
        .unwrap()
        .records
        .items;
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].frame, None);
    assert!(matches!(
        &records[0].kind,
        UsageKind::Egress {
            request: UsageEgress { failed: None, .. },
            ..
        }
    ));
    let calls = egress::read(&ctx, 7, "tool".into(), &PageRequest::default()).unwrap();
    assert_eq!(calls.items[0].answered, 500);
    assert!(calls.items[0].status.is_none());
}

#[test]
fn unposted_tool_completion_exists_once_and_later_frames_only_attach_evidence() {
    let host = MockHost::default();
    let mut env = MockHost::env(crate::PROGRAM);
    env.time = 100;
    let ctx = host.exec(env.clone());
    tools::started(&ctx, &row(), "child", "network_call").unwrap();
    env.time = 160;
    let end = host.exec(env.clone());
    tools::finished(&end, &row(), "child", "network_call", false).unwrap();
    let before = read(&end, 21, 0, 1000, &PageRequest::default()).unwrap();
    assert_eq!(before.records.items.len(), 1);
    assert_eq!(before.records.items[0].frame, None);
    assert_eq!(before.records.items[0].started, Some(100));
    assert_eq!(before.records.items[0].finished, Some(160));
    let mut frame = Frame {
        seq: 2,
        height: 3,
        time: 500,
        body: Body::Arrived {
            call: "child".into(),
            tool: "network_call".into(),
            text: "done".into(),
            failed: false,
        },
    };
    recorded(&end, &row(), &frame).unwrap();
    frame.seq = 3;
    recorded(&end, &row(), &frame).unwrap();
    let after = read(&end, 21, 0, 1000, &PageRequest::default()).unwrap();
    assert_eq!(after.records.items.len(), 1);
    assert_eq!(after.records.items[0].time, 100);
    assert_eq!(after.records.items[0].frame, Some(2));
    assert_eq!(after.records.items[0].finished, Some(160));
}

#[test]
fn same_block_copy_cutoff_excludes_inheritance_without_losing_new_work() {
    let host = MockHost::default();
    let ctx = host.exec(MockHost::env(crate::PROGRAM));
    let mut row = row();
    row.opened = 3;
    let inherited_frame = turn(1, 100);
    crate::state::INHERITED_THROUGH.put(&ctx, &row.id, &1);
    assert!(inherited(&ctx, &row, &inherited_frame).unwrap());
    let own = turn(2, 100);
    assert!(!inherited(&ctx, &row, &own).unwrap());
    save(
        &ctx,
        &row,
        &own,
        kind(&ctx, &row, &own).unwrap().unwrap(),
        false,
    )
    .unwrap();
    let report = read(&ctx, 21, 0, 1000, &PageRequest::default()).unwrap();
    assert!(report.records.items[0].attribution_known);
    crate::state::INHERITED_THROUGH.remove(&ctx, &row.id);
    let legacy = turn(3, 100);
    save(
        &ctx,
        &row,
        &legacy,
        kind(&ctx, &row, &legacy).unwrap().unwrap(),
        false,
    )
    .unwrap();
    let report = read(&ctx, 21, 0, 1000, &PageRequest::default()).unwrap();
    assert!(!report.records.items[1].attribution_known);
}

#[test]
fn a_reused_call_refusal_is_not_a_second_execution_or_a_rewritten_success() {
    let host = MockHost::default();
    let ctx = host.exec(MockHost::env(crate::PROGRAM));
    tools::started(&ctx, &row(), "one", "network_call").unwrap();
    tools::finished(&ctx, &row(), "one", "network_call", false).unwrap();
    let frame = Frame {
        seq: 4,
        height: 3,
        time: 100,
        body: Body::Refused {
            call: "one".into(),
            tool: "network_call".into(),
            problem: "already ran".into(),
        },
    };
    recorded(&ctx, &row(), &frame).unwrap();
    let records = read(&ctx, 21, 0, u64::MAX, &PageRequest::default())
        .unwrap()
        .records
        .items;
    assert_eq!(records.len(), 2);
    assert!(records.iter().any(|r| matches!(
        r.kind,
        UsageKind::Tool {
            failed: Some(false),
            ..
        }
    )));
    let refusal = records
        .iter()
        .find(|r| matches!(r.kind, UsageKind::ToolRefusal { .. }))
        .unwrap();
    assert_eq!((refusal.started, refusal.finished), (None, None));
    assert_eq!(refusal.execution, None);
}

#[test]
fn tool_identity_named_summary_does_not_share_the_model_summary_clock() {
    let host = MockHost::default();
    let mut env = MockHost::env(crate::PROGRAM);
    env.time = 100;
    tools::started(&host.exec(env.clone()), &row(), "summary", "network_call").unwrap();
    env.time = 120;
    crate::threads::model_called(&host.exec(env.clone()), 7, "summary");
    env.time = 140;
    crate::threads::model_call_ended(&host.exec(env.clone()), 7, "summary").unwrap();
    env.time = 180;
    let ctx = host.exec(env);
    tools::finished(&ctx, &row(), "summary", "network_call", false).unwrap();
    let records = read(&ctx, 21, 0, 200, &PageRequest::default())
        .unwrap()
        .records
        .items;
    assert_eq!(
        (records[0].started, records[0].finished),
        (Some(100), Some(180))
    );
    assert_eq!(records[0].execution.as_deref(), Some("summary"));
    let clock = crate::threads::clock(&ctx, 7, "summary").unwrap().unwrap();
    assert_eq!(clock.execution.as_deref(), Some("model/1"));
}

fn meter(ctx: &QueryCtx, hour: u64, agent: Option<u64>) -> Vec<crate::MeterRow> {
    crate::meter::read(ctx, hour, agent, &PageRequest::default())
        .unwrap()
        .items
}

#[test]
fn the_meter_adds_each_answer_once_into_its_hour_agent_and_conversation() {
    let host = MockHost::default();
    let ctx = host.exec(MockHost::env(crate::PROGRAM));
    let mut source = row();
    recorded(&ctx, &source, &turn(1, 100)).unwrap();
    recorded(&ctx, &source, &turn(1, 100)).unwrap();
    recorded(&ctx, &source, &turn(2, 3_599_999)).unwrap();
    recorded(&ctx, &source, &turn(3, 3_600_000)).unwrap();
    source.agent = 22;
    source.id = 9;
    recorded(&ctx, &source, &turn(1, 200)).unwrap();
    let hour = meter(&ctx, 0, None);
    assert_eq!(
        hour.iter()
            .map(|row| (row.agent, row.conversation))
            .collect::<Vec<_>>(),
        [(21, 7), (22, 9)]
    );
    assert_eq!(
        hour[0].usage,
        Usage {
            input: 22,
            output: 14,
            cache_read: 10,
            cache_write: 6
        }
    );
    assert_eq!(hour[1].usage.input, 11);
    let own = meter(&ctx, 0, Some(22));
    assert_eq!(own.len(), 1);
    assert_eq!(own[0].conversation, 9);
    let next = meter(&ctx, 1, None);
    assert_eq!(next.len(), 1);
    assert_eq!(next[0].usage.output, 7);
    assert!(meter(&ctx, 2, None).is_empty());
}

#[test]
fn the_meter_pages_and_leaves_out_unattributed_and_unreported_usage() {
    let host = MockHost::default();
    let ctx = host.exec(MockHost::env(crate::PROGRAM));
    let mut source = row();
    for id in 1..=3 {
        source.id = id;
        recorded(&ctx, &source, &turn(1, 100)).unwrap();
    }
    let first = crate::meter::read(&ctx, 0, None, &PageRequest::first(2)).unwrap();
    assert_eq!(first.items.len(), 2);
    let rest = crate::meter::read(&ctx, 0, None, &PageRequest::resume(first.next, 2)).unwrap();
    assert_eq!(rest.items.len(), 1);
    assert_eq!(rest.items[0].conversation, 3);
    assert!(rest.next.is_none());
    let unattributed = UsageRecord {
        agent: 21,
        conversation: 4,
        frame: None,
        event: 0,
        height: 3,
        time: 100,
        started: None,
        finished: None,
        kind: UsageKind::Model {
            model: "m".into(),
            usage: Usage {
                input: 1,
                output: 1,
                cache_read: 1,
                cache_write: 1,
            },
            tools: Vec::new(),
        },
        execution: None,
        attribution_known: false,
    };
    crate::meter::add(&ctx, &unattributed).unwrap();
    let unreported = Frame {
        seq: 2,
        height: 3,
        time: 100,
        body: Body::Compaction {
            wire: crate::Wire::AnthropicMessages,
            block: "summary with no reported usage".into(),
        },
    };
    source.id = 5;
    recorded(&ctx, &source, &unreported).unwrap();
    summary(
        &ctx,
        6,
        1,
        Some("m".into()),
        Some(Usage {
            input: 4,
            output: 2,
            cache_read: 0,
            cache_write: 0,
        }),
    );
    source.id = 6;
    let reported = Frame {
        seq: 1,
        ..unreported
    };
    recorded(&ctx, &source, &reported).unwrap();
    let rows = meter(&ctx, 0, Some(21));
    assert_eq!(
        rows.iter().map(|row| row.conversation).collect::<Vec<_>>(),
        [1, 2, 3, 6]
    );
    assert_eq!(rows[3].usage.input, 4);
}
