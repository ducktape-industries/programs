//! Health history uses head events and keeps one selection across the charts.
use super::*;

#[test]
fn the_same_selected_block_drives_all_health_values_and_both_layouts() {
    let (mut cx, _) = ready();
    let detail = texts_of(&cx, "nodes-health-detail").join(" ");
    assert!(detail.contains("Block 4200 at"));
    assert!(detail.contains("interval 1000 ms · 0 transactions · 0.00/s"));
    cx.simulate_click("nodes-point-previous");
    cx.run_until_parked();
    assert!(
        texts_of(&cx, "nodes-health-detail")
            .join(" ")
            .contains("Block 4199 at")
    );
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    assert!(
        texts_of(&cx, "nodes-health-detail")
            .join(" ")
            .contains("Block 4199 at")
    );
    for title in [
        "Block interval (ms)",
        "Transactions per block",
        "Transactions per second",
    ] {
        assert!(cx.texts().iter().any(|text| text.starts_with(title)));
    }
}

#[test]
fn a_history_window_stays_put_on_heads_and_can_return_to_the_latest_window() {
    let (mut cx, heads) = ready();
    cx.simulate_click("nodes-history-older");
    cx.run_until_parked();
    assert_eq!(
        cx.host().requests::<ChainFacts>().last().unwrap().before,
        Some(4101)
    );
    let reads = cx.host().requests::<ChainFacts>().len();
    cx.host().handle::<ChainStatus>(|()| {
        Ok(NodeStatus {
            height: 4300,
            ..status()
        })
    });
    heads.send(head());
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<ChainFacts>().len(), reads);
    cx.simulate_click("nodes-history-newer");
    cx.run_until_parked();
    assert_eq!(
        cx.host().requests::<ChainFacts>().last().unwrap().before,
        Some(4201)
    );
    cx.simulate_click("nodes-history-live");
    cx.run_until_parked();
    assert_eq!(
        cx.host().requests::<ChainFacts>().last().unwrap().before,
        Some(4301)
    );
}

#[test]
fn an_obsolete_held_range_cannot_overwrite_a_newer_selection() {
    let (mut cx, _) = ready();
    cx.host().never::<ChainFacts>();
    cx.simulate_click("nodes-history-older");
    cx.run_until_parked();
    cx.host().handle::<ChainFacts>(|page| Ok(facts(page)));
    cx.simulate_click("nodes-history-live");
    cx.run_until_parked();
    cx.host().answer_held::<ChainFacts>();
    cx.run_until_parked();
    assert!(
        texts_of(&cx, "nodes-health-detail")
            .join(" ")
            .contains("Block 4200 at")
    );
}

#[test]
fn a_missing_predecessor_is_unknown_not_zero_throughput() {
    let mut cx = TestAppContext::new();
    node(&mut cx);
    cx.host().handle::<ChainFacts>(|page| {
        let mut page = facts(page);
        page.blocks.retain(|point| point.height != 4199);
        Ok(page)
    });
    respond(&mut cx);
    cx.open::<Nodes>();
    cx.run_until_parked();
    let detail = texts_of(&cx, "nodes-health-detail").join(" ");
    assert!(detail.contains("interval unknown · 0 transactions · unknown"));
}

#[test]
fn unavailable_history_is_explicit_and_refresh_retries_it() {
    let mut cx = TestAppContext::new();
    node(&mut cx);
    cx.host()
        .refuse::<ChainFacts>("unavailable", "History is not retained.");
    respond(&mut cx);
    cx.open::<Nodes>();
    cx.run_until_parked();
    assert!(cx.has_text("History unavailable: History is not retained."));
    cx.host().handle::<ChainFacts>(|page| Ok(facts(page)));
    cx.simulate_click("nodes-health-refresh");
    cx.run_until_parked();
    assert!(cx.find("nodes-health-detail").is_some());
    assert!(cx.host().requests::<view::methods::ClockTicks>().is_empty());
}

#[test]
fn an_old_network_status_cannot_replace_the_new_networks_history() {
    let (mut cx, heads) = ready();
    cx.host().never::<ChainStatus>();
    heads.send(head());
    cx.run_until_parked();
    cx.host().handle::<ChainStatus>(|()| {
        Ok(NodeStatus {
            chain_id: "Other network".into(),
            height: 40,
            ..status()
        })
    });
    cx.host().stream::<HostSession>().send(Session {
        connected: true,
        chain_id: "Other network".into(),
        signer: String::new(),
        account: None,
        endpoint: String::new(),
    });
    cx.run_until_parked();
    cx.host().handle::<ChainStatus>(|()| Ok(status()));
    cx.host().answer_held::<ChainStatus>();
    cx.run_until_parked();
    assert!(cx.has_text("Other network"));
    assert!(
        texts_of(&cx, "nodes-health-detail")
            .join(" ")
            .contains("Block 40 at")
    );
}

#[test]
fn heads_do_not_lose_a_refresh_while_a_status_read_is_pending() {
    let (mut cx, heads) = ready();
    let before = cx.host().requests::<ChainStatus>().len();
    cx.host().never::<ChainStatus>();
    for _ in 0..3 {
        heads.send(head());
    }
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<ChainStatus>().len(), before + 1);
    cx.host().handle::<ChainStatus>(|()| {
        Ok(NodeStatus {
            height: 4300,
            ..status()
        })
    });
    cx.host().answer_held::<ChainStatus>();
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<ChainStatus>().len(), before + 2);
    assert_eq!(
        cx.host().requests::<ChainFacts>().last().unwrap().before,
        Some(4301)
    );
}

#[test]
fn successful_live_reads_progress_even_when_each_answer_arrives_after_the_next_head() {
    let mut cx = TestAppContext::new();
    node(&mut cx);
    cx.host().never::<ChainFacts>();
    let heads = cx.host().stream::<ChainHeads>();
    respond(&mut cx);
    cx.open::<Nodes>();
    cx.run_until_parked();
    for height in 4201..=4206 {
        cx.host()
            .handle::<ChainStatus>(move |()| Ok(NodeStatus { height, ..status() }));
        heads.send(head());
        cx.run_until_parked();
        assert_eq!(
            cx.host().requests::<ChainFacts>().len() as u64,
            height - 4200
        );
        cx.host().handle::<ChainFacts>(|page| Ok(facts(page)));
        cx.host().answer_held::<ChainFacts>();
        cx.host().never::<ChainFacts>();
        cx.run_until_parked();
        assert!(cx.find("nodes-health-detail").is_some(), "height {height}");
        let last = height - 1;
        assert!(cx.has_text(&format!(
            "Blocks {}–{last} · one epoch-sized window · gaps are unknown",
            last - 99
        )));
    }
}

#[test]
fn a_reread_after_a_head_keeps_the_history_without_a_passing_line() {
    let (mut cx, heads) = ready();
    cx.host().never::<ChainFacts>();
    cx.host().handle::<ChainStatus>(|()| {
        Ok(NodeStatus {
            height: 4300,
            ..status()
        })
    });
    heads.send(head());
    cx.run_until_parked();
    assert_eq!(
        cx.host().requests::<ChainFacts>().last().unwrap().before,
        Some(4301)
    );
    assert!(
        !cx.texts().iter().any(|text| text.contains("Updating")),
        "{:?}",
        cx.texts()
    );
}
