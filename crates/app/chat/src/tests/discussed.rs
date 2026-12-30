//! What chat answers of its rooms to whoever keeps their conversations, what it tells it as a room
//! changes, and what it does as a write lands in one.
use ::program::{Error, code};
use abi::open::Open;
use conversations::{Access, Posting, Readers};
use identity_role::mock::HostIdentity as _;
use written_trait::{Did, Written};

use super::{ADA, BO, CONVERSATIONS, CY, Chat, Messaging, roster};
use crate::{Op, PostPolicy, Principal, Query, Reply};

fn discussable(chat: &Chat, id: &str) -> Option<Access> {
    let asked = Query::Discussable {
        kind: crate::discussed::ROOM.into(),
        id: id.into(),
    };
    match chat.ask(asked) {
        Reply::Discussable(access) => access,
        other => panic!("discussable answers its access: {other:?}"),
    }
}

fn may_post(chat: &Chat, id: &str, sender: &Principal) -> bool {
    let asked = Query::MayPost {
        kind: crate::discussed::ROOM.into(),
        id: id.into(),
        sender: sender.clone(),
    };
    match chat.ask(asked) {
        Reply::MayPost(may) => may,
        other => panic!("may_post answers a yes or a no: {other:?}"),
    }
}

fn seated(chat: &Chat, who: &Principal) -> bool {
    let asked = Query::Seated {
        principal: who.clone(),
        channel_ids: vec!["general".into()],
    };
    chat.ask(asked) == Reply::Seated(vec!["general".into()])
}

fn posted(author: &Principal, mentions: &[u64], notice: bool) -> Written {
    let did = Did::Posted {
        thread: None,
        blocks: messaging_trait::parse_message("hello").into(),
        notice,
        mentions: mentions.to_vec(),
    };
    Written {
        resource: crate::discussed::resource("general"),
        seq: 1,
        message_id: "m1".into(),
        author: author.clone(),
        did: did.into(),
    }
}

fn told(chat: &mut Chat, by: &Principal, written: Written) -> Result<(), Error> {
    let ctx = chat.next(by);
    let op = written_trait::Op::Written(written);
    (chat.store).attempt(|| written_trait::take::<crate::Chat>(&ctx, op))
}

#[test]
fn an_open_room_is_read_and_posted_in_by_anyone() {
    let chat = Chat::with_channel(PostPolicy::Open);
    let access = discussable(&chat, "general").unwrap();
    assert_eq!(access.readers, Readers::Anyone);
    assert_eq!(access.posting, Posting::Anyone);
    assert_eq!(access.group, None);
    assert!(access.hears_posts);
    assert_eq!(discussable(&chat, "nowhere"), None);
    let other_kind = Query::Discussable {
        kind: "page".into(),
        id: "general".into(),
    };
    assert_eq!(chat.ask(other_kind), Reply::Discussable(None));
}

#[test]
fn a_members_only_room_asks_chat_who_posts() {
    let mut chat = Chat::with_channel(PostPolicy::MembersOnly);
    let access = discussable(&chat, "general").unwrap();
    assert_eq!(access.posting, Posting::Asked);
    assert!(access.group.is_some());
    assert!(may_post(&chat, "general", &ADA));
    assert!(!may_post(&chat, "general", &BO));
    let seat = Op::SetMembership {
        channel_id: "general".into(),
        principal: BO,
        member: true,
    };
    chat.ok(&ADA, seat);
    assert!(may_post(&chat, "general", &BO));
    assert_eq!(chat.follows(), vec![("general".into(), 2, true)]);
    let unseat = Op::SetMembership {
        channel_id: "general".into(),
        principal: BO,
        member: false,
    };
    chat.ok(&ADA, unseat);
    assert!(!may_post(&chat, "general", &BO));
    assert_eq!(chat.follows(), vec![("general".into(), 2, false)]);
}

#[test]
fn a_direct_room_is_read_by_its_two_peers() {
    let mut chat = Chat::default();
    let dm = Op::CreateDmChannel {
        counterpart: 2,
        name: "ada and bo".into(),
    };
    chat.ok(&ADA, dm);
    let access = discussable(&chat, "dm-1-2").unwrap();
    assert_eq!(access.readers, Readers::Peers(vec![1, 2]));
    assert_eq!(access.posting, Posting::Asked);
    assert_eq!(
        chat.follows(),
        vec![("dm-1-2".into(), 1, true), ("dm-1-2".into(), 2, true)]
    );
}

