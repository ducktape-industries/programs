//! Joining is taking a seat: anyone joins an open room or is invited into it, posting there joins,
//! leaving is always one's own and takes off the notify level, and JoinEveryone joins every
//! user to each open, unarchived room once, walking from where chat's own walk stopped.
use super::*;
use crate::Notices;
use crate::state::{LISTENING, NOTICES};

fn join(channel_id: &str, joined: bool) -> Op {
    Op::Join {
        channel_id: channel_id.into(),
        joined,
    }
}

fn seats(chat: &Chat, channel_id: &str) -> Vec<Principal> {
    let asked = Query::Members {
        channel_id: channel_id.into(),
        page: PageRequest::every(),
    };
    let Reply::Members(members) = chat.ask(asked) else {
        panic!("Members answers members");
    };
    members.items.into_iter().map(|row| row.principal).collect()
}

fn counts(chat: &Chat, channel_ids: &[&str]) -> Vec<u64> {
    let asked = Query::MemberCounts {
        channel_ids: channel_ids.iter().map(|id| (*id).to_owned()).collect(),
    };
    let Reply::MemberCounts(counts) = chat.ask(asked) else {
        panic!("MemberCounts answers counts");
    };
    counts
}

fn keyless(chat: &Chat, revoked: &[u64]) {
    let identity = ::program::MockHost::role(abi::role::IDENTITY);
    let before = (chat.store.borrow_mut().siblings)
        .remove(&identity)
        .expect("the test's identity");
    let revoked = revoked.to_vec();
    let answer: ::program::Sibling = Box::new(move |env, request| {
        let asked: Result<::identity::Query, _> = abi::decode(request);
        let Ok(::identity::Query::List { .. }) = asked else {
            return before(env, request);
        };
        let key = |number: u64| ::identity::Key {
            scheme: ::program::Scheme::Ed25519,
            key: number.to_be_bytes().to_vec(),
            label: None,
            added_at: 0,
        };
        let users = (1..=7u64).map(|number| ::identity::Account {
            number,
            card: ::identity::Card {
                name: format!("user{number}"),
                avatar: None,
                bio: None,
                updated_at: 0,
            },
            control: ::identity::Control::User {
                keys: match revoked.contains(&number) {
                    true => Vec::new(),
                    false => vec![key(number)],
                },
            },
        });
        let page = store::PageResponse {
            height: 0,
            items: users.collect(),
            next: None,
        };
        Ok(abi::encode(&::identity::Reply::Accounts(page)))
    });
    chat.store.borrow_mut().siblings.insert(identity, answer);
}

