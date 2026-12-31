use chat_contract::Group;
use conversations_sealed::{Dues, Standing};

use super::*;

/// The seal of a room whose group is `group`, as this device stands in it and with what it owes.
fn seal(group: Option<u8>, standing: Standing, dues: Option<Dues>) -> RoomSeal<InApp> {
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
        standing,
        beside: dues.map(|dues| Beside { dues, afar: None }),
    }
}

/// A group this device has no way into, over a seat of `how`.
fn lost(group: u8, how: Lost) -> RoomSeal<InApp> {
    let standing = Standing {
        within: true,
        ..Standing::default()
    };
    let dues = Dues {
        owed: false,
        may_commit: true,
        lost: Some(how),
    };
    seal(Some(group), standing, Some(dues))
}

const JOINED: Standing = Standing {
    joined: true,
    reads_all: true,
    within: true,
};

#[test]
fn a_room_sealed_before_mls_waits_for_no_key_and_an_mls_room_waits_until_this_device_joined() {
    assert!(!seal(None, Standing::default(), None).waiting());
    assert!(seal(Some(1), Standing::default(), None).waiting());
    assert!(!seal(Some(1), JOINED, None).waiting());
}

#[test]
fn a_group_with_no_seat_starts_again_once_and_one_with_the_accounts_own_once_an_opening() {
    let mut seals = Seals::default();
    assert!(seals.starts_again("dm-1-2", &lost(1, Lost::NoSeat)));
    assert!(!seals.starts_again("dm-1-2", &lost(1, Lost::NoSeat)));
    let own_seat = |group| lost(group, Lost::OwnSeat);
    assert!(
        !seals.starts_again("dm-1-2", &own_seat(2)),
        "nobody opened it"
    );

    seals.pressed = Some("dm-1-2".into());
    let not_yet_in_its_account = seal(Some(2), Standing::default(), own_seat(2).dues());
    assert!(!seals.starts_again("dm-1-2", &not_yet_in_its_account));
    assert!(!seals.starts_again("general", &own_seat(2)), "another room");
    assert!(seals.starts_again("dm-1-2", &own_seat(2)));
    assert!(
        !seals.starts_again("dm-1-2", &own_seat(3)),
        "once an opening"
    );

    seals.pressed = Some("dm-1-2".into());
    let nothing = Some(Dues::default());
    assert!(!seals.starts_again("dm-1-2", &seal(Some(4), JOINED, nothing)));
    assert!(
        !seals.starts_again("dm-1-2", &own_seat(5)),
        "it opened as it was"
    );
}
