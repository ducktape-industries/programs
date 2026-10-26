//! Slow-block observations share selection, keep absence unknown and survive delayed replies.
use super::*;
use view::methods::{
    ChainSlowBlocks, SlowBlock, SlowBlocksAsk, SlowBlocksPage, SlowestTransaction,
};

fn measured(ask: SlowBlocksAsk) -> Result<SlowBlocksPage, Error> {
    Ok(SlowBlocksPage {
        observed_at_ms: 4200100,
        node_started_at_ms: 4000000,
        node_started_at_height: 4000,
        tip_height: ask.before.unwrap_or(4201) - 1,
        block_time_ms: 1000,
        oldest_remembered: Some(4100),
        blocks: vec![SlowBlock {
            height: ask.before.unwrap_or(4201) - 1,
            total_ms: 2000,
            executing_ms: 700,
            committing_ms: 1000,
            verifying_ms: 200,
            slowest: Some(SlowestTransaction {
                ms: 600,
                program: "harness".into(),
                position: 2,
                tx: "abcdef".into(),
            }),
            ..Default::default()
        }],
        next_before: None,
    })
}

#[test]
fn slow_block_phases_and_transaction_follow_the_shared_selection_on_phone() {
    let (mut cx, _) = ready();
    cx.host().handle::<ChainSlowBlocks>(measured);
    cx.simulate_click("nodes-health-refresh");
    cx.run_until_parked();
    let detail = texts_of(&cx, "nodes-processing-detail").join(" ");
    assert!(detail.contains("Block 4200 · processing 2000 ms"));
    assert!(detail.contains("Committing: 1000 ms"));
    assert!(detail.contains("harness · position 2 · 600 ms · abcdef"));
    assert_eq!(
        cx.host().requests::<ChainSlowBlocks>().last(),
        Some(&SlowBlocksAsk {
            since: 4101,
            before: Some(4201),
            limit: 101,
        })
    );
    cx.simulate_click("nodes-point-previous");
    cx.run_until_parked();
    assert!(
        cx.texts()
            .iter()
            .any(|text| text == "No retained processing measurement for the selected block.")
    );
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    assert!(
        cx.texts()
            .iter()
            .any(|text| text.starts_with("Slow-block processing (ms)"))
    );
    cx.simulate_click("nodes-processing-4200");
    cx.run_until_parked();
    assert!(
        texts_of(&cx, "nodes-health-detail")
            .join(" ")
            .contains("Block 4200 at")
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
    assert!(
        cx.texts()
            .iter()
            .any(|text| text.starts_with("Slow-block processing unavailable:"))
    );
    assert!(
        !cx.texts()
            .iter()
            .any(|text| text.contains("processing 0 ms"))
    );
    assert!(
        texts_of(&cx, "nodes-health-detail")
            .join(" ")
            .contains("Block 4200 at")
    );
}

#[test]
fn delayed_processing_finishes_each_live_read_instead_of_being_cancelled_by_heads() {
    let mut cx = TestAppContext::new();
    node(&mut cx);
    cx.host().never::<ChainSlowBlocks>();
    let heads = cx.host().stream::<ChainHeads>();
    respond(&mut cx);
    cx.open::<Nodes>();
    cx.run_until_parked();
    for height in 4201..=4204 {
        cx.host()
            .handle::<ChainStatus>(move |()| Ok(NodeStatus { height, ..status() }));
        heads.send(head());
        cx.run_until_parked();
        assert_eq!(
            cx.host().requests::<ChainSlowBlocks>().len() as u64,
            height - 4200
        );
        cx.host().handle::<ChainSlowBlocks>(measured);
        cx.host().answer_held::<ChainSlowBlocks>();
        cx.host().never::<ChainSlowBlocks>();
        cx.run_until_parked();
        let last = height - 1;
        assert!(cx.has_text(&format!(
            "Blocks {}–{last} · one epoch-sized window · gaps are unknown",
            last - 99
        )));
        cx.simulate_click(&format!("nodes-processing-{last}"));
        cx.run_until_parked();
        assert!(
            texts_of(&cx, "nodes-health-detail")
                .join(" ")
                .contains(&format!("Block {} at", height - 1))
        );
        assert!(
            texts_of(&cx, "nodes-processing-detail")
                .join(" ")
                .contains(&format!("Block {} · processing", height - 1))
        );
    }
}

#[test]
fn changing_range_discards_the_old_processing_request() {
    let (mut cx, _) = ready();
    cx.host().never::<ChainSlowBlocks>();
    cx.simulate_click("nodes-history-older");
    cx.run_until_parked();
    cx.host().handle::<ChainSlowBlocks>(measured);
    cx.simulate_click("nodes-history-live");
    cx.run_until_parked();
    cx.host().answer_held::<ChainSlowBlocks>();
    cx.run_until_parked();
    assert!(
        texts_of(&cx, "nodes-processing-detail")
            .join(" ")
            .contains("Block 4200 · processing")
    );
    assert!(
        texts_of(&cx, "nodes-health-detail")
            .join(" ")
            .contains("Block 4200 at")
    );
}
