//! Slow-block observations share selection, keep absence unknown and survive delayed replies.
use super::*;
use abi::open::Open;
use node_wire::tells::{SlowBlock, SlowBlocksAsk, SlowBlocksPage, SlowestFrame};

fn measured(ask: SlowBlocksAsk) -> Result<SlowBlocksPage, Error> {
    Ok(SlowBlocksPage {
        observed_at_ms: 4200100,
        node_started_at_ms: 4000000,
        node_started_at_height: 4000,
        tip_height: ask.before.unwrap_or(4201) - 1,
        block_time_ms: 1000,
        oldest_remembered: Some(4100),
        blocks: vec![Open::of(&SlowBlock {
            height: ask.before.unwrap_or(4201) - 1,
            total_ms: 2000,
            executing_ms: 700,
            committing_ms: 1000,
            verifying_ms: 200,
            slowest: Some(SlowestFrame {
                ms: 600,
                program: "harness".into(),
                position: 2,
                tx: "abcdef".into(),
            }),
            ..Default::default()
        })],
        next_before: None,
    })
}

fn measuring() -> TestAppContext {
    let mut cx = TestAppContext::new();
    node(&mut cx);
    cx.host().handle::<Tells<tells::SlowBlocks>>(measured);
    respond(&mut cx);
    cx.open::<Nodes>();
    cx.run_until_parked();
    cx
}

fn pick_the_newest(cx: &mut TestAppContext) {
    click(cx, "nodes-point-previous");
    click(cx, "nodes-point-next");
}

#[test]
fn slow_block_phases_and_transaction_follow_the_shared_selection_on_phone() {
    let mut cx = measuring();
    assert!(cx.has_text("Pick a column to see how the connected computer processed it."));
    pick_the_newest(&mut cx);
    let detail = texts_of(&cx, "nodes-processing-detail").join(" ");
    assert!(detail.contains("Height 4,200 · processing 2000 ms"));
    assert!(detail.contains("Committing: 1000 ms"));
    assert!(detail.contains("harness · position 2 · 600 ms abcdef"));
    assert!(cx.find("history-processing").is_some());
    assert_eq!(
        cx.host().requests::<Tells<tells::SlowBlocks>>().last(),
        Some(&SlowBlocksAsk {
            since: 4101,
            before: Some(4201),
            limit: 101,
        })
    );
    cx.host().handle::<ClipboardWrite>(|_| Ok(()));
    click(&mut cx, "nodes-slowest-transaction");
    assert_eq!(cx.host().requests::<ClipboardWrite>(), ["abcdef"]);
    click(&mut cx, "nodes-point-previous");
    assert!(cx.has_text("The connected computer remembers no processing of the column picked."));
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    click(&mut cx, "nodes-network");
    assert!(cx.has_text("Processing · slow ones only"));
    click(&mut cx, "nodes-point-next");
    assert!(
        texts_of(&cx, "nodes-health-detail")
            .join(" ")
            .contains("Height 4,200 at")
    );
    assert!(
        texts_of(&cx, "nodes-processing-detail")
            .join(" ")
            .contains("processing 2000 ms")
    );
}

#[test]
fn older_hosts_do_not_turn_unavailable_processing_into_zero() {
    let (cx, _) = ready();
    assert!(cx.has_text(say!(this_node_does_not_report_slow_blocks)));
    assert!(cx.find("history-processing").is_none());
    assert!(!shows(&cx, "processing 0 ms"));
    assert!(
        texts_of(&cx, "nodes-health-detail")
            .join(" ")
            .contains("Height 4,200 at")
    );
}

#[test]
fn processing_that_was_refused_is_read_again_by_a_press() {
    let (mut cx, _) = ready();
    assert!(
        cx.find("nodes-processing-retry").is_none(),
        "a node that reports none answers no press"
    );
    cx.host()
        .refuse::<Tells<tells::SlowBlocks>>("unavailable", "The node could not be reached.");
    click(&mut cx, "nodes-history-older");
    cx.host().never::<Tells<tells::SlowBlocks>>();
    click(&mut cx, "nodes-processing-retry");
    assert!(shows(&cx, "The node could not be reached."));
    assert!(cx.find("history-interval").is_some(), "the charts stay");
    cx.host().handle::<Tells<tells::SlowBlocks>>(measured);
    cx.host().answer_held::<Tells<tells::SlowBlocks>>();
    cx.run_until_parked();
    assert!(cx.find("history-processing").is_some());
    assert!(cx.find("nodes-processing-retry").is_none());
}

#[test]
fn delayed_processing_finishes_each_live_read_instead_of_being_cancelled_by_heads() {
    let mut cx = TestAppContext::new();
    node(&mut cx);
    cx.host().never::<Tells<tells::SlowBlocks>>();
    let heads = cx.host().stream::<ChainHeads>();
    respond(&mut cx);
    let nodes = cx.open::<Nodes>();
    cx.run_until_parked();
    for height in 4201..=4204 {
        cx.host()
            .handle::<ChainStatus>(move |()| Ok(NodeStatus { height, ..status() }));
        heads.send(head());
        cx.run_until_parked();
        assert_eq!(
            cx.host().requests::<Tells<tells::SlowBlocks>>().len() as u64,
            height - 4200
        );
        cx.host().handle::<Tells<tells::SlowBlocks>>(measured);
        cx.host().answer_held::<Tells<tells::SlowBlocks>>();
        cx.host().never::<Tells<tells::SlowBlocks>>();
        cx.run_until_parked();
        let last = height - 1;
        assert!(cx.has_text(&format!(
            "Heights {}–{}",
            design::grouped(last - 99),
            design::grouped(last)
        )));
        point_at(&mut cx, &nodes, last);
        assert!(
            texts_of(&cx, "nodes-health-detail")
                .join(" ")
                .contains(&format!("Height {} at", design::grouped(last)))
        );
        assert!(
            texts_of(&cx, "nodes-processing-detail")
                .join(" ")
                .contains(&format!("Height {} · processing", design::grouped(last)))
        );
    }
}

#[test]
fn changing_range_discards_the_old_processing_request() {
    let mut cx = measuring();
    cx.host().never::<Tells<tells::SlowBlocks>>();
    click(&mut cx, "nodes-history-older");
    cx.host().handle::<Tells<tells::SlowBlocks>>(measured);
    click(&mut cx, "nodes-history-live");
    cx.host().answer_held::<Tells<tells::SlowBlocks>>();
    cx.run_until_parked();
    pick_the_newest(&mut cx);
    assert!(
        texts_of(&cx, "nodes-processing-detail")
            .join(" ")
            .contains("Height 4,200 · processing")
    );
    assert!(
        texts_of(&cx, "nodes-health-detail")
            .join(" ")
            .contains("Height 4,200 at")
    );
}
