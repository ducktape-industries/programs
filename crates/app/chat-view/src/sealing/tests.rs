use super::*;
use mls_view::Agreement;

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
fn a_device_takes_its_own_openable_wraps_and_no_other() {
    let (a, b, c) = (device(1), device(2), device(3));
    let wraps = wrapped("dm-1-2", 0, &[9u8; 32], &[&a, &b]);
    let epochs = |device: &Agreement, wraps: &[WrapRow]| -> Vec<u64> {
        mine(device.public, wraps).map(|row| row.epoch).collect()
    };
    assert_eq!(epochs(&a, &wraps), [0]);
    assert_eq!(epochs(&b, &wraps), [0]);
    assert!(epochs(&c, &wraps).is_empty());
    let mut marked = wraps;
    marked[0].unopenable = true;
    assert!(epochs(&a, &marked).is_empty());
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
fn a_room_sealed_before_mls_waits_for_no_key_and_an_mls_room_waits_until_this_device_joined() {
    let seal = |group: bool, joined| RoomSeal {
        slot: Slot::default(),
        channel: "dm-1-2".into(),
        me: 1,
        group: group.then(|| Group {
            group_id: Vec::new(),
            epoch: 0,
            leaves: Vec::new(),
            behind: false,
            seated: Vec::new(),
        }),
        standing: conversations_sealed::Standing {
            joined,
            ..Default::default()
        },
        starting: false,
        keys: BTreeMap::new(),
    };
    assert!(!seal(false, false).waiting());
    assert!(seal(true, false).waiting());
    assert!(!seal(true, true).waiting());
}
