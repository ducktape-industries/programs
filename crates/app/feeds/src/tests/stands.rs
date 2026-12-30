//! What stands beside the feeds: the figure of how far one is behind, and the rows of the feeds before.
use figures_trait::Figures as _;

use super::*;
use crate::upgrade::MOVES;

#[test]
fn the_walks_of_an_upgrade_are_listed() {
    moves::listed(PROGRAM, MOVES);
}

#[test]
fn the_rows_of_the_feeds_before_are_cleared_beside_those_of_now() {
    let host = MockHost::default();
    let run = || host.exec(MockHost::env(PROGRAM));
    let of_now = [state::LAST.key(), state::LATE.key(&(7_u64, 1_u64))];
    let before = [
        "last",
        "feeds/1",
        "samples/1",
        "leaving/1",
        "looked",
        "looks/1",
        "handed/1",
        "holds/1",
        "things/1",
        "numbers/1",
        "moved/1",
        "ahead/1",
        "told/1",
        "news/1",
        "recipes/1",
        "at-host/1",
    ];
    for key in of_now.iter().cloned().chain(before.map(Vec::from)) {
        run().set(key, vec![1]);
    }
    moves::walked(run, MOVES);
    for key in &of_now {
        assert!(run().get(key).is_some(), "{key:?}");
    }
    for key in before {
        assert!(run().get(key.as_bytes()).is_none(), "{key}");
    }
}

/// The figure is read where `behind` answers it, by the names an answer has as JSON.
#[test]
fn the_figure_reads_what_behind_answers() {
    let own = Feeds::figures().remove(0);
    let source = own.figure.source;
    let asked: serde_json::Value = serde_json::from_str(&source.query).unwrap();
    assert_eq!(asked["behind"]["page"]["limit"], 500);
    assert_eq!(source.at, "/feeds/items/*/behind");
    assert_eq!(source.thing.as_deref(), Some("/feeds/items/*/name"));
}
