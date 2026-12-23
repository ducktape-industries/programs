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

fn said(cx: &TestAppContext, agent: u64) -> Option<String> {
    let line = cx.interactivity(&format!("agent-{agent}-lately"));
    line.aria.label.as_ref().map(ToString::to_string)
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
    let shown = |cx: &TestAppContext| [SCOUT, ATLAS].map(|agent| said(cx, agent));
    let calls = ["3 calls in the last 7 days", "0 calls in the last 7 days"];
    assert_eq!(shown(&cx), calls.map(|calls| Some(calls.to_owned())));
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    assert_eq!(shown(&cx), calls.map(|calls| Some(calls.to_owned())));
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