#[test]
fn a_blocked_account_opens_no_direct_room_and_writes_in_none_and_in_every_other_room_as_before() {
    let mut chat = Chat::with_channel(PostPolicy::MembersOnly);
    let dm = |counterpart| Op::CreateDmChannel {
        counterpart,
        name: "direct".into(),
    };
    chat.ok(&ADA, dm(2));
    chat.store.moderated_identity(roster(), &[(2, 1), (3, 1)]);
    assert!(!may_post(&chat, "dm-1-2", &ADA));
    assert!(may_post(&chat, "dm-1-2", &BO));
    assert_eq!(chat.refused(&ADA, dm(3)), code::UNAUTHORIZED);
    assert!(may_post(&chat, "general", &ADA));
}

#[test]
fn archiving_closes_a_room_and_retells_it() {
    let mut chat = Chat::with_channel(PostPolicy::Open);
    let archive = Op::SetChannelArchived {
        channel_id: "general".into(),
        archived: true,
    };
    chat.ok(&ADA, archive);
    assert_eq!(
        discussable(&chat, "general").unwrap().posting,
        Posting::Closed
    );
    let retell = Messaging::Changed {
        resource: crate::discussed::resource("general"),
        news: messaging_trait::News::Access,
    };
    assert_eq!(chat.sent(), vec![retell]);
}

#[test]
fn a_chat_link_names_its_room_and_a_message_link_its_seq() {
    let chat = Chat::with_channel(PostPolicy::Open);
    let link = |tail: &[&str]| {
        chat.ask(Query::Link {
            tail: tail.iter().map(|part| part.to_string()).collect(),
        })
    };
    let named = |seq| {
        Some(conversations::Linked {
            kind: "room".to_owned(),
            id: "general".to_owned(),
            seq,
        })
    };
    assert_eq!(link(&["general", "7"]), Reply::Link(named(Some(7))));
    assert_eq!(link(&["general"]), Reply::Link(named(None)));
    assert_eq!(link(&["general", "7", "8"]), Reply::Link(None));
    assert_eq!(link(&["general", "seven"]), Reply::Link(None));
}

#[test]
fn only_whoever_keeps_the_conversations_tells_chat_of_a_write_and_its_author_takes_a_seat() {
    let mut chat = Chat::with_channel(PostPolicy::Open);
    for stranger in [BO, super::FORGE] {
        let refused = told(&mut chat, &stranger, posted(&BO, &[], false));
        assert_eq!(refused.unwrap_err().code, code::UNAUTHORIZED);
    }
    assert!(!seated(&chat, &BO));
    told(&mut chat, &CONVERSATIONS, posted(&BO, &[], false)).unwrap();
    assert!(seated(&chat, &BO));
    assert_eq!(chat.follows(), vec![("general".into(), 2, true)]);
}

#[test]
fn chat_wants_to_be_told_of_the_writes_in_its_rooms_and_of_no_others() {
    let chat = Chat::with_channel(PostPolicy::Open);
    let hears = |kind: &str, id: &str| {
        let asked = written_trait::Query::Hears {
            kind: kind.into(),
            id: id.into(),
        };
        let answered = written_trait::answer::<crate::Chat>(&chat.reads(), asked);
        let written_trait::Reply::Hears(hears) = answered.unwrap();
        hears
    };
    assert!(hears(crate::discussed::ROOM, "general"));
    assert!(!hears(crate::discussed::ROOM, "nowhere"));
    assert!(!hears("page", "general"));
}

#[test]
#[allow(deprecated)]
fn what_told_chat_of_writes_before_the_trait_is_refused_and_what_it_once_kept_is_nowhere() {
    let mut chat = Chat::with_channel(PostPolicy::Open);
    let told = conversations::Told {
        kind: crate::discussed::ROOM.into(),
        id: "general".into(),
        seq: 1,
        message_id: "m1".into(),
        author: BO,
        event: conversations::Event::Deleted,
    };
    let refused = chat.refused(&CONVERSATIONS, Op::Told(told.clone()));
    assert_eq!(refused, code::INVALID_INPUT);
    let refused = chat.refused(&CONVERSATIONS, Op::Written(told.into()));
    assert_eq!(refused, code::INVALID_INPUT);
    let Reply::Held(held) = chat.ask(Query::Held { limit: 5 }) else {
        panic!("Held answers rows");
    };
    assert!(held.rows.is_empty());
    let holds = Query::Holds {
        message_id: "m1".into(),
    };
    assert_eq!(chat.ask(holds), Reply::Holds(false));
}

