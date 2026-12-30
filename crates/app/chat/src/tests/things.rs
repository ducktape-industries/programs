//! What a list says of chat's rooms, read the way a sidebar reads it: the room each link leads into,
//! and the rooms a reader has, the direct ones by when they were last spoken in, as whoever keeps the
//! conversations says.
use store::things::Thing;

use super::*;

fn direct(counterpart: u64) -> Op {
    Op::CreateDmChannel {
        counterpart,
        name: "the two of them".into(),
    }
}

fn adas_rooms() -> Chat {
    let mut chat = Chat::with_channel(PostPolicy::Open);
    let keys = (1..=7u64).map(|number| (number.to_be_bytes().to_vec(), number));
    chat.store.identity(identity_role::mock::Roster {
        keys: keys.collect(),
        ..roster().into()
    });
    chat.ok(&BO, create("team", PostPolicy::Open));
    chat.ok(&ADA, direct(2));
    chat.ok(&ADA, direct(3));
    chat.ok(&BO, direct(3));
    chat
}

fn line(room: &str, title: &str) -> Thing {
    Thing::named(vec![room.to_owned()], title).found()
}

#[test]
fn a_link_into_a_room_leads_to_its_line_and_one_archived_or_of_two_others_leaves_every_list() {
    let mut chat = adas_rooms();
    let archived = Op::SetChannelArchived {
        channel_id: "team".into(),
        archived: true,
    };
    chat.ok(&BO, archived);
    let paths: [&[&str]; 6] = [
        &["general", "4"],
        &["team"],
        &["dm-1-2"],
        &["dm-2-3"],
        &["nowhere"],
        &[],
    ];
    let reader = chat.env(signer(&ADA), None);
    let said = conformance::things::of::<crate::Chat>(&chat.store, reader, &paths);
    let expected = [
        Some(line("general", "#general")),
        Some(line("team", "#team").leaves_lists()),
        Some(line("dm-1-2", "user2")),
        Some(Thing::named(vec!["dm-2-3".into()], "").leaves_lists()),
        None,
        Some(Thing::default()),
    ];
    assert_eq!(said, expected);
}

#[test]
fn a_reader_is_listed_the_rooms_they_sit_in_and_then_whom_they_spoke_with_last() {
    let chat = adas_rooms();
    let listed = |who: Origin, limit| {
        conformance::things::listed::<crate::Chat>(&chat.store, chat.env(who, None), limit)
    };
    let (general, bo, cy) = (
        line("general", "#general"),
        line("dm-1-2", "user2"),
        line("dm-1-3", "user3"),
    );
    for limit in [1, 20] {
        chat.standing(&[]);
        assert_eq!(
            listed(signer(&ADA), limit),
            [general.clone(), cy.clone(), bo.clone()],
            "one nobody spoke in stands by when it was made, {limit} at a time"
        );
        chat.standing(&[("dm-1-2", 1, 90_000), ("dm-1-3", 2, 80_000)]);
        assert_eq!(
            listed(signer(&ADA), limit),
            [general.clone(), bo.clone(), cy.clone()],
            "{limit} at a time"
        );
        assert_eq!(listed(Origin::Signed(Vec::new()), limit), []);
    }
}
