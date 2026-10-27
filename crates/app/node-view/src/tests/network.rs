//! The sheet with `chain.network`: each validator's newest vote, what a
//! node that is not voting shows, a refusal after an answer, a node that
//! does not serve it, a silent node, and the narrow widths.
use super::*;
use crate::words::NO_NETWORK;

fn unsupported(cx: &TestAppContext) {
    cx.host()
        .refuse::<ChainNetwork>(methods::refusal::UNKNOWN_REQUEST, NO_NETWORK);
}

fn voting(this: [u8; 2], network: NetworkStatus) -> (TestAppContext, StreamSender<ChainHeads>) {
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
        .handle::<ChainNetwork>(move |()| Ok(network.clone()));
    cx.open::<Nodes>();
    cx.run_until_parked();
    (cx, heads)
}

const VOTES: &str =
    "Height: the newest block the validator voted to finalize. Quiet: none for 20 blocks.";
const NOT_VOTING: &str = "This node isn't voting right now, so it can't see the validators' votes.";

#[test]
fn the_network_fills_height_behind_and_status() {
    let (mut cx, heads) = voting(THIS, seen(4200));
    let row = |cx: &TestAppContext, index: usize| texts_of(cx, &format!("nodes-row-{index}"));
    assert_eq!(
        row(&cx, 0)[1..3],
        ["10.0.0.1:4000".to_owned(), "this node".to_owned()]
    );
    let tail = |cx: &TestAppContext, index: usize| {
        let texts = row(cx, index);
        texts[texts.len().saturating_sub(4)..].to_vec()
    };
    assert_eq!(tail(&cx, 0), ["4,200", "voted", "0", "In sync"]);
    assert_eq!(tail(&cx, 1), ["4,199", "voted", "1", "In sync"]);
    assert_eq!(
        row(&cx, 2)[row(&cx, 2).len() - 5..],
        ["3,871", "voted", "329", "Quiet", "since 3,871"]
    );
    assert_eq!(tail(&cx, 3), ["Doesn't propose", "—", "—", "—"]);
    for gone in [
        "Not reported",
        "reported",
        "Heard",
        "Not answering",
        "Withheld",
        "Checking",
        "signed",
    ] {
        assert!(!cx.has_text(gone), "{gone}");
    }
    assert!(cx.has_text(VOTES) && !cx.has_text(NOT_VOTING));
    heads.send(head());
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<ChainNetwork>().len(), 2);
}

#[test]
fn a_node_that_is_not_voting_says_so() {
    let unheard = |key: [u8; 2]| Peer {
        key: key.to_vec(),
        signed: None,
    };
    let resident = NetworkStatus {
        height: 4200,
        members: [RESIDENT, UNLISTED, OTHER, THIS].map(unheard).to_vec(),
    };
    let mut promoted = seen(4200);
    promoted.members[3].signed = None;
    for (this, network, marked) in [(RESIDENT, resident, 3), (THIS, promoted, 0)] {
        let (cx, _) = voting(this, network);
        assert!(cx.has_text(NOT_VOTING), "{:?}", cx.texts());
        for index in 0..3 {
            let texts = texts_of(&cx, &format!("nodes-row-{index}"));
            assert_eq!(texts[texts.len() - 3..], ["—", "—", "—"], "row {index}");
        }
        assert!(texts_of(&cx, &format!("nodes-row-{marked}")).contains(&"this node".to_owned()));
        assert!(!cx.has_text("Quiet") && !cx.has_text("voted"));
        assert!(cx.find("nodes-footnote").is_none());
    }
}

#[test]
fn the_strip_keeps_a_gutter_from_this_nodes_address() {
    use view::wire::{ContainerNode, Node};
    fn column(node: &Node) -> Option<&ContainerNode> {
        let Node::Container(container) = node else {
            return None;
        };
        let strip = |child: &Node| {
            matches!(child, Node::Container(marks)
                if marks.children.len() == crate::recent::WINDOW as usize)
        };
        match container.children.iter().any(strip) {
            true => Some(container),
            false => container.children.iter().find_map(column),
        }
    }
    let (cx, _) = voting(THIS, seen(4200));
    assert!(texts_of(&cx, "nodes-row-0").contains(&"this node".to_owned()));
    let row = cx.find("nodes-row-0").expect("this node's row");
    let column = column(row).expect("the strip beside the row's cells");
    assert_eq!(cx.styles()[column.style].padding.left, Some(px(16.).into()));
}

fn table_min_width(cx: &TestAppContext) -> serde_json::Value {
    serde_json::to_value(cx.style("nodes-table").min_size.width).unwrap()
}

