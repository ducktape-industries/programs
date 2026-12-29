//! The list with what the node hears of its network: each validator's newest vote, what a node that is not voting
//! shows, a refusal after an answer, a node that does not serve it, and a silent node.
use super::*;

fn unsupported(cx: &TestAppContext) {
    cx.host().refuse::<Tells<tells::Network>>(
        view::methods::refusal::UNKNOWN_REQUEST,
        say!(this_node_doesnt_report_its),
    );
}

fn voting(this: [u8; 2], network: Network) -> (TestAppContext, StreamSender<ChainHeads>) {
    let mut cx = TestAppContext::new();
    node(&mut cx);
    let heads = cx.host().stream::<ChainHeads>();
    cx.host().handle::<ChainStatus>(move |()| {
        Ok(NodeStatus {
            identity: this.to_vec(),
            ..status()
        })
    });
    respond(&mut cx);
    cx.host()
        .handle::<Tells<tells::Network>>(move |()| Ok(network.clone()));
    cx.open::<Nodes>();
    cx.run_until_parked();
    (cx, heads)
}

fn row(cx: &TestAppContext, index: usize) -> Vec<String> {
    texts_of(cx, &format!("nodes-row-{index}"))
}

#[test]
fn each_row_says_its_state_where_it_is_and_what_it_signed() {
    let (mut cx, heads) = voting(THIS, seen(4200));
    assert_eq!(
        row(&cx, 0),
        [
            "abcd",
            "In sync",
            "this node · 10.0.0.1:4000 · signed 4,200",
            say!(on_no_account)
        ]
    );
    assert_eq!(
        row(&cx, 1),
        [
            "9c1e",
            "In sync",
            "10.0.0.2:4000 · signed 4,199",
            say!(on_no_account)
        ]
    );
    assert_eq!(
        row(&cx, 2),
        ["5f0a", "Quiet", "last signed 3,871", say!(on_no_account)]
    );
    assert_eq!(
        row(&cx, 3),
        [
            "0102",
            "Doesn't propose",
            "10.0.0.9:4000",
            say!(on_no_account)
        ]
    );
    assert!(!cx.has_text(say!(node_this_app_is_connected)));
    heads.send(head());
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<Tells<tells::Network>>().len(), 2);
}

#[test]
fn a_node_that_is_not_voting_says_so() {
    let unheard = |key: [u8; 2]| PeerStatus {
        key: key.to_vec(),
        signed: None,
    };
    let resident = Network {
        height: 4200,
        members: [RESIDENT, UNLISTED, OTHER, THIS].map(unheard).to_vec(),
    };
    let mut promoted = seen(4200);
    promoted.members[3].signed = None;
    for (this, network, marked) in [(RESIDENT, resident, 3), (THIS, promoted, 0)] {
        let (cx, _) = voting(this, network);
        assert!(
            cx.has_text(say!(node_this_app_is_connected)),
            "{:?}",
            cx.texts()
        );
        for index in 0..3 {
            assert_eq!(row(&cx, index)[1], "—", "row {index}");
        }
        assert!(row(&cx, marked)[2].starts_with("this node"));
        assert!(!cx.has_text("Quiet") && !shows(&cx, "signed"));
    }
}

#[test]
fn a_refusal_after_an_answer_keeps_the_votes() {
    let (mut cx, heads) = voting(THIS, seen(4200));
    cx.host()
        .refuse::<Tells<tells::Network>>("unavailable", "The node could not be reached.");
    heads.send(head());
    cx.run_until_parked();
    assert!(shows(&cx, "signed 4,199"), "{:?}", cx.texts());
    assert!(!cx.has_text(say!(this_node_doesnt_report_its)));
    assert!(
        cx.host()
            .requests::<view::methods::HostLog>()
            .iter()
            .any(|line| line.contains("could not be reached"))
    );
    unsupported(&cx);
    heads.send(head());
    cx.run_until_parked();
    assert!(cx.has_text(say!(this_node_doesnt_report_its)) && !shows(&cx, "signed"));
}

#[test]
fn a_node_without_the_network_says_so_and_logs_once() {
    let mut cx = TestAppContext::new();
    node(&mut cx);
    let heads = cx.host().stream::<ChainHeads>();
    unsupported(&cx);
    respond(&mut cx);
    cx.open::<Nodes>();
    cx.run_until_parked();
    for _ in 0..2 {
        heads.send(head());
        cx.run_until_parked();
    }
    assert_eq!(cx.host().requests::<Tells<tells::Network>>().len(), 3);
    assert!(
        cx.has_text(say!(this_node_doesnt_report_its)),
        "{:?}",
        cx.texts()
    );
    for index in 0..3 {
        assert_eq!(row(&cx, index)[1], "—", "row {index}");
    }
    assert!(!cx.has_text("Quiet"));
    let logged = cx
        .host()
        .requests::<view::methods::HostLog>()
        .iter()
        .filter(|line| line.contains("the validators' votes"))
        .count();
    assert_eq!(
        logged,
        1,
        "{:?}",
        cx.host().requests::<view::methods::HostLog>()
    );
}

fn quiet_status_dots(cx: &TestAppContext, node: &view::wire::Node, quiet: &mut Vec<bool>) {
    use view::wire::{ElementIdWire, Node};
    if let Node::Container(container) = node {
        let is_status = matches!(
            &container.id,
            Some(ElementIdWire::NamedInteger(name, _)) if name == "nodes-status-word"
        );
        if is_status {
            let dot = container.children[0].style().expect("a styled dot");
            let faint = Some(view::Theme::light().faint.into());
            quiet.push(cx.styles()[dot].background == faint);
        }
        for child in &container.children {
            quiet_status_dots(cx, child, quiet);
        }
    }
}

#[test]
fn a_closed_head_stream_explicitly_marks_live_updates_unavailable() {
    let (mut cx, heads) = ready();
    heads.close();
    cx.run_until_parked();
    assert!(cx.has_text("Not live") && reads_aloud(cx.root(), "4,200"));
    let unavailable = "Live updates unavailable: The live block stream ended";
    assert!(cx.has_text(unavailable));
    let mut quiet = Vec::new();
    quiet_status_dots(&cx, cx.find("nodes-list").expect("the list"), &mut quiet);
    assert_eq!(quiet, [true; 4]);
    let _heads = cx.host().feeds::<ChainHeads>();
    click(&mut cx, "nodes-live-retry");
    assert!(!cx.has_text(unavailable) && !cx.has_text("Not live"));
}

#[test]
fn a_head_whose_reads_land_what_is_shown_draws_nothing() {
    let (mut cx, heads) = voting(THIS, seen(4200));
    let renders = cx.renders();
    for asked in 2..5 {
        heads.send(head());
        cx.run_until_parked();
        assert_eq!(cx.host().requests::<Tells<tells::Network>>().len(), asked);
        assert_eq!(cx.renders(), renders);
    }
}
