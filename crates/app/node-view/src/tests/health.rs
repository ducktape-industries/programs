//! Health history uses head events and keeps one selection across the charts.
use super::*;

fn detail(cx: &TestAppContext) -> String {
    texts_of(cx, "nodes-health-detail").join(" ")
}

fn rendered(cx: &TestAppContext) -> bool {
    cx.reports().iter().any(|tick| tick.rendered)
}

#[test]
fn pointing_along_a_chart_redraws_its_mark_and_keeps_its_lines() {
    let mut cx = TestAppContext::new();
    node(&mut cx);
    respond(&mut cx);
    let nodes = cx.open::<Nodes>();
    cx.run_until_parked();
    cx.simulate_bounds("history-interval-sensor", (300., 400.), (340., 118.));
    point_at(&mut cx, &nodes, 4150);
    assert!(rendered(&cx));
    assert!(
        cx.memos_kept()
            .contains(&"history-interval-drawn".to_owned()),
        "{:?}",
        cx.memos_kept()
    );
}

#[test]
fn a_chart_scrolled_up_or_down_is_not_drawn_anew() {
    let (mut cx, _) = ready();
    cx.simulate_bounds("history-interval-sensor", (300., 400.), (340., 118.));
    assert!(rendered(&cx), "a plot's first bounds draw it");
    cx.simulate_bounds("history-interval-sensor", (300., 120.), (340., 118.));
    assert!(!rendered(&cx), "scrolling moves the plot and nothing in it");
    cx.simulate_bounds("history-interval-sensor", (300., 120.), (280., 118.));
    assert!(rendered(&cx), "a narrower plot draws again");
}

#[test]
fn the_same_selected_block_drives_all_health_values_and_both_layouts() {
    let (mut cx, _) = ready();
    assert!(detail(&cx).contains("Block 4,200 at"));
    assert!(detail(&cx).contains("interval 1000 ms · 0 transactions · 0.00/s"));
    click(&mut cx, "nodes-point-previous");
    assert!(detail(&cx).contains("Block 4,199 at"));
    for title in [
        "Block interval",
        "Transactions per block",
        "Transactions per second",
    ] {
        assert!(cx.has_text(title), "{title}");
    }
    assert!(shows(&cx, "Cadence 1,000 ms"));
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    assert!(
        cx.find("nodes-health").is_none(),
        "the phone opens on the list"
    );
    click(&mut cx, "nodes-network");
    assert!(detail(&cx).contains("Block 4,199 at"));
}

#[test]
fn pointing_at_a_block_picks_it_on_every_chart() {
    let mut cx = TestAppContext::new();
    node(&mut cx);
    respond(&mut cx);
    let nodes = cx.open::<Nodes>();
    cx.run_until_parked();
    point_at(&mut cx, &nodes, 4150);
    assert!(detail(&cx).contains("Block 4,150 at"));
    assert!(shows(&cx, "at 4,150"));
    cx.simulate_focus("history-interval-plot");
    cx.simulate_key_down("history-interval-plot", "right");
    assert!(detail(&cx).contains("Block 4,151 at"));
    cx.simulate_key_down("history-interval-plot", "escape");
    assert!(
        detail(&cx).contains("Block 4,151 at") && !shows(&cx, "peak "),
        "leaving keeps the block picked, on the charts as in the row"
    );
    click(&mut cx, "nodes-history-live");
    assert!(detail(&cx).contains("Block 4,200 at") && shows(&cx, "peak "));
}

fn is_disabled(cx: &TestAppContext, id: &str) -> bool {
    cx.interactivity(id).aria.disabled == Some(true)
}

