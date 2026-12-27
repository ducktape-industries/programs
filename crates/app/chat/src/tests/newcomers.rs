//! The room each person is seated in as their account is made: who names it and for which room,
//! what chat asks the subscriptions role for while one is named, and whom an activity seats.
use super::joined::{counts, join, seats};
use super::*;
use ::program::{Error, ProgramId, Sibling};
use identity_contract::{USER_CREATED_KIND, UserCreated};
use ownership_contract as ownership;
use subscriptions_contract::{Announcement, Op as Subscriptions};

const SUBSCRIPTIONS: &str = subscriptions_contract::PROGRAM;
const OWNERS_GROUP: u64 = 5;

fn owned_by(chat: &Chat, group: Option<u64>) {
    let answer: Sibling = Box::new(move |_, request| {
        let reply = match abi::decode::<ownership::Query>(request).unwrap() {
            ownership::Query::Owners => ownership::Reply::Owners(group),
            ownership::Query::InGroup { group, account } => {
                ownership::Reply::InGroup((group, account) == (OWNERS_GROUP, 1))
            }
            other => panic!("chat asks ownership only Owners and InGroup, not {other:?}"),
        };
        Ok(abi::encode(&reply))
    });
    let ownership = MockHost::role(abi::role::OWNERSHIP);
    chat.store.borrow_mut().siblings.insert(ownership, answer);
}

fn owned(post_policy: PostPolicy) -> Chat {
    let chat = Chat::with_channel(post_policy);
    owned_by(&chat, Some(OWNERS_GROUP));
    chat
}

fn sent_by(chat: &mut Chat, origin: Origin, sender: &Principal, op: Op) -> Result<(), Error> {
    chat.height += 1;
    let env = Env {
        roles: MockHost::roles_with(subscriptions_contract::ROLE, SUBSCRIPTIONS),
        ..chat.env(origin, Some(sender.clone()))
    };
    let ctx = chat.store.exec(env);
    chat.store.attempt(|| crate::Chat::execute(&ctx, op))
}

fn send(chat: &mut Chat, who: &Principal, op: Op) -> Result<(), Error> {
    sent_by(chat, signer(who), who, op)
}

fn vote(chat: &mut Chat, op: Op) -> Result<(), Error> {
    let validators = Origin::Program(MockHost::role(abi::role::VALIDATORS));
    sent_by(chat, validators, &VOICE, op)
}

fn hear(chat: &mut Chat, activity: Announcement) -> Result<(), Error> {
    let role = Origin::Program(SUBSCRIPTIONS.into());
    sent_by(chat, role, &VOICE, Op::Announced(activity))
}

fn naming(room: Option<&str>) -> Op {
    Op::SetNewcomersRoom {
        channel_id: room.map(str::to_owned),
    }
}

fn named(chat: &Chat) -> Option<String> {
    match chat.ask(Query::NewcomersRoom) {
        Reply::NewcomersRoom(room) => room,
        other => panic!("NewcomersRoom answered {other:?}"),
    }
}

fn asked_of_subscriptions(chat: &Chat) -> Vec<Subscriptions> {
    let to = ProgramId::from(SUBSCRIPTIONS);
    let emitted = chat.store.take_emitted().into_iter();
    let asked = emitted.filter(|emitted| emitted.message.target == to);
    asked
        .map(|emitted| abi::decode(&emitted.message.payload).unwrap())
        .collect()
}

fn came(account: u64) -> Announcement {
    Announcement {
        n: 1,
        addresses: vec![ducklink::path("identity", &[&account.to_string()]).unwrap()],
        kind: USER_CREATED_KIND.into(),
        by: None,
        height: 1,
        text: "Bo joined the network".into(),
        settles: false,
        asks: false,
        closed: false,
        related: Vec::new(),
        event: abi::encode(&UserCreated { account }),
    }
}

fn joined_lines(chat: &Chat) -> Vec<(String, Principal, String, Option<String>)> {
    use conversations::{Carried, Op as Conversations};
    let lines = chat.sent().into_iter().filter_map(|op| match op {
        Conversations::Relay {
            resource,
            author,
            write: Carried::Notify { notice, text, .. },
        } => Some((resource.id, author, notice.kind, text)),
        _ => None,
    });
    lines.collect()
}

#[test]
fn a_person_whose_account_is_made_is_seated_in_the_named_room_once_as_if_they_joined() {
    let mut chat = owned(PostPolicy::Open);
    send(&mut chat, &ADA, naming(Some("general"))).unwrap();
    assert_eq!(named(&chat).as_deref(), Some("general"));
    chat.sent();
    hear(&mut chat, came(2)).unwrap();
    assert_eq!(seats(&chat, "general"), [ADA, BO]);
    let line = ("general".into(), BO, crate::JOINED.into(), None);
    assert_eq!(joined_lines(&chat), [line], "with no one who added them");
    hear(&mut chat, came(2)).unwrap();
    assert_eq!(joined_lines(&chat), [], "a seat held is not taken again");
    assert_eq!(counts(&chat, &["general"]), [2]);
    chat.ok(&BO, join("general", false));
    assert_eq!(seats(&chat, "general"), [ADA], "leaving it is theirs");
}