#[test]
fn a_post_of_blocks_chat_does_not_know_seats_its_author_and_a_write_of_a_later_kind_does_nothing() {
    let mut chat = Chat::with_channel(PostPolicy::Open);
    let written = |did| Written {
        did,
        ..posted(&BO, &[], false)
    };
    let of_later = written(Open::carried(vec![200, 1]));
    told(&mut chat, &CONVERSATIONS, of_later).unwrap();
    assert!(!seated(&chat, &BO));
    let post = Did::Posted {
        thread: None,
        blocks: Open::carried(vec![1, 0, 0, 0, 250, 7]),
        notice: false,
        mentions: Vec::new(),
    };
    told(&mut chat, &CONVERSATIONS, written(post.into())).unwrap();
    assert!(seated(&chat, &BO));
}

#[test]
fn a_notice_seats_no_one() {
    let mut chat = Chat::with_channel(PostPolicy::Open);
    told(&mut chat, &CONVERSATIONS, posted(&BO, &[], true)).unwrap();
    assert!(!seated(&chat, &BO));
}

#[test]
fn a_room_listed_for_the_involved_seats_whom_a_post_mentions() {
    let mut chat = Chat::with_channel(PostPolicy::Open);
    let listed = Op::SetChannelMeta {
        channel_id: "general".into(),
        key: crate::LISTED.into(),
        value: crate::INVOLVED.into(),
    };
    chat.ok(&ADA, listed);
    told(&mut chat, &CONVERSATIONS, posted(&BO, &[3], false)).unwrap();
    assert!(seated(&chat, &BO));
    assert!(seated(&chat, &CY));
}

#[test]
fn a_join_writes_its_joined_line_as_the_joiner() {
    let mut chat = Chat::with_channel(PostPolicy::Open);
    let join = Op::Join {
        channel_id: "general".into(),
        joined: true,
    };
    chat.ok(&BO, join);
    let line = |who, words| ("general".to_owned(), who, crate::JOINED.to_owned(), words);
    assert_eq!(chat.joined_lines(), [line(BO, None)]);
    let add = Op::SetMembership {
        channel_id: "general".into(),
        principal: CY,
        member: true,
    };
    chat.ok(&BO, add);
    let added = line(CY, Some("added by <@2>".into()));
    assert_eq!(chat.joined_lines(), [added]);
}

#[test]
fn beside_conversations_itself_chat_registers_what_its_sealed_rooms_need_as_it_is_founded() {
    let mut chat = Chat::default();
    let ctx = chat.next(&Principal::Root);
    <crate::Chat as ::program::Program>::init(&ctx, &[]).unwrap();
    let register = conversations::Op::Register {
        hooks: crate::sealing::hooks(),
    };
    let (sealed_only, news) = crate::sealing::sealing_tags();
    let sealing = conversations::Op::RegisterSealing { sealed_only, news };
    let to = ::program::ProgramId::from(conversations::PROGRAM);
    let emitted = chat.store.take_emitted().into_iter();
    let by_name: Vec<conversations::Op> = emitted
        .filter(|emitted| emitted.message.target == to)
        .filter_map(|emitted| abi::decode(&emitted.message.payload).ok())
        .collect();
    assert_eq!(by_name, [register, sealing]);
}

#[test]
fn a_room_is_labelled_by_its_name_and_its_link_path() {
    let chat = Chat::with_channel(PostPolicy::Open);
    let label = |id: &str| match chat.ask(Query::Label {
        kind: crate::discussed::ROOM.into(),
        id: id.into(),
    }) {
        Reply::Label(label) => label,
        other => panic!("Label answers a label: {other:?}"),
    };
    let named = conversations::Label {
        title: chat.channel().name,
        path: vec!["general".into()],
    };
    assert_eq!(label("general"), Some(named));
    assert_eq!(label("absent"), None);
}

