//! The row words, one state each: the members as the network answers them, and every Height, Behind and
//! Status a row can read.
use node_wire::{Network, PeerStatus};
use validators_role::Role;

use super::computer;
use crate::queries::{Node, members};
use crate::row::{Row, Status, synced};

fn node(key: u8, validator: bool) -> Node {
    Node {
        validator,
        ..Node::outside(vec![key])
    }
}

#[test]
fn the_validators_stand_first_as_the_network_orders_them_and_one_that_left_is_no_member() {
    let mut left = computer(&[8], None, Role::Validator);
    left.role = None;
    let nodes = members(vec![
        computer(&[2], Some("10.0.0.2:4000"), Role::Resident),
        computer(&[3], Some("10.0.0.3:4000"), Role::Validator),
        left,
        computer(&[1], Some("10.0.0.1:4000"), Role::Validator),
        computer(&[9], None, Role::Validator),
        computer(&[4], Some("10.0.0.4:4000"), Role::Resident),
    ]);
    let rows: Vec<(u8, bool)> = nodes
        .iter()
        .map(|node| (node.key[0], node.validator))
        .collect();
    let validators = [(3, true), (1, true), (9, true)];
    let residents = [(2, false), (4, false)];
    assert_eq!(rows, [&validators[..], &residents[..]].concat());
    assert_eq!(nodes[0].address.as_deref(), Some("10.0.0.3:4000"));
    assert_eq!(nodes[2].address, None);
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
