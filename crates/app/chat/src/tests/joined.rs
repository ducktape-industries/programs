//! Joining is taking a seat: anyone joins an open room or is invited into it, posting there joins,
//! and leaving is always one's own and takes off the notify level.
use super::*;

pub(super) fn join(channel_id: &str, joined: bool) -> Op {
    Op::Join {
        channel_id: channel_id.into(),
        joined,
    }
}

pub(super) fn seats(chat: &Chat, channel_id: &str) -> Vec<Principal> {
    let asked = Query::Members {
        channel_id: channel_id.into(),
        page: PageRequest::every(),
    };
    let Reply::Members(members) = chat.ask(asked) else {
        panic!("Members answers members");
    };
    members.items.into_iter().map(|row| row.principal).collect()
}

pub(super) fn counts(chat: &Chat, channel_ids: &[&str]) -> Vec<u64> {
    let asked = Query::MemberCounts {
        channel_ids: channel_ids.iter().map(|id| (*id).to_owned()).collect(),
    };
    let Reply::MemberCounts(counts) = chat.ask(asked) else {
        panic!("MemberCounts answers counts");
    };
    counts
}

#[test]
fn anyone_joins_an_open_room_and_leaves_it_and_its_count_follows() {
    let mut chat = Chat::with_channel(PostPolicy::Open);
    assert_eq!(seats(&chat, "general"), [ADA], "its opener joined it");
    chat.ok(&BO, join("general", true));
    chat.ok(&BO, join("general", true));
    assert_eq!(seats(&chat, "general"), [ADA, BO]);
    assert_eq!(counts(&chat, &["general", "nowhere"]), [2, 0]);
    chat.ok(&BO, join("general", false));
    chat.ok(&ADA, join("general", false));
    assert_eq!(seats(&chat, "general"), [], "its owner leaves too");
    assert_eq!(counts(&chat, &["general"]), [0]);
}

fn has_people(chat: &Chat, room: &str) -> Option<bool> {
    <crate::program::Chat as rooms_trait::Rooms>::has_people(&chat.reads(), room.into()).unwrap()
}

fn shared_across(chat: &Chat, room: &str) -> bool {
    <crate::program::Chat as rooms_trait::Rooms>::shared_across(&chat.reads(), room.into()).unwrap()
}

#[test]
fn a_room_of_agents_has_people_from_when_one_sits_down_until_the_last_leaves_or_a_link_brings_them()
{
    let mut chat = Chat::default();
    while !crate::people::note_page(&chat.next(&ADA), 1).unwrap() {}
    chat.ok(&Principal::Account(AGENT), create("yard", PostPolicy::Open));
    chat.ok(&VOICE, join("yard", true));
    assert_eq!(seats(&chat, "yard").len(), 2);
    assert_eq!(has_people(&chat, "yard"), Some(false));
    chat.ok(&BO, join("yard", true));
    assert_eq!(has_people(&chat, "yard"), Some(true));
    chat.ok(&BO, join("yard", false));
    assert_eq!(has_people(&chat, "yard"), Some(false));
    assert!(!shared_across(&chat, "yard"));
    let over_a_link = crate::Peer {
        link: 7,
        channel_id: "yard".into(),
    };
    crate::state::PEERS.put(&chat.next(&ADA), &"yard".to_owned(), &over_a_link);
    assert_eq!(has_people(&chat, "yard"), Some(true));
    assert!(shared_across(&chat, "yard"));
    assert_eq!(has_people(&chat, "nowhere"), None);
    assert!(!shared_across(&chat, "nowhere"));
}

#[test]
fn the_people_seated_before_they_were_noted_are_told_by_the_seats_until_the_walk_notes_them() {
    let mut chat = Chat::with_channel(PostPolicy::Open);
    chat.ok(&Principal::Account(AGENT), create("yard", PostPolicy::Open));
    let ada_in_general = ("general".to_owned(), 1);
    crate::people::SEATED.remove(&chat.next(&ADA), &ada_in_general);
    let says = |chat: &Chat| ["general", "yard"].map(|room| has_people(chat, room));
    assert_eq!(says(&chat), [Some(true), Some(false)]);
    while !crate::people::note_page(&chat.next(&ADA), 1).unwrap() {}
    assert!(crate::people::SEATED.has(&chat.reads(), &ada_in_general));
    assert_eq!(says(&chat), [Some(true), Some(false)]);
}

#[test]
fn a_members_only_room_takes_whom_its_owner_seats_and_anyone_in_it_leaves() {
    let mut chat = Chat::with_channel(PostPolicy::MembersOnly);
    assert_eq!(chat.refused(&BO, join("general", true)), code::UNAUTHORIZED);
    let seat = Op::SetMembership {
        channel_id: "general".into(),
        principal: BO,
        member: true,
    };
    chat.ok(&ADA, seat);
    assert_eq!(seats(&chat, "general"), [ADA, BO]);
    chat.ok(&BO, join("general", false));
    assert_eq!(seats(&chat, "general"), [ADA]);
}

#[test]
fn anyone_invites_another_into_an_open_room() {
    let mut chat = Chat::with_channel(PostPolicy::Open);
    let invite = Op::SetMembership {
        channel_id: "general".into(),
        principal: CY,
        member: true,
    };
    chat.ok(&BO, invite);
    assert_eq!(seats(&chat, "general"), [ADA, CY]);
}

#[test]
fn a_number_nobody_has_is_seated_nowhere() {
    let nobody = Principal::Account(999_999);
    let mut chat = Chat::with_channel(PostPolicy::Open);
    let invite = Op::SetMembership {
        channel_id: "general".into(),
        principal: nobody.clone(),
        member: true,
    };
    assert_eq!(chat.refused(&ADA, invite), code::INVALID_INPUT);
    assert_eq!(seats(&chat, "general"), [ADA]);
    let open = Op::CreateChannelInviting {
        channel_id: "team".into(),
        name: "team".into(),
        post_policy: PostPolicy::MembersOnly,
        meta: Default::default(),
        invited: vec![BO, nobody],
    };
    assert_eq!(chat.refused(&ADA, open), code::INVALID_INPUT);
}

#[test]
fn a_room_opened_inviting_seats_its_opener_and_each_invited() {
    let mut chat = Chat::default();
    let open = Op::CreateChannelInviting {
        channel_id: "team".into(),
        name: "team".into(),
        post_policy: PostPolicy::MembersOnly,
        meta: Default::default(),
        invited: vec![BO, ADA, CY],
    };
    chat.ok(&ADA, open);
    assert_eq!(seats(&chat, "team"), [ADA, BO, CY]);
    assert_eq!(counts(&chat, &["team"]), [3]);
    let opened: crate::OpenedRoom = abi::decode(&chat.store.borrow().output).unwrap();
    let seated = [
        "user1 (account 1)",
        "user2 (account 2)",
        "user3 (account 3)",
    ];
    assert_eq!(opened.channel_id, "team");
    assert_eq!(opened.seated, seated);
}

#[test]
fn a_room_no_seat_was_given_in_since_counts_are_kept_is_counted_from_its_seats() {
    let mut chat = Chat::with_channel(PostPolicy::Open);
    chat.ok(&BO, join("general", true));
    let ctx = chat.next(&ADA);
    crate::state::SEAT_COUNTS.remove(&ctx, &"general".to_owned());
    assert_eq!(counts(&chat, &["general"]), [2]);
    chat.ok(&CY, join("general", true));
    assert_eq!(counts(&chat, &["general"]), [3]);
}