fn accounts(numbers: &[u64]) -> Vec<Principal> {
    numbers
        .iter()
        .map(|number| Principal::Account(*number))
        .collect()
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
fn posting_in_an_open_room_joins_its_author() {
    let mut chat = Chat::with_channel(PostPolicy::Open);
    chat.post(&BO, "m1", "hi", None);
    chat.post(&CY, "m2", "a reply", Some(1));
    assert_eq!(seats(&chat, "general"), [ADA, BO, CY]);
}

fn joined_lines(chat: &Chat, channel_id: &str) -> Vec<(Principal, Option<Principal>)> {
    let asked = Query::Roots {
        channel_id: channel_id.into(),
        viewer: vec![],
        page: PageRequest::every(),
    };
    let Reply::Roots(page) = chat.ask(asked) else {
        panic!("Roots answers Roots");
    };
    let lines = page.items.into_iter().rev().filter_map(|row| {
        let by = crate::joined_by(&row.message_id, &row.blocks)?.cloned();
        Some((row.author, by))
    });
    lines.collect()
}

#[test]
fn joining_or_being_added_writes_a_joined_line_and_posting_or_a_held_seat_writes_none() {
    let mut chat = Chat::with_channel(PostPolicy::Open);
    assert_eq!(joined_lines(&chat, "general"), [], "opening seats silently");
    chat.ok(&BO, join("general", true));
    chat.ok(&BO, join("general", true));
    let invite = Op::SetMembership {
        channel_id: "general".into(),
        principal: CY,
        member: true,
    };
    chat.ok(&BO, invite.clone());
    chat.ok(&ADA, invite);
    chat.ok(&BO, join("general", false));
    chat.post(&BO, "m1", "back by posting", None);
    assert_eq!(seats(&chat, "general"), [ADA, BO, CY]);
    assert_eq!(
        joined_lines(&chat, "general"),
        [(BO, None), (CY, Some(BO))],
        "one line a seat taken: never for a seat held, nor for one a post took"
    );
    let archive = Op::SetChannelArchived {
        channel_id: "general".into(),
        archived: true,
    };
    chat.ok(&ADA, archive);
    chat.ok(&CY, join("general", false));
    chat.ok(&CY, join("general", true));
    assert_eq!(
        joined_lines(&chat, "general").len(),
        2,
        "an archived room takes none"
    );
}

#[test]
fn listening_joins_an_open_room_and_leaving_takes_off_the_notify_level() {
    let mut chat = Chat::with_channel(PostPolicy::Open);
    let listen = Op::Listen {
        channel_id: "general".into(),
        listening: true,
    };
    chat.ok(&BO, listen);
    assert_eq!(seats(&chat, "general"), [ADA, BO], "All joins it");
    chat.ok(&BO, join("general", false));
    assert!(!LISTENING.has(&chat.reads(), &(2, "general".to_owned())));
    let off = Op::SetNotices {
        channel_id: "general".into(),
        notices: Some(Notices::Off),
    };
    chat.ok(&CY, off);
    chat.ok(&CY, join("general", false));
    let cut = NOTICES.get(&chat.reads(), &(3, "general".to_owned()));
    assert_eq!(cut.unwrap(), None);
}

#[test]
fn a_room_opened_inviting_seats_its_opener_and_each_invited() {
    let mut chat = Chat::default();
    let open = Op::CreateChannelInviting {
        channel_id: "team".into(),
        name: "team".into(),
        post_policy: PostPolicy::MembersOnly,
        meta: Default::default(),
        invited: vec![BO, CY],
    };
    chat.ok(&ADA, open);
    assert_eq!(seats(&chat, "team"), [ADA, BO, CY]);
    assert_eq!(counts(&chat, &["team"]), [3]);
}

#[test]
fn join_everyone_seats_each_user_in_each_open_unarchived_room_walking_on_from_where_it_stopped() {
    let mut chat = Chat::with_channel(PostPolicy::Open);
    chat.ok(&BO, create("team", PostPolicy::MembersOnly));
    chat.ok(&CY, create("old", PostPolicy::Open));
    let archive = Op::SetChannelArchived {
        channel_id: "old".into(),
        archived: true,
    };
    chat.ok(&CY, archive);
    chat.ok(&CY, create("zoo", PostPolicy::Open));
    keyless(&chat, &[6]);
    let everyone = Op::JoinEveryone { limit: 2 };
    chat.ok(&BO, everyone.clone());
    let users = accounts(&[1, 2, 3, 4, 5, 7]);
    assert_eq!(
        seats(&chat, "general"),
        users,
        "each user that holds a key, and no agent or program's own account"
    );
    assert_eq!(
        seats(&chat, "old"),
        [CY],
        "an archived room is left as it is"
    );
    assert_eq!(seats(&chat, "zoo"), [CY], "past this run's page");
    chat.ok(&ADA, everyone.clone());
    assert_eq!(seats(&chat, "team"), [BO], "members-only keeps its seats");
    assert_eq!(
        seats(&chat, "zoo"),
        users,
        "the next run goes on where chat's walk stopped"
    );
    assert_eq!(
        counts(&chat, &["general", "old", "team", "zoo"]),
        [6, 1, 1, 6],
        "an archived room is counted too"
    );
    chat.ok(&BO, join("general", false));
    chat.ok(&ADA, everyone.clone());
    chat.ok(&ADA, everyone);
    assert!(
        !seats(&chat, "general").contains(&BO),
        "a run after the last does nothing"
    );
}

fn held_by(chat: &Chat, holder: &Principal) {
    let holder = holder.account().expect("an account holds the name");
    chat.store.borrow_mut().siblings.insert(
        ::program::MockHost::role(abi::role::PROGRAMS),
        Box::new(move |_: ::program::Env, _: &[u8]| {
            let holder = Some(programs::Holder::Accounts(vec![holder]));
            Ok(abi::encode(&programs::Reply::Owner { height: 0, holder }))
        }),
    );
}

#[test]
fn rooms_listed_for_the_involved_stay_theirs_and_unjoin_takes_back_who_never_took_part() {
    let mut chat = Chat::with_channel(PostPolicy::Open);
    let listed = Op::SetChannelMeta {
        channel_id: "general".into(),
        key: crate::LISTED.into(),
        value: crate::INVOLVED.into(),
    };
    chat.ok(&ADA, listed);
    keyless(&chat, &[]);
    chat.ok(&ADA, Op::JoinEveryone { limit: 10 });
    assert_eq!(
        seats(&chat, "general"),
        [ADA],
        "a room listed for the involved is left as it is"
    );
    chat.ok(&BO, join("general", true));
    chat.post(&CY, "m1", "here", None);
    chat.post(&ADA, "m2", "<@4> look", Some(1));
    chat.post(&ADA, "m3", "<@5> asked here", None);
    held_by(&chat, &ADA);
    let unjoin = Op::UnjoinUninvolved {
        since: 0,
        until: u64::MAX,
        limit: 10,
    };
    assert_eq!(chat.refused(&BO, unjoin.clone()), code::UNAUTHORIZED);
    chat.ok(&ADA, unjoin.clone());
    let left = seats(&chat, "general");
    assert!(!left.contains(&BO), "joined and never took part: {left:?}");
    for kept in [ADA, CY, Principal::Account(4), Principal::Account(5)] {
        assert!(left.contains(&kept), "{kept:?} took part: {left:?}");
    }
    chat.ok(&BO, join("general", true));
    chat.ok(&ADA, unjoin);
    assert!(
        seats(&chat, "general").contains(&BO),
        "a run after the last does nothing"
    );
}

#[test]
fn unjoin_revoked_takes_back_the_seats_join_everyone_gave_users_that_hold_no_key() {
    let mut chat = Chat::with_channel(PostPolicy::Open);
    keyless(&chat, &[]);
    chat.ok(&ADA, Op::JoinEveryone { limit: 10 });
    assert_eq!(seats(&chat, "general"), accounts(&[1, 2, 3, 4, 5, 6, 7]));
    keyless(&chat, &[1, 6]);
    held_by(&chat, &ADA);
    let unjoin = Op::UnjoinRevoked {
        since: 0,
        until: u64::MAX,
        limit: 10,
    };
    assert_eq!(chat.refused(&BO, unjoin.clone()), code::UNAUTHORIZED);
    chat.ok(&ADA, unjoin.clone());
    assert_eq!(
        seats(&chat, "general"),
        accounts(&[1, 2, 3, 4, 5, 7]),
        "the owner keeps its room"
    );
    assert_eq!(counts(&chat, &["general"]), [6]);
    keyless(&chat, &[2]);
    chat.ok(&ADA, unjoin);
    assert!(
        seats(&chat, "general").contains(&BO),
        "a run after the last does nothing"
    );
}
