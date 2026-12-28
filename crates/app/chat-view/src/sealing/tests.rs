use chat_sealed::RoomSeal;
use conversations_contract::Group;

use super::*;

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
        there: false,
        afar: None,
        standing: conversations_sealed::Standing {
            joined,
            ..Default::default()
        },
        keys: BTreeMap::new(),
    };
    assert!(!seal(false, false).waiting());
    assert!(seal(true, false).waiting());
    assert!(!seal(true, true).waiting());
}
