use super::*;

fn device(n: u8) -> Agreement {
    Agreement::of([n; 32])
}

fn wrapped(channel: &str, epoch: u64, key: &[u8; 32], devices: &[&Agreement]) -> Vec<WrapRow> {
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

#[test]
fn only_the_fixed_sealed_paragraph_reads_as_a_sealed_row() {
    let row = |blocks, deleted| MsgRow {
        blocks,
        deleted,
        ..MsgRow::by(Principal::Account(1))
    };
    assert!(sealed_row(&row(
        vec![Block::paragraph(conversations::SEALED)],
        false
    )));
    assert!(!sealed_row(&row(
        vec![Block::paragraph(conversations::SEALED)],
        true
    )));
    assert!(!sealed_row(&row(vec![Block::paragraph("hello")], false)));
    let two = vec![
        Block::paragraph(conversations::SEALED),
        Block::paragraph("x"),
    ];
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
        owes: false,
        keys: BTreeMap::new(),
        opened: BTreeMap::new().into(),
        asked: BTreeSet::new(),
    };
    assert!(!seal(false, false).waiting());
    assert!(seal(true, false).waiting());
    assert!(!seal(true, true).waiting());
}