#[test]
fn an_activity_seats_no_one_but_who_identity_says_came() {
    let mut chat = owned(PostPolicy::Open);
    hear(&mut chat, came(2)).unwrap();
    assert_eq!(seats(&chat, "general"), [ADA], "no room is named");
    send(&mut chat, &ADA, naming(Some("general"))).unwrap();
    let another_kind = Announcement {
        kind: "renamed".into(),
        ..came(2)
    };
    hear(&mut chat, another_kind).unwrap();
    let another_program = Announcement {
        addresses: vec!["@acme/identity/2".into()],
        ..came(2)
    };
    hear(&mut chat, another_program).unwrap();
    let nowhere = Announcement {
        addresses: Vec::new(),
        ..came(2)
    };
    hear(&mut chat, nowhere).unwrap();
    for (origin, sender) in [
        (signer(&BO), BO),
        (signer(&FORGE), FORGE),
        (Origin::Program("identity".into()), VOICE),
    ] {
        let forged = sent_by(&mut chat, origin, &sender, Op::Announced(came(2)));
        assert_eq!(forged.unwrap_err().code, code::UNAUTHORIZED);
    }
    assert_eq!(seats(&chat, "general"), [ADA]);
}

#[test]
fn while_the_named_room_is_archived_or_members_only_no_one_is_seated_and_the_name_stays() {
    let policy = |post_policy| Op::SetPostPolicy {
        channel_id: "general".into(),
        post_policy,
    };
    let archive = |archived| Op::SetChannelArchived {
        channel_id: "general".into(),
        archived,
    };
    let closings = [
        (policy(PostPolicy::MembersOnly), policy(PostPolicy::Open)),
        (archive(true), archive(false)),
    ];
    for (closed, opened) in closings {
        let mut chat = owned(PostPolicy::Open);
        send(&mut chat, &ADA, naming(Some("general"))).unwrap();
        chat.ok(&ADA, closed);
        hear(&mut chat, came(2)).unwrap();
        assert_eq!(seats(&chat, "general"), [ADA]);
        assert_eq!(named(&chat).as_deref(), Some("general"));
        chat.ok(&ADA, opened);
        hear(&mut chat, came(3)).unwrap();
        assert_eq!(seats(&chat, "general"), [ADA, CY]);
    }
}

#[test]
fn chat_hears_of_accounts_only_while_a_room_is_named() {
    let mut chat = owned(PostPolicy::Open);
    let address = || ducklink::path("identity", &[]).unwrap();
    send(&mut chat, &ADA, naming(Some("general"))).unwrap();
    let subscribe = Subscriptions::SubscribeToPublic {
        address: address(),
        deliver: crate::announced_as(),
    };
    assert_eq!(asked_of_subscriptions(&chat), [subscribe]);
    let handed = Announcement::payload(&crate::announced_as(), &came(2));
    assert_eq!(handed, abi::encode(&Op::Announced(came(2))));
    send(&mut chat, &ADA, naming(None)).unwrap();
    let unsubscribe = Subscriptions::Unsubscribe { address: address() };
    assert_eq!(asked_of_subscriptions(&chat), [unsubscribe]);
    assert_eq!(named(&chat), None);
}

#[test]
fn the_vote_or_a_member_of_the_networks_owners_names_the_room() {
    let mut chat = owned(PostPolicy::Open);
    for op in [naming(Some("general")), naming(None)] {
        let refused = send(&mut chat, &BO, op).unwrap_err();
        assert_eq!(refused.code, code::UNAUTHORIZED);
        let next = "Ask one of them to send this op";
        assert!(refused.to_string().ends_with(next), "{refused}");
    }
    owned_by(&chat, None);
    let refused = send(&mut chat, &ADA, naming(Some("general"))).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED, "it has no owners yet");
    assert_eq!(named(&chat), None);
    vote(&mut chat, naming(Some("general"))).unwrap();
    assert_eq!(named(&chat).as_deref(), Some("general"));
    vote(&mut chat, naming(None)).unwrap();
    assert_eq!(named(&chat), None);
}

#[test]
fn a_room_that_would_seat_no_one_is_refused_and_the_one_named_before_stays() {
    let mut chat = owned(PostPolicy::Open);
    chat.ok(&ADA, create("team", PostPolicy::MembersOnly));
    chat.ok(&ADA, create("old", PostPolicy::Open));
    let archive = Op::SetChannelArchived {
        channel_id: "old".into(),
        archived: true,
    };
    chat.ok(&ADA, archive);
    chat.ok(&ADA, super::channels::open_dm(2));
    send(&mut chat, &ADA, naming(Some("general"))).unwrap();
    for (room, reason) in [
        ("nowhere", code::NOT_FOUND),
        ("dm-1-2", code::UNAUTHORIZED),
        ("team", code::WRONG_STATE),
        ("old", code::WRONG_STATE),
    ] {
        let refused = send(&mut chat, &ADA, naming(Some(room))).unwrap_err();
        assert_eq!(refused.code, reason, "{room}");
    }
    assert_eq!(named(&chat).as_deref(), Some("general"));
}

#[test]
fn with_no_program_at_the_subscriptions_role_a_room_is_refused_and_none_is_still_named() {
    let mut chat = owned(PostPolicy::Open);
    let unheard = chat.refused(&ADA, naming(Some("general")));
    assert_eq!(unheard, code::WRONG_STATE);
    send(&mut chat, &ADA, naming(Some("general"))).unwrap();
    chat.ok(&ADA, naming(None));
    assert_eq!(named(&chat), None);
}
