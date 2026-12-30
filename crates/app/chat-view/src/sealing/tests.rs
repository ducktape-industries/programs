use conversations_contract::Group;
use conversations_sealed::Standing;

use super::*;

/// The seal of a room whose group is `group`, as this device stands in it.
fn seal(group: Option<u8>, standing: Standing) -> RoomSeal<InApp> {
    RoomSeal {
        slot: Slot::default(),
        channel: "dm-1-2".into(),
        me: 1,
        group: group.map(|id| Group {
            group_id: vec![id],
            epoch: 0,
            leaves: Vec::new(),
            behind: false,
            seated: Vec::new(),
        }),
        there: false,
        afar: None,
        standing,
        keys: BTreeMap::new(),
    }
}

fn lost(how: Lost) -> Standing {
    Standing {
        may_commit: true,
        lost: Some(how),
        within: true,
        ..Standing::default()
    }
}

const JOINED: Standing = Standing {
    joined: true,
    reads_all: true,
    owed: false,
    may_commit: true,
    lost: None,
    within: true,
};

#[test]
fn a_room_sealed_before_mls_waits_for_no_key_and_an_mls_room_waits_until_this_device_joined() {
    assert!(!seal(None, Standing::default()).waiting());
    assert!(seal(Some(1), Standing::default()).waiting());
    assert!(!seal(Some(1), JOINED).waiting());
}

#[test]
fn a_group_with_no_seat_starts_again_once_and_one_with_the_accounts_own_once_an_opening() {
    let mut seals = Seals::default();
    let (no_seat, own_seat) = (lost(Lost::NoSeat), lost(Lost::OwnSeat));
    assert!(seals.starts_again("dm-1-2", &seal(Some(1), no_seat)));
    assert!(!seals.starts_again("dm-1-2", &seal(Some(1), no_seat)));
    assert!(
        !seals.starts_again("dm-1-2", &seal(Some(2), own_seat)),
        "nobody opened it"
    );

    seals.pressed = Some("dm-1-2".into());
    let not_yet_in_its_account = Standing {
        within: false,
        ..own_seat
    };
    assert!(!seals.starts_again("dm-1-2", &seal(Some(2), not_yet_in_its_account)));
    assert!(
        !seals.starts_again("general", &seal(Some(2), own_seat)),
        "another room"
    );
    assert!(seals.starts_again("dm-1-2", &seal(Some(2), own_seat)));
    assert!(
        !seals.starts_again("dm-1-2", &seal(Some(3), own_seat)),
        "once an opening"
    );

    seals.pressed = Some("dm-1-2".into());
    assert!(!seals.starts_again("dm-1-2", &seal(Some(4), JOINED)));
    assert!(
        !seals.starts_again("dm-1-2", &seal(Some(5), own_seat)),
        "it opened as it was"
    );
}
