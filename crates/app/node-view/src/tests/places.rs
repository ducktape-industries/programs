//! Where what is read already stands while the rest is on its way, and as what was pressed is read.
use super::sections::{serve_storage, traffic_page};
use super::*;
use blobs_contract::Contract as Blobs;
use halo_contract::Contract as Halo;
use view::methods::HostRoute;
use view::testing::laid::{Place, laid};

const LIST: f32 = 300.;
const PANE: f32 = 900.;
const PHONE: f32 = 390.;
/// What stands on this node's page under its figures and the votes on it, from the top.
const UNDER: [&str; 3] = ["nodes-traffic", "nodes-runs", "nodes-storage"];

fn tops(cx: &TestAppContext) -> [f32; 4] {
    let list = laid(cx.node("nodes-list"), cx.styles(), LIST);
    [0, 1, 2, 3].map(|row| {
        let place = list.place(&format!("nodes-row-{row}"));
        place.expect("a row of the list").top
    })
}

fn in_the_pane(cx: &TestAppContext, key: &str) -> Place {
    let pane = laid(cx.node("nodes-network-pane"), cx.styles(), PANE);
    let place = pane.place(key);
    place.unwrap_or_else(|| panic!("{key} in the network's pane"))
}

fn under(cx: &TestAppContext, width: f32) -> [f32; 3] {
    let pane = laid(cx.node("nodes-pane"), cx.styles(), width);
    UNDER.map(|block| {
        let place = pane.place(block);
        place
            .unwrap_or_else(|| panic!("{block}: {:?}", cx.texts()))
            .top
    })
}

fn opens_the_page_of(cx: &mut TestAppContext, key: &[u8]) {
    let routes = cx.host().stream::<HostRoute>();
    routes.send(format!("node/{}", abi::hex(key)));
    cx.run_until_parked();
}

#[test]
fn no_row_moves_as_the_operators_the_paths_and_the_disk_are_read() {
    let mut cx = TestAppContext::new();
    node(&mut cx);
    respond(&mut cx);
    cx.host().never::<Query<identity::Identity>>();
    cx.host().never::<Tells<tells::Traffic>>();
    cx.host().never::<Tells<tells::Storage>>();
    cx.open::<Nodes>();
    cx.run_until_parked();
    let placed = tops(&cx);
    assert!(!shows(&cx, "operated by") & !shows(&cx, "direct") & !shows(&cx, "80%"));

    let keys = vec![(OTHER.to_vec(), 11)];
    serve_identity(&cx, keys, voting::operators().to_vec());
    cx.host().answer_held::<Query<identity::Identity>>();
    cx.run_until_parked();
    let operated = shows(&cx, "operated by ada (validator vps)");
    assert!(operated, "{:?}", cx.texts());
    assert_eq!(tops(&cx), placed, "the operators");

    cx.host().handle::<Tells<tells::Traffic>>(traffic_page);
    cx.host().answer_held::<Tells<tells::Traffic>>();
    cx.run_until_parked();
    assert!(shows(&cx, "direct"));
    assert_eq!(tops(&cx), placed, "the paths");

    serve_storage(&cx, 0, 0);
    cx.host().answer_held::<Tells<tells::Storage>>();
    cx.run_until_parked();
    assert!(shows(&cx, "80%"));
    assert_eq!(tops(&cx), placed, "the disk");
}

#[test]
fn the_members_come_once_the_status_and_the_votes_are_answered() {
    for touch in [false, true] {
        let mut cx = TestAppContext::new();
        node(&mut cx);
        respond(&mut cx);
        cx.host().never::<ChainStatus>();
        cx.host().never::<Tells<tells::Network>>();
        cx.open::<Nodes>();
        cx.simulate_touch(touch);
        cx.run_until_parked();
        cx.host()
            .handle::<Tells<tells::Network>>(|()| Ok(seen(4200)));
        cx.host().answer_held::<Tells<tells::Network>>();
        cx.run_until_parked();
        assert!(cx.find("nodes-row-0").is_none(), "{:?}", cx.texts());
        assert!(cx.is_reading(say!(reading_members)));
        assert!(
            !cx.has_text(say!(node_this_app_is_connected)),
            "nobody knows yet whose votes"
        );
        cx.host().handle::<ChainStatus>(|()| Ok(status()));
        cx.host().answer_held::<ChainStatus>();
        cx.run_until_parked();
        assert!(cx.find("nodes-row-0").is_some(), "{:?}", cx.texts());
        assert_eq!(cx.find("nodes-summary").is_some(), touch);
    }
}

