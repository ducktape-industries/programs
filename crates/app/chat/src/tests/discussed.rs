//! What chat answers conversations about its rooms, and what it tells conversations as a room
//! changes or a write lands in one.
use ::program::code;
use abi::open::Open;
use conversations::{Access, Carried, Event, Posting, Readers, Told};
use identity_contract::mock::HostIdentity as _;

use super::{ADA, BO, CONVERSATIONS, CY, Chat, roster};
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

fn posted(author: &Principal, mentions: &[u64], notice: bool) -> Told {
    Told {
        kind: crate::discussed::ROOM.into(),
        id: "general".into(),
        seq: 1,
        message_id: "m1".into(),
        author: author.clone(),
        event: Event::Posted {
            thread: None,
            blocks: conversations::parse_message("hello"),
            notice,
            mentions: mentions.to_vec(),
        },
    }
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
    chat.store
        .moderated_identity(roster(), &[(2, 1), (3, 1)], &[]);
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
    let retell = conversations::Op::Retell {
        kind: crate::discussed::ROOM.into(),
        id: "general".into(),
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
fn only_conversations_tells_chat_of_a_write_and_its_author_takes_a_seat() {
    let mut chat = Chat::with_channel(PostPolicy::Open);
    let told = Op::Told(posted(&BO, &[], false));
    assert_eq!(chat.refused(&BO, told.clone()), code::UNAUTHORIZED);
    chat.ok(&CONVERSATIONS, told);
    assert!(seated(&chat, &BO));
    assert_eq!(chat.follows(), vec![("general".into(), 2, true)]);
}

#[test]
fn a_post_of_blocks_chat_does_not_know_seats_its_author_and_a_write_of_a_later_kind_does_nothing() {
    let mut chat = Chat::with_channel(PostPolicy::Open);
    let written = |writing| {
        Op::Written(conversations::Written {
            writing,
            ..posted(&BO, &[], false).into()
        })
    };
    chat.ok(&CONVERSATIONS, written(Open::carried(vec![200, 1])));
    assert!(!seated(&chat, &BO));
    let post = conversations::Writing::Posted {
        thread: None,
        blocks: Open::carried(vec![1, 0, 0, 0, 250, 7]),
        notice: false,
        mentions: Vec::new(),
    };
    chat.ok(&CONVERSATIONS, written(post.into()));
    assert!(seated(&chat, &BO));
}

#[test]
fn a_notice_seats_no_one() {
    let mut chat = Chat::with_channel(PostPolicy::Open);
    chat.ok(&CONVERSATIONS, Op::Told(posted(&BO, &[], true)));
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
    chat.ok(&CONVERSATIONS, Op::Told(posted(&BO, &[3], false)));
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
    let lines: Vec<_> = chat
        .sent()
        .into_iter()
        .filter_map(|op| match op {
            conversations::Op::Relay {
                resource,
                author,
                write: Carried::Notify { notice, text, .. },
            } => Some((resource.id, author, notice.kind, text)),
            _ => None,
        })
        .collect();
    assert_eq!(
        lines,
        vec![("general".into(), BO, crate::JOINED.into(), None)]
    );
    let add = Op::SetMembership {
        channel_id: "general".into(),
        principal: CY,
        member: true,
    };
    chat.ok(&BO, add);
    let added = chat.sent().into_iter().find_map(|op| match op {
        conversations::Op::Relay {
            author,
            write: Carried::Notify { text, .. },
            ..
        } => Some((author, text)),
        _ => None,
    });
    assert_eq!(added, Some((CY, Some("added by <@2>".into()))));
}

#[test]
fn chat_registers_its_hooks_with_conversations_as_it_is_founded() {
    let mut chat = Chat::default();
    let ctx = chat.next(&Principal::Root);
    <crate::Chat as ::program::Program>::init(&ctx, &[]).unwrap();
    let register = conversations::Op::Register {
        hooks: crate::discussed::hooks(false),
    };
    let hearing = conversations::Op::RegisterHearing {
        hearing: crate::discussed::hearing_tags(),
    };
    let members = conversations::Op::RegisterMembers {
        members: crate::discussed::members_tags(),
    };
    let naming = conversations::Op::RegisterNaming {
        naming: crate::discussed::naming_tags(),
    };
    let written = conversations::Op::RegisterWritten {
        written: crate::discussed::written_tag(),
    };
    let (sealed_only, news) = crate::discussed::sealing_tags();
    let sealing = conversations::Op::RegisterSealing { sealed_only, news };
    let sent = vec![register, hearing, members, naming, written, sealing];
    assert_eq!(chat.sent(), sent);
}

#[test]
fn discuss_tells_conversations_the_hooks_chat_answers() {
    let mut chat = Chat::default();
    chat.ok(&ADA, Op::Discuss);
    let register = conversations::Op::Register {
        hooks: crate::discussed::hooks(false),
    };
    let hearing = conversations::Op::RegisterHearing {
        hearing: crate::discussed::hearing_tags(),
    };
    let members = conversations::Op::RegisterMembers {
        members: crate::discussed::members_tags(),
    };
    let naming = conversations::Op::RegisterNaming {
        naming: crate::discussed::naming_tags(),
    };
    let written = conversations::Op::RegisterWritten {
        written: crate::discussed::written_tag(),
    };
    let (sealed_only, news) = crate::discussed::sealing_tags();
    let sealing = conversations::Op::RegisterSealing { sealed_only, news };
    let sent = vec![register, hearing, members, naming, written, sealing];
    assert_eq!(chat.sent(), sent);
    let hooks = crate::discussed::hooks(true);
    let discussable = Query::Discussable {
        kind: String::new(),
        id: String::new(),
    };
    assert_eq!(hooks.discussable.query, abi::encode(&discussable)[0]);
    assert_eq!(
        hooks.told,
        Some(abi::encode(&Op::Told(posted(&BO, &[], false)))[0])
    );
    let written = Op::Written(posted(&BO, &[], false).into());
    assert_eq!(crate::discussed::written_tag(), abi::encode(&written)[0]);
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