fn strip_of(cx: &TestAppContext, row: &str) -> (bool, serde_json::Value) {
    use view::wire::Node;
    fn marks(node: &Node) -> Option<&view::wire::ContainerNode> {
        match node {
            Node::Container(strip) if strip.children.len() == crate::recent::WINDOW as usize => {
                Some(strip)
            }
            Node::Container(container) => container.children.iter().find_map(marks),
            _ => None,
        }
    }
    let Some(Node::Container(line)) = cx.find(row) else {
        panic!("no {row}");
    };
    let below = matches!(line.children.as_slice(), [_, under] if marks(under).is_some());
    let strip =
        (line.children.iter().find_map(marks)).unwrap_or_else(|| panic!("no strip in {row}"));
    let gap = cx.styles()[strip.style].gap.width;
    (below, serde_json::to_value(gap).unwrap())
}

#[test]
fn a_narrow_sheet_moves_the_strip_under_its_row() {
    let (mut cx, _) = voting(THIS, seen(4200));
    let label = "Proposed · last 64 blocks · 4,137 → 4,200";
    let at = |cx: &mut TestAppContext, width: f32| {
        cx.simulate_resize(width, 680.);
        cx.run_until_parked();
        strip_of(cx, "nodes-row-0")
    };
    let (beside, below) = (false, true);
    let gap = |px: &str| serde_json::json!(px);
    assert_eq!(strip_of(&cx, "nodes-row-0"), (beside, gap("3px")));
    assert_eq!(at(&mut cx, 1073.), (beside, gap("3px")));
    assert_eq!(at(&mut cx, 1072.), (beside, gap("2px")));
    assert_eq!(at(&mut cx, 1010.), (beside, gap("2px")));
    assert_eq!(at(&mut cx, 1009.), (beside, gap("1px")));
    assert_eq!(at(&mut cx, 959.), (beside, gap("1px")));
    assert_eq!(texts_of(&cx, "nodes-columns")[2], label);
    assert_eq!(table_min_width(&cx), serde_json::json!("911px"));
    assert_eq!(at(&mut cx, 958.), (below, gap("3px")));
    assert!(cx.has_text("10.0.0.1:4000") && cx.has_text("since 3,871"));
    assert_eq!(
        texts_of(&cx, "nodes-columns"),
        ["Key", "Address", "Height", "Behind", "Status", label]
    );
    assert_eq!(table_min_width(&cx), serde_json::json!("624px"));
    assert_eq!(at(&mut cx, 480.), (below, gap("3px")));
    assert!(!cx.has_text("Address") && !cx.has_text("10.0.0.1:4000"));
    assert_eq!(
        texts_of(&cx, "nodes-row-0"),
        ["abcd", "this node", "4,200", "voted", "0", "In sync"]
    );
    assert_eq!(
        texts_of(&cx, "nodes-row-3"),
        ["0102", "—", "—", "—", "Doesn't propose"]
    );
    let Some(view::wire::Node::Container(resident)) = cx.find("nodes-row-3") else {
        panic!("no nodes-row-3");
    };
    assert_eq!(resident.children.len(), 2, "cells, then Doesn't propose");
    assert_eq!(texts_of(&cx, "nodes-columns").last().unwrap(), label);
    assert!(cx.has_text("since 3,871") && cx.has_text(VOTES));
    assert_eq!(table_min_width(&cx), serde_json::json!("428px"));
    assert_eq!(at(&mut cx, 1073.), (beside, gap("3px")));
    assert!(cx.has_text("10.0.0.1:4000"));
}

#[test]
fn a_refusal_after_an_answer_keeps_the_votes() {
    let (mut cx, heads) = voting(THIS, seen(4200));
    cx.host()
        .refuse::<ChainNetwork>("unavailable", "The node could not be reached.");
    heads.send(head());
    cx.run_until_parked();
    assert!(
        cx.has_text("4,199") && cx.has_text(VOTES),
        "{:?}",
        cx.texts()
    );
    assert!(!cx.has_text(NO_NETWORK));
    assert!(
        cx.host()
            .requests::<view::methods::HostLog>()
            .iter()
            .any(|line| line.contains("could not be reached"))
    );
    unsupported(&cx);
    heads.send(head());
    cx.run_until_parked();
    assert!(cx.has_text(NO_NETWORK) && !cx.has_text("voted"));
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
    assert_eq!(cx.host().requests::<ChainNetwork>().len(), 3);
    assert!(cx.has_text(NO_NETWORK), "{:?}", cx.texts());
    for index in 0..3 {
        let texts = texts_of(&cx, &format!("nodes-row-{index}"));
        assert_eq!(texts[texts.len() - 3..], ["—", "—", "—"], "row {index}");
    }
    assert!(!cx.has_text("Quiet") && !cx.has_text("voted"));
    assert!(cx.find("nodes-footnote").is_none());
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
    assert!(cx.has_text("Live updates unavailable") && cx.has_text("4,200"));
    assert!(
        cx.has_text("Live updates unavailable: The live block stream ended. Refresh to reconnect.")
    );
    let mut quiet = Vec::new();
    quiet_status_dots(&cx, cx.find("nodes-table").expect("the table"), &mut quiet);
    assert_eq!(quiet, [true; 3]);
}