#[test]
fn a_block_of_the_networks_pane_comes_once_the_one_above_it_is_answered() {
    let mut cx = TestAppContext::new();
    node(&mut cx);
    respond(&mut cx);
    cx.host().never::<Query<Blobs>>();
    cx.host().never::<ChainFacts>();
    cx.open::<Nodes>();
    cx.run_until_parked();
    let storages = in_the_pane(&cx, "nodes-storages").top;
    assert!(cx.find("nodes-health").is_none());

    no_storages(&cx);
    cx.host().answer_held::<Query<Blobs>>();
    cx.run_until_parked();
    let history = in_the_pane(&cx, "nodes-health").top;
    assert_eq!(history, storages, "a network without storages has no block");
    assert!(cx.find("nodes-whole-network").is_none());

    cx.host().handle::<ChainFacts>(|page| Ok(facts(page)));
    cx.host().answer_held::<ChainFacts>();
    cx.run_until_parked();
    assert!(cx.find("block-4200").is_some(), "the strip is drawn");
    assert_eq!(in_the_pane(&cx, "nodes-health").top, history);
    assert!(cx.find("nodes-whole-network").is_some());
}

#[test]
fn a_status_that_is_refused_leaves_no_line_that_says_it_is_read() {
    let mut cx = TestAppContext::new();
    node(&mut cx);
    respond(&mut cx);
    cx.host().refuse::<ChainStatus>("unavailable", "not yet");
    cx.open::<Nodes>();
    cx.run_until_parked();
    assert!(
        !cx.is_reading(say!(reading_node_status)),
        "{:?}",
        cx.texts()
    );
}

#[test]
fn the_votes_on_this_node_come_under_its_figures_and_not_before_them() {
    let mut cx = TestAppContext::new();
    node(&mut cx);
    cx.host().never::<Tells<tells::Storage>>();
    let (mut cx, _) = voting::sheet_over(cx, &THIS, 2, Vec::new());
    click(&mut cx, "nodes-row-0");
    for later in ["nodes-demote", "nodes-storage", "nodes-traffic"] {
        assert!(cx.find(later).is_none(), "{later}");
    }
    serve_storage(&cx, 0, 0);
    cx.host().answer_held::<Tells<tells::Storage>>();
    cx.run_until_parked();
    for later in ["nodes-demote", "nodes-storage", "nodes-traffic"] {
        assert!(cx.find(later).is_some(), "{later}: {:?}", cx.texts());
    }
}

#[test]
fn a_block_of_this_nodes_page_comes_once_the_one_above_it_is_answered() {
    let mut cx = TestAppContext::new();
    node(&mut cx);
    serve_storage(&cx, 0, 0);
    respond(&mut cx);
    cx.host().never::<Tells<tells::Traffic>>();
    cx.open::<Nodes>();
    cx.run_until_parked();
    cx.host().never::<Query<Halo>>();
    click(&mut cx, "nodes-row-0");
    let stand = |cx: &TestAppContext| UNDER.map(|block| cx.find(block).is_some());
    assert_eq!(stand(&cx), [true, false, false], "{:?}", cx.texts());

    cx.host().handle::<Tells<tells::Traffic>>(traffic_page);
    cx.host().answer_held::<Tells<tells::Traffic>>();
    cx.run_until_parked();
    assert_eq!(stand(&cx), [true, true, false], "{:?}", cx.texts());

    no_computers(&cx);
    cx.host().answer_held::<Query<Halo>>();
    cx.run_until_parked();
    assert_eq!(stand(&cx), [true, true, true], "{:?}", cx.texts());
}

#[test]
fn nothing_of_this_nodes_page_moves_as_what_it_keeps_is_counted() {
    for (touch, width) in [(false, PANE), (true, PHONE)] {
        let mut cx = TestAppContext::new();
        node(&mut cx);
        cx.host().handle::<Tells<tells::Traffic>>(traffic_page);
        serve_storage(&cx, 0, 0);
        respond(&mut cx);
        cx.open::<Nodes>();
        cx.simulate_touch(touch);
        cx.run_until_parked();
        cx.host().never::<Tells<tells::Storage>>();
        click(&mut cx, "nodes-row-0");
        assert!(cx.is_reading(say!(counting_program_state)));
        let placed = under(&cx, width);
        assert!(placed.is_sorted(), "{placed:?}");

        serve_storage(&cx, 0, 1);
        cx.host().answer_held::<Tells<tells::Storage>>();
        cx.run_until_parked();
        let is_counted = cx.find("nodes-storage-namespace-0").is_some();
        assert!(is_counted, "{:?}", cx.texts());
        assert_eq!(under(&cx, width), placed);
    }
}

