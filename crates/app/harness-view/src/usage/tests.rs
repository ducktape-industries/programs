use super::display::{short, took};
use super::*;

#[test]
fn a_range_splits_into_at_most_a_month_of_columns_on_whole_hours() {
    let day = Interval { from: 0, to: DAY };
    assert_eq!(day.step(), HOUR);
    assert_eq!(
        Interval {
            from: 0,
            to: 7 * DAY
        }
        .step(),
        6 * HOUR
    );
    assert_eq!(
        Interval {
            from: 0,
            to: 30 * DAY
        }
        .step(),
        DAY
    );
    assert_eq!(
        Interval {
            from: 0,
            to: 90 * DAY
        }
        .step(),
        7 * DAY
    );
    assert_eq!(
        Interval {
            from: 7 * DAY,
            to: 14 * DAY
        }
        .before(),
        Interval {
            from: 0,
            to: 7 * DAY
        }
    );
}

#[test]
fn a_span_ends_at_the_hour_after_now() {
    let now = 10 * DAY + HOUR / 2;
    assert_eq!(
        ending(Span::Day, now),
        Some(Interval {
            from: 9 * DAY + HOUR,
            to: 10 * DAY + HOUR
        })
    );
    assert_eq!(ending(Span::Custom, now), None);
    assert_eq!(ending(Span::Day, 0), None, "no head yet, no range");
}

#[test]
fn figures_read_short() {
    assert_eq!(short(9_999), "9,999");
    assert_eq!(short(152_000), "152K");
    assert_eq!(short(3_550_000), "3.55M");
    assert_eq!(took(850), "850 ms");
    assert_eq!(took(39_400), "39.4s");
    assert_eq!(took(29 * 60_000), "29m");
}

fn spent(tokens: u64, conversation: u64) -> UsageStatRow {
    let mut stat = UsageStat::default();
    stat.usage.input = tokens;
    UsageStatRow {
        start: 0,
        facet: UsageFacet::Conversation { conversation },
        stat,
    }
}

fn shown(ranked: &Ranked) -> Vec<(u64, u64)> {
    let rows = ranked.rows.iter().map(|row| match row.facet {
        UsageFacet::Conversation { conversation } => (conversation, row.stat.tokens()),
        _ => panic!("a conversation's row"),
    });
    rows.collect()
}

#[test]
fn a_sum_that_moved_takes_its_rank_and_asks_for_the_table_when_a_row_not_shown_may() {
    let mut ranked = Ranked {
        rows: vec![spent(50, 1), spent(40, 2)],
        more: false,
    };
    assert!(!ranked.rank(spent(45, 3), 3));
    assert_eq!(shown(&ranked), [(1, 50), (3, 45), (2, 40)]);
    assert!(!ranked.rank(spent(60, 4), 3));
    assert_eq!(shown(&ranked), [(4, 60), (1, 50), (3, 45)]);
    assert!(ranked.more, "the row that left is one more to show");
    assert!(!ranked.rank(spent(44, 5), 3), "it ranks below those shown");
    assert_eq!(shown(&ranked), [(4, 60), (1, 50), (3, 45)]);
    assert!(!ranked.rank(spent(70, 3), 3));
    assert_eq!(shown(&ranked), [(3, 70), (4, 60), (1, 50)]);
    assert!(
        ranked.rank(spent(0, 4), 3),
        "a row that went leaves its place to one not shown"
    );
}
