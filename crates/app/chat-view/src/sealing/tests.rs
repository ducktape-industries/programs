use super::*;

fn device(n: u8) -> Device {
    Device::of([n; 32])
}

fn wrapped(channel: &str, epoch: u64, key: &[u8; 32], devices: &[&Device]) -> Vec<WrapRow> {
    let at = seal::WrapContext {
        channel_id: channel,
        epoch,
    };
    (devices.iter())
        .map(|device| WrapRow {
            device: device.public,
            epoch,
            wrapped: seal::wrap(&device.public, key, &at, &[5u8; 32]).unwrap(),
            unopenable: false,
        })
        .collect()
}

#[test]
fn a_room_key_sealed_before_mls_opens_on_each_wrapped_device_and_on_no_other() {
    let (a, b, c) = (device(1), device(2), device(3));
    let key = [9u8; 32];
    let wraps = wrapped("dm-1-2", 0, &key, &[&a, &b]);
    assert_eq!(keys_of(&a, "dm-1-2", &wraps).get(&0), Some(&key));
    assert_eq!(keys_of(&b, "dm-1-2", &wraps).get(&0), Some(&key));
    assert!(keys_of(&c, "dm-1-2", &wraps).is_empty());
    assert!(keys_of(&a, "dm-1-3", &wraps).is_empty());
    let mut marked = wraps;
    marked[0].unopenable = true;
    assert!(keys_of(&a, "dm-1-2", &marked).is_empty());
}

fn sealed(author: Principal, epoch: u64, nonce: [u8; 24], ct: Vec<u8>) -> SealedRow {
    SealedRow {
        seq: 3,
        message_id: "m1".into(),
        author,
        epoch,
        nonce,
        ct,
    }
}

#[test]
fn a_body_sealed_before_mls_opens_only_with_its_epoch_key_for_its_room_message_and_author() {
    let key = [9u8; 32];
    let nonce = [4u8; 24];
    let blocks = vec![Block::paragraph("hello")];
    let at = seal::BodyContext {
        channel_id: "dm-1-2",
        message_id: "m1",
        epoch: 2,
        author: 1,
    };
    let ct = seal::seal_body(&key, &nonce, &at, &borsh::to_vec(&blocks).unwrap()).unwrap();
    let keys = BTreeMap::from([(2, key)]);
    let opened = |author, epoch, channel: &str| {
        open_row(&keys, channel, &sealed(author, epoch, nonce, ct.clone()))
    };
    assert!(
        matches!(opened(Principal::Account(1), 2, "dm-1-2"), Opened::Blocks(got) if got == blocks)
    );
    assert!(matches!(
        opened(Principal::Account(2), 2, "dm-1-2"),
        Opened::Unopenable
    ));
    assert!(matches!(
        opened(Principal::Account(1), 2, "dm-1-3"),
        Opened::Unopenable
    ));
    assert!(matches!(
        opened(Principal::Account(1), 3, "dm-1-2"),
        Opened::NoKey
    ));
}

fn leaf(device: u8, account: u64, key: u8) -> Option<chat::Leaf> {
    Some(chat::Leaf {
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
        leaves: vec![leaf(1, 1, 1), None, leaf(2, 2, 2), leaf(3, 2, 3), leaf(4, 9, 4)],
        behind: false,
        seated: vec![],
    };
    let targets = BTreeMap::from([
        (1, vec![target(1, 1), target(5, 5)]),
        (2, vec![target(2, 2), target(3, 7)]),
    ]);
    let (removes, leafless) = changes(&group, &targets);
    assert_eq!(removes, [3, 4], "a replaced MLS key and an account that reads no more");
    assert_eq!(leafless, [vec![5], vec![3]]);
}

#[test]
fn only_the_fixed_sealed_paragraph_reads_as_a_sealed_row() {
    let row = |blocks, deleted| MsgRow {
        blocks,
        deleted,
        ..MsgRow::by(Principal::Account(1))
    };
    assert!(sealed_row(&row(
        vec![Block::paragraph(chat::SEALED)],
        false
    )));
    assert!(!sealed_row(&row(
        vec![Block::paragraph(chat::SEALED)],
        true
    )));
    assert!(!sealed_row(&row(vec![Block::paragraph("hello")], false)));
    let two = vec![Block::paragraph(chat::SEALED), Block::paragraph("x")];
    assert!(!sealed_row(&row(two, false)));
}

#[test]
fn a_room_sealed_before_mls_waits_for_no_key_and_an_mls_room_waits_until_this_device_joined() {
    let seal = |mls, joined| RoomSeal {
        slot: Slot::default(),
        channel: "dm-1-2".into(),
        me: 1,
        mls,
        joined,
        owed: false,
        keys: BTreeMap::new(),
        opened: BTreeMap::new().into(),
        asked: BTreeSet::new(),
    };
    assert!(!seal(false, false).waiting());
    assert!(seal(true, false).waiting());
    assert!(!seal(true, true).waiting());
}