#[test]
fn what_stands_under_the_votes_on_this_node_waits_for_them() {
    let mut cx = TestAppContext::new();
    node(&mut cx);
    serve_storage(&cx, 0, 0);
    cx.host().never::<Query<identity::Identity>>();
    let (mut cx, _) = voting::sheet_over(cx, &THIS, 2, Vec::new());
    opens_the_page_of(&mut cx, &THIS);
    assert!(cx.find("nodes-figure-disk").is_some(), "{:?}", cx.texts());
    for later in ["nodes-demote", "nodes-traffic"] {
        assert!(cx.find(later).is_none(), "{later}");
    }
    serve_identity(&cx, Vec::new(), Vec::new());
    cx.host().answer_held::<Query<identity::Identity>>();
    cx.run_until_parked();
    for later in ["nodes-demote", "nodes-traffic"] {
        assert!(cx.find(later).is_some(), "{later}: {:?}", cx.texts());
    }
}

#[test]
fn the_votes_on_a_member_wait_to_hear_whose_it_is() {
    let mut cx = TestAppContext::new();
    node(&mut cx);
    cx.host().never::<Query<identity::Identity>>();
    let (mut cx, _) = voting::sheet_over(cx, &THIS, 2, Vec::new());
    opens_the_page_of(&mut cx, &OTHER);
    assert!(cx.find("nodes-peer").is_some(), "{:?}", cx.texts());
    assert!(cx.find("nodes-demote").is_none(), "{:?}", cx.texts());
    serve_identity(&cx, Vec::new(), Vec::new());
    cx.host().answer_held::<Query<identity::Identity>>();
    cx.run_until_parked();
    assert!(cx.has_text(say!(nobody_is_asked_for_its)) & cx.find("nodes-demote").is_some());
}

#[test]
fn older_stands_where_it_was_pressed_and_the_window_left_is_shown_until_the_next_is_read() {
    let (mut cx, _heads) = ready();
    let older = in_the_pane(&cx, "nodes-history-older");
    cx.host().never::<ChainFacts>();
    for _ in 0..2 {
        click(&mut cx, "nodes-history-older");
        assert!(cx.has_text("Heights 4,101–4,200"), "{:?}", cx.texts());
        assert!(cx.find("nodes-health-detail").is_some() && cx.find("block-4200").is_some());
        assert!(cx.find("nodes-history-reading").is_some());
        assert_eq!(in_the_pane(&cx, "nodes-history-older"), older);
    }
    cx.host().handle::<ChainFacts>(|page| Ok(facts(page)));
    cx.host().answer_held::<ChainFacts>();
    cx.run_until_parked();
    assert!(cx.has_text("Heights 3,901–4,000"), "{:?}", cx.texts());
    assert!(cx.find("nodes-history-reading").is_none());
    assert_eq!(in_the_pane(&cx, "nodes-history-older"), older);
}

#[test]
fn the_presses_of_history_stand_still_whatever_blocks_it_shows() {
    let (mut cx, heads) = ready();
    cx.host().handle::<ChainStatus>(|()| {
        Ok(NodeStatus {
            height: 10_050,
            ..status()
        })
    });
    heads.send(head());
    cx.simulate_touch(true);
    cx.simulate_resize(PHONE, 844.);
    cx.run_until_parked();
    click(&mut cx, "nodes-network");
    let presses = |cx: &TestAppContext| {
        let pane = laid(cx.node("nodes-network-pane"), cx.styles(), PHONE);
        ["older", "newer", "live"].map(|press| {
            let place = pane.place(&format!("nodes-history-{press}"));
            place.expect("a press of History")
        })
    };
    let before = presses(&cx);
    assert!(cx.has_text("Heights 9,951–10,050"), "{:?}", cx.texts());
    click(&mut cx, "nodes-history-older");
    assert!(cx.has_text("Heights 9,851–9,950"), "{:?}", cx.texts());
    assert_eq!(presses(&cx), before);
}