#[test]
fn a_direct_room_is_labelled_by_the_two_as_they_are_named_now_whatever_its_opener_wrote() {
    let mut chat = Chat::default();
    let dm = Op::CreateDmChannel {
        counterpart: 2,
        name: "an old name".into(),
    };
    chat.ok(&ADA, dm);
    let asked = Query::Label {
        kind: crate::discussed::ROOM.into(),
        id: "dm-1-2".into(),
    };
    let Reply::Label(Some(label)) = chat.ask(asked) else {
        panic!("a direct room has a label");
    };
    assert_eq!(label.title, "user1 · user2");
    let room = crate::state::channel(&chat.reads(), "dm-1-2").unwrap();
    let to = |reader| crate::discussed::called(&chat.reads(), &room, Some(reader)).unwrap();
    assert_eq!((to(1), to(2)), ("user2".into(), "user1".into()));
}

#[test]
fn a_direct_room_is_heard_whole_by_its_one_agent_peer_and_no_other_room_states_a_hearing() {
    let chat = Chat::default();
    let hearing = |id: String| match chat.ask(Query::Hearing {
        kind: crate::discussed::ROOM.into(),
        id,
    }) {
        Reply::Hearing(hearing) => hearing,
        other => panic!("Hearing answers Hearing, not {other:?}"),
    };
    let the_agent_hears_it_whole = conversations::Hearing {
        owner: Some(crate::tests::AGENT),
        level: conversations::Level::All,
    };
    assert_eq!(
        hearing(crate::dm_channel_id(1, crate::tests::AGENT)),
        Some(the_agent_hears_it_whole)
    );
    assert_eq!(hearing(crate::dm_channel_id(1, 2)), None, "two people");
    let linked_here = crate::foreign_dm_channel_id(crate::tests::AGENT, 15, 1);
    let the_agent_hears_its_linked_room = conversations::Hearing {
        owner: Some(crate::tests::AGENT),
        level: conversations::Level::All,
    };
    assert_eq!(
        hearing(linked_here),
        Some(the_agent_hears_its_linked_room),
        "linked to another network"
    );
    let agent_there = crate::foreign_dm_channel_id(1, crate::tests::AGENT, 1);
    assert_eq!(
        hearing(agent_there),
        None,
        "the peer there is no account here"
    );
    assert_eq!(hearing("general".into()), None, "not a direct room");
}

#[test]
fn a_room_counts_each_account_holding_a_seat_in_it_as_taking_part() {
    let mut chat = Chat::with_channel(PostPolicy::Open);
    let in_room = |chat: &Chat, id: &str| match chat.ask(Query::InRoom {
        kind: crate::discussed::ROOM.into(),
        id: id.into(),
        accounts: vec![3, 2, 1],
    }) {
        Reply::InRoom(accounts) => accounts,
        other => panic!("InRoom answers accounts, not {other:?}"),
    };
    assert_eq!(in_room(&chat, "general"), vec![1]);
    let seat = Op::SetMembership {
        channel_id: "general".into(),
        principal: CY,
        member: true,
    };
    chat.ok(&ADA, seat);
    assert_eq!(in_room(&chat, "general"), vec![3, 1]);
    assert_eq!(in_room(&chat, "absent"), Vec::<u64>::new());
}

#[test]
fn a_room_lets_a_message_name_this_networks_accounts_and_another_networks_only_once_linked() {
    let chat = Chat::with_channel(PostPolicy::Open);
    let afar = crate::FOREIGN + 7;
    let nameable = |chat: &Chat, kind: &str| match chat.ask(Query::Nameable {
        kind: kind.into(),
        id: "general".into(),
        accounts: vec![3, afar, 1],
    }) {
        Reply::Nameable(accounts) => accounts,
        other => panic!("Nameable answers accounts, not {other:?}"),
    };
    assert_eq!(nameable(&chat, crate::discussed::ROOM), vec![3, 1]);
    assert_eq!(nameable(&chat, "page"), Vec::<u64>::new());
}

#[test]
fn a_room_is_called_what_it_is_by_the_key_its_owner_is_kept_under() {
    let chat = Chat::with_channel(PostPolicy::Open);
    let called = |key: Vec<u8>| {
        let what = resource_trait::What::Item { key };
        let ctx = chat.reads();
        let named = <crate::Chat as resource_trait::Resources>::describe(&ctx, what).unwrap();
        named.and_then(|named| named.label).map(|label| label.path)
    };
    let there = Some(vec!["general".to_owned()]);
    assert_eq!(called(crate::owned_key("general")), there);
    assert_eq!(called(crate::owned_key("gone")), None);
    assert_eq!(called(b"else/general".to_vec()), None);
}
