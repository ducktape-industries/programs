use super::*;
use mls_groups::Leaf;

fn leaf(device: u8, account: u64, key: u8) -> Option<Leaf> {
    Some(Leaf {
        device: vec![device],
        account,
        mls_signature_key: [key; 32],
        added: 0,
        rejoining: false,
    })
}

fn target(device: u8, key: u8) -> Target {
    Target {
        device: vec![device],
        mls_signature_key: [key; 32],
        agreement_key: [0; 32],
    }
}

#[test]
fn a_commit_removes_each_leaf_no_reader_holds_and_adds_each_readers_device_with_no_leaf() {
    let group = Group {
        group_id: vec![],
        epoch: 3,
        leaves: vec![
            leaf(1, 1, 1),
            None,
            leaf(2, 2, 2),
            leaf(3, 2, 3),
            leaf(4, 9, 4),
        ],
        behind: false,
        seated: vec![],
    };
    let targets = BTreeMap::from([
        (1, vec![target(1, 1), target(5, 5)]),
        (2, vec![target(2, 2), target(3, 7)]),
    ]);
    let (removes, leafless) = changes(&group, &targets);
    assert_eq!(
        removes,
        [3, 4],
        "a replaced MLS key and an account that reads no more"
    );
    assert_eq!(leafless, [vec![5], vec![3]]);
}
