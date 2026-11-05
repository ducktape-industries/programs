use super::*;

fn device(n: u8) -> Device {
    Device::of([n; 32])
}

fn live(account: u64, device: &Device) -> DeviceKey {
    DeviceKey {
        account,
        key: device.public,
        height: 1,
        signer: Vec::new(),
        scheme: ::program::Scheme::Ed25519,
        sig: Vec::new(),
        framed_under: "chat".into(),
    }
}

fn rows(wraps: Vec<DeviceWrap>, epoch: u64) -> Vec<WrapRow> {
    wraps
        .into_iter()
        .map(|wrap| WrapRow {
            device: wrap.device,
            epoch,
            wrapped: wrap.wrapped,
            unopenable: false,
        })
        .collect()
}

fn wrapped(channel: &str, epoch: u64, key: &[u8; 32], devices: &[&Device]) -> Vec<WrapRow> {
    let devices: Vec<[u8; 32]> = devices.iter().map(|device| device.public).collect();
    let seeds = vec![5u8; 32 * devices.len()];
    rows(
        wrap_all(channel, epoch, key, &devices, &seeds).unwrap(),
        epoch,
    )
}

#[test]
fn a_room_key_opens_on_each_wrapped_device_and_on_no_other() {
    let (a, b, c) = (device(1), device(2), device(3));
    let key = [9u8; 32];
    let wraps = wrapped("dm-1-2", 0, &key, &[&a, &b]);
    assert_eq!(keys_of(&a, "dm-1-2", &wraps).0.get(&0), Some(&key));
    assert_eq!(keys_of(&b, "dm-1-2", &wraps).0.get(&0), Some(&key));
    assert!(keys_of(&c, "dm-1-2", &wraps).0.is_empty());
    let (keys, unopenable) = keys_of(&a, "dm-1-3", &wraps);
    assert!(keys.is_empty());
    assert_eq!(unopenable, vec![0]);
}

#[test]
fn a_wrap_marked_unopenable_is_neither_opened_nor_reported_again() {
    let a = device(1);
    let mut wraps = wrapped("dm-1-2", 0, &[9u8; 32], &[&a]);
    wraps[0].unopenable = true;
    let (keys, unopenable) = keys_of(&a, "dm-1-2", &wraps);
    assert!(keys.is_empty());
    assert!(unopenable.is_empty());
}

#[test]
fn my_devices_are_always_owed_a_wrap_and_the_other_members_only_while_none_of_theirs_holds_one() {
    let (a1, a2, b1, b2) = (device(1), device(2), device(3), device(4));
    let key = [9u8; 32];
    let live_keys = vec![live(1, &a1), live(1, &a2), live(2, &b1), live(2, &b2)];
    let keys = BTreeMap::from([(0, key)]);
    let mut wraps = wrapped("dm-1-2", 0, &key, &[&a1, &b1]);
    assert_eq!(wants(1, &live_keys, &wraps, &keys, 0), vec![(0, a2.public)]);
    wraps[1].unopenable = true;
    assert_eq!(
        wants(1, &live_keys, &wraps, &keys, 0),
        vec![(0, a2.public), (0, b1.public), (0, b2.public)]
    );
    assert!(wants(1, &live_keys, &wraps, &BTreeMap::new(), 0).is_empty());
}

#[test]
fn in_a_group_each_reader_without_a_good_wrap_is_owed_one_and_each_with_one_is_not() {
    let (a1, b1, c1, c2) = (device(1), device(2), device(3), device(4));
    let key = [9u8; 32];
    let live_keys = vec![live(1, &a1), live(2, &b1), live(3, &c1), live(3, &c2)];
    let keys = BTreeMap::from([(0, key)]);
    let wraps = wrapped("team", 0, &key, &[&a1, &b1]);
    assert_eq!(
        wants(1, &live_keys, &wraps, &keys, 0),
        vec![(0, c1.public), (0, c2.public)]
    );
    let wraps = wrapped("team", 0, &key, &[&a1, &b1, &c1]);
    assert!(wants(1, &live_keys, &wraps, &keys, 0).is_empty());
}

#[test]
fn owed_wraps_open_on_the_device_they_name_at_the_epoch_they_name() {
    let (a1, a2) = (device(1), device(2));
    let keys = BTreeMap::from([(0, [7u8; 32]), (1, [8u8; 32])]);
    let owed = vec![(0, a2.public), (1, a2.public)];
    let wraps = wrap_each("dm-1-2", &keys, &owed, &[3u8; 64]).unwrap();
    let rows: Vec<WrapRow> = wraps
        .into_iter()
        .map(|wrap| WrapRow {
            device: wrap.device,
            epoch: wrap.epoch,
            wrapped: wrap.wrapped,
            unopenable: false,
        })
        .collect();
    assert_eq!(keys_of(&a2, "dm-1-2", &rows).0, keys);
    assert!(keys_of(&a1, "dm-1-2", &rows).0.is_empty());
    assert!(wrap_each("dm-1-2", &keys, &owed, &[3u8; 32]).is_err());
}

#[test]
fn a_rekey_goes_to_the_live_devices_that_hold_the_current_epoch() {
    let (a, b, gone) = (device(1), device(2), device(3));
    let wraps = wrapped("dm-1-2", 4, &[9u8; 32], &[&a, &b, &gone]);
    let live_keys = vec![live(1, &a), live(2, &b)];
    assert_eq!(holders(&live_keys, &wraps, 4), vec![a.public, b.public]);
    assert!(holders(&live_keys, &wraps, 5).is_empty());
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
fn a_body_opens_only_with_its_epoch_key_for_its_room_message_and_author() {
    let key = [9u8; 32];
    let nonce = [4u8; 24];
    let blocks = vec![Block::paragraph("hello")];
    let ct = seal_post(&key, &nonce, "dm-1-2", "m1", 2, 1, &blocks).unwrap();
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
