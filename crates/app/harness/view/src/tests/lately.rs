//! The line each agent of the list draws: its calls in each of the last seven days that are over.
use super::*;

const DAY: u64 = 24 * 3_600_000;

fn aged(event: u64, days: u64) -> harness::UsageRecord {
    harness::UsageRecord {
        event,
        time: LAST_TIME - days * DAY,
        ..interval_usage::sample()
    }
}

fn days_asked(cx: &TestAppContext) -> usize {
    let asked = cx.host().requests::<Query<harness::Harness>>().into_iter();
    let of_days = |query: &harness::Query| match query {
        harness::Query::UsageSums { sums, .. } => sums.iter().all(|sum| sum.to - sum.from == DAY),
        _ => false,
    };
    asked.filter(of_days).count()
}

#[test]
fn each_agent_of_the_list_shows_the_calls_of_its_last_seven_days() {
    let net = Net {
        usage: vec![aged(2, 1), aged(3, 1), aged(4, 6), aged(5, 9)],
        ..Net::default()
    };
    let (mut cx, _) = seated(net, EDDY);
    fn has_chart(node: &view::wire::Node) -> bool {
        matches!(node, view::wire::Node::Canvas { .. }) || node.children().iter().any(has_chart)
    }
    let calls = ["3 calls in the last 7 days", "0 calls in the last 7 days"];
    let check = |cx: &TestAppContext| {
        for (agent, count) in [SCOUT, ATLAS].into_iter().zip(calls) {
            let id = format!("agent-{agent}");
            let name = cx
                .interactivity(&id)
                .aria
                .label
                .as_deref()
                .unwrap_or_default();
            assert!(name.contains(count), "{name}");
            let row = written(cx, &id);
            assert!(row.iter().any(|word| word == count), "{row:?}");
            let usage = format!("{id}-lately");
            assert_eq!(has_chart(cx.node(&usage)), agent == SCOUT);
            if agent == SCOUT {
                assert_eq!(cx.interactivity(&usage).aria.label.as_deref(), Some(count));
            }
        }
    };
    check(&cx);
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    check(&cx);
}

#[test]
fn a_block_within_the_hour_reads_no_line_again_and_the_next_hour_reads_them_once() {
    let (mut cx, _) = seated(Net::default(), EDDY);
    let heads = cx.host().stream::<ChainHeads>();
    let mut comes = |height: u64, time: u64| {
        heads.send(Head {
            height,
            time,
            ..Head::default()
        });
        cx.run_until_parked();
        days_asked(&cx)
    };
    let first = comes(9011, NOW + 1_000);
    assert_eq!(comes(9012, NOW + 2_000), first);
    assert_eq!(comes(9013, NOW + 3_600_000), first + 1);
}
