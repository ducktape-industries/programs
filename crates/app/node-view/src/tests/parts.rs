//! Which part of the screen a block draws again.
use super::sections::traffic_page;
use super::*;

fn the_node_is_at(cx: &TestAppContext, height: u64) {
    cx.host()
        .handle::<ChainStatus>(move |()| Ok(NodeStatus { height, ..status() }));
    cx.host().handle::<ChainNetwork>(move |()| Ok(seen(height)));
}

fn assert_drawn(drawn: &BTreeSet<String>, moved: &[&str], rested: &[&str]) {
    for part in moved {
        assert!(drawn.contains(*part), "{part} moved: {drawn:?}");
    }
    for part in rested {
        assert!(!drawn.contains(*part), "{part} rests: {drawn:?}");
    }
}

#[test]
fn a_block_draws_the_rows_whose_words_it_moved_and_no_other() {
    let (mut cx, heads) = ready();
    the_node_is_at(&cx, 4201);
    heads.send(head());
    let moved = [
        "nodes-list",
        "nodes-row-0",
        "nodes-row-1",
        "nodes-status",
        "nodes-strip",
        "nodes-health",
    ];
    let drawn = drawn_until_parked(&mut cx);
    assert_drawn(&drawn, &moved, &["nodes-row-2", "nodes-row-3"]);
}

#[test]
fn an_older_window_rests_while_blocks_land() {
    let (mut cx, heads) = ready();
    click(&mut cx, "nodes-history-older");
    the_node_is_at(&cx, 4201);
    heads.send(head());
    let drawn = drawn_until_parked(&mut cx);
    assert_drawn(&drawn, &["nodes-status"], &["nodes-health"]);
}

#[test]
fn the_vote_rests_while_blocks_land() {
    let mut cx = voting::sheet(&THIS, 2, Vec::new(), Vec::new());
    assert!(cx.find("nodes-vote").is_some());
    let heads = cx.host().stream::<ChainHeads>();
    the_node_is_at(&cx, 4201);
    heads.send(head());
    let drawn = drawn_until_parked(&mut cx);
    assert_drawn(&drawn, &["nodes-status"], &["nodes-vote"]);
}

#[test]
fn a_block_that_moves_only_the_traffic_draws_only_the_traffic() {
    let (mut cx, heads) = ready();
    cx.host().handle::<ChainTraffic>(traffic_page);
    click(&mut cx, "nodes-row-0");
    heads.send(head());
    cx.run_until_parked();
    cx.host().handle::<ChainTraffic>(|ask| {
        let mut page = traffic_page(ask)?;
        page.http.requests += 1;
        Ok(page)
    });
    heads.send(head());
    let rested = ["nodes-list", "nodes-this", "nodes-storage"];
    let drawn = drawn_until_parked(&mut cx);
    assert_drawn(&drawn, &["nodes-traffic"], &rested);
}