#[test]
fn a_history_window_stays_put_on_heads_and_can_return_to_the_latest_window() {
    let (mut cx, heads) = ready();
    assert!(shows(&cx, " now"));
    assert!(
        is_disabled(&cx, "nodes-history-newer") && is_disabled(&cx, "nodes-history-live"),
        "nothing is newer than the latest"
    );
    click(&mut cx, "nodes-history-older");
    assert!(!is_disabled(&cx, "nodes-history-newer") && !is_disabled(&cx, "nodes-history-live"));
    assert_eq!(
        cx.host().requests::<ChainFacts>().last().unwrap().before,
        Some(4101)
    );
    assert!(!shows(&cx, " now"), "an older window reads no value as now");
    cx.host().handle::<ChainStatus>(|()| {
        Ok(NodeStatus {
            height: 4300,
            ..status()
        })
    });
    heads.send(head());
    cx.run_until_parked();
    assert!(cx.has_text("Blocks 4,001–4,100"));
    assert!(
        cx.has_text("mean of blocks 4,201–4,300"),
        "what stands under now is read on"
    );
    click(&mut cx, "nodes-history-newer");
    assert_eq!(
        cx.host().requests::<ChainFacts>().last().unwrap().before,
        Some(4201)
    );
    let reads = cx.host().requests::<ChainFacts>().len();
    click(&mut cx, "nodes-history-live");
    assert!(cx.has_text("Blocks 4,201–4,300"));
    assert_eq!(cx.host().requests::<ChainFacts>().len(), reads);
}

#[test]
fn a_refused_older_window_says_so_and_the_latest_still_stands_behind_it() {
    let (mut cx, _) = ready();
    cx.host()
        .refuse::<ChainFacts>("unavailable", "History is not retained.");
    click(&mut cx, "nodes-history-older");
    assert!(cx.has_text("Blocks 4,001–4,100"));
    assert!(cx.has_text("History unavailable: History is not retained."));
    assert!(cx.find("history-interval").is_none());
    cx.host().never::<ChainFacts>();
    click(&mut cx, "nodes-history-retry");
    assert!(cx.has_text("History unavailable: History is not retained."));
    let retry = cx.interactivity("nodes-history-retry");
    assert!(retry.aria.busy && retry.on_click.is_none());
    click(&mut cx, "nodes-history-live");
    assert!(cx.has_text("Blocks 4,101–4,200"));
}

#[test]
fn an_obsolete_held_range_cannot_overwrite_a_newer_selection() {
    let (mut cx, _) = ready();
    cx.host().never::<ChainFacts>();
    click(&mut cx, "nodes-history-older");
    cx.host().handle::<ChainFacts>(|page| Ok(facts(page)));
    click(&mut cx, "nodes-history-live");
    cx.host().answer_held::<ChainFacts>();
    cx.run_until_parked();
    assert!(detail(&cx).contains("Block 4,200 at"));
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
    assert!(detail(&cx).contains("interval unknown · 0 transactions · unknown"));
}

#[test]
fn unavailable_history_is_explicit_and_a_press_under_it_retries_it() {
    let mut cx = TestAppContext::new();
    node(&mut cx);
    cx.host()
        .refuse::<ChainFacts>("unavailable", "History is not retained.");
    respond(&mut cx);
    cx.open::<Nodes>();
    cx.run_until_parked();
    assert!(cx.has_text("History unavailable: History is not retained."));
    cx.host().handle::<ChainFacts>(|page| Ok(facts(page)));
    click(&mut cx, "nodes-history-retry");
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
        ..Default::default()
    });
    cx.run_until_parked();
    cx.host().handle::<ChainStatus>(|()| Ok(status()));
    cx.host().answer_held::<ChainStatus>();
    cx.run_until_parked();
    assert!(cx.has_text("Other network"));
    assert!(detail(&cx).contains("Block 40 at"));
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
        let asked = cx.host().requests::<ChainFacts>().pop().unwrap();
        let unread = match height {
            4201 => 101,
            _ => 2,
        };
        assert_eq!(asked.limit, unread, "only the blocks the window lacks");
        cx.host().handle::<ChainFacts>(|page| Ok(facts(page)));
        cx.host().answer_held::<ChainFacts>();
        cx.host().never::<ChainFacts>();
        cx.run_until_parked();
        assert!(cx.find("nodes-health-detail").is_some(), "height {height}");
        let last = height - 1;
        assert!(cx.has_text(&format!(
            "Blocks {}–{}",
            design::grouped(last - 99),
            design::grouped(last)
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
    assert!(!shows(&cx, "Updating"), "{:?}", cx.texts());
}
