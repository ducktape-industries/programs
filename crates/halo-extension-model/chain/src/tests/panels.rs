//! What is left of the accounts, as a phone shows it.
use super::availability::{report, window};
use super::*;
use notifications_contract::{Panel, PanelFrame, PanelMark, PanelPiece, PanelsFor};

fn panels(chain: &MockChain) -> Vec<Panel> {
    let of = PanelsFor {
        account: 1,
        rows: 3,
    };
    let asked = chain.query_as(Origin::Root, PROGRAM, &Query::Panels(of));
    let Reply::Panels(made) = asked.unwrap() else {
        panic!("Panels answers panels");
    };
    made.iter().map(|panel| panel.read().unwrap()).collect()
}

fn pieces(piece: PanelPiece) -> Vec<PanelPiece> {
    let held = match &piece {
        PanelPiece::Group(group) => group.of.clone(),
        PanelPiece::Ring { of, .. } => of.iter().cloned().collect(),
        PanelPiece::Fits(of) => of.iter().take(1).cloned().collect(),
        _ => Vec::new(),
    };
    let held = held.iter().flat_map(|held| pieces(held.read().unwrap()));
    let held: Vec<PanelPiece> = held.collect();
    [piece].into_iter().chain(held).collect()
}

fn drawn(panel: &Panel, frame: PanelFrame) -> Vec<PanelPiece> {
    let mut drawn = panel.drawn.0.iter().map(|drawn| drawn.read().unwrap());
    let drawn = drawn.find(|drawn| drawn.frame == frame).unwrap();
    pieces(drawn.piece.read().unwrap())
}

#[test]
fn what_is_left_is_drawn_for_every_size_and_an_empty_account_says_when_it_is_full() {
    let chain = chain();
    assert!(panels(&chain).is_empty());
    say(&chain, OWNER_KEY, NODE, "a");
    say(&chain, OWNER_KEY, OTHER, "b");
    let unread = panels(&chain).remove(0);
    assert!(unread.drawn.0.is_empty(), "no provider has said yet");
    chain.at(2, 10);
    report(&chain, NODE, "a", vec![window("five_hour", 1_000_000, 30)]);
    report(&chain, OTHER, "b", vec![window("five_hour", 250_000, 90)]);
    let panel = panels(&chain).remove(0);
    assert_eq!(panel.count.as_deref(), Some("1/2"));
    let rows = panel.rows.iter().map(|row| row.read().unwrap());
    let rows = rows.map(|row| (row.text, row.mark, row.line.0, row.at.0));
    let row = |name: &str, mark, left: &str, fills| (name.into(), mark, left.into(), Some(fills));
    let expected = [
        row("b", PanelMark::Works, "75%", 90),
        row("a", PanelMark::Waits, "0%", 30),
    ];
    assert_eq!(rows.collect::<Vec<_>>(), expected);
    assert_eq!(panel.drawn.0.len(), 6);
    let small = drawn(&panel, PanelFrame::Small);
    let average = small.iter().find_map(|piece| match piece {
        PanelPiece::Ring { part, .. } => Some(*part),
        _ => None,
    });
    assert_eq!(average, Some(375_000));
    let large = drawn(&panel, PanelFrame::Large).into_iter();
    let bars = large.clone().filter_map(|piece| match piece {
        PanelPiece::Bar { part, .. } => Some(part),
        _ => None,
    });
    assert_eq!(bars.collect::<Vec<_>>(), [750_000, 0]);
    let fills = large.filter_map(|piece| match piece {
        PanelPiece::Time { at, .. } => Some(at),
        _ => None,
    });
    assert_eq!(fills.collect::<Vec<_>>(), [90, 30]);
}
