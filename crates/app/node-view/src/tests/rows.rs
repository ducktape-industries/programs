//! The row words, one state each: the fold of valset's answers and every Height, Behind and
//! Status a row can read.
use node_wire::{Network, PeerStatus};

use crate::queries::{Node, fold};
use crate::row::{Row, Status, synced};

fn member(key: u8, role: valset::Role) -> valset::Membership {
    valset::Membership {
        key: vec![key],
        address: Some(format!("10.0.0.{key}:4000")),
        halo: format!("10.0.0.{key}:9100"),
        role,
    }
}

fn node(key: u8, validator: bool) -> Node {
    Node {
        key: vec![key],
        address: None,
        validator,
        seat: None,
        listed: Vec::new(),
    }
}

#[test]
fn the_fold_seats_validators_first_and_keeps_each_key_once() {
    use valset::Role::{Resident, Validator};
    let nodes = fold(
        &[vec![3], vec![1], vec![9]],
        vec![
            member(1, Validator),
            member(2, Resident),
            member(3, Validator),
            member(3, Validator),
            member(4, Resident),
        ],
    );
    let keys: Vec<(u8, Option<u32>)> = nodes.iter().map(|n| (n.key[0], n.seat)).collect();
    assert_eq!(
        keys,
        [
            (3, Some(0)),
            (1, Some(1)),
            (9, Some(2)),
            (2, None),
            (4, None)
        ]
    );
    assert!(nodes[2].validator && nodes[2].address.is_none());
    assert!(!nodes[3].validator);
}

#[test]
fn a_residents_row_is_blank() {
    let resident = node(2, false);
    let blank = Row {
        signed: None,
        behind: None,
        status: Status::Blank,
    };
    let network = network(vec![peer(2, Some(100))]);
    assert_eq!(synced(&resident, &network), blank);
    assert_eq!(blank.status.word(), "—");
}

fn network(members: Vec<PeerStatus>) -> Network {
    Network {
        height: 4_295,
        members,
    }
}

fn peer(key: u8, signed: Option<u64>) -> PeerStatus {
    PeerStatus {
        key: vec![key],
        signed,
    }
}

#[test]
fn every_word_a_validators_vote_gives() {
    let cases = [
        (Some(4_295), Some(0), Status::InSync),
        (Some(4_293), Some(2), Status::InSync),
        (Some(4_292), Some(3), Status::Behind(3)),
        (Some(4_276), Some(19), Status::Behind(19)),
        (Some(4_275), Some(20), Status::Quiet { since: Some(4_275) }),
        (None, None, Status::Quiet { since: None }),
    ];
    for (signed, behind, status) in cases {
        let row = synced(&node(1, true), &network(vec![peer(1, signed)]));
        assert_eq!(
            row,
            Row {
                signed,
                behind,
                status
            }
        );
    }
    let row = synced(&node(9, true), &network(vec![]));
    assert_eq!(row.status.word(), "Quiet");
    assert_eq!(Status::Behind(1_200).word(), "1,200 behind");
}
