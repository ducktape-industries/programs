//! Channels: creating, dm rooms, renaming, archiving, membership, meta.
use identity_role::mock::HostIdentity as _;
use std::collections::BTreeMap;

use super::*;
use crate::state::CHANNEL_META;
use crate::{ChannelInfo, dm_channel_id};

#[test]
fn a_channel_id_is_well_formed_and_a_colon_id_is_its_programs_alone() {
    let mut chat = Chat::default();
    for bad in ["", "a/b"] {
        assert_eq!(
            chat.refused(&ADA, create(bad, PostPolicy::Open)),
            code::INVALID_INPUT
        );
    }
    for who in [ADA, Principal::Account(901)] {
        let squat = chat.refused(&who, create("forge:repo:1", PostPolicy::Open));
        assert_eq!(squat, code::UNAUTHORIZED);
    }
    chat.ok(&FORGE, create("forge:repo:1", PostPolicy::Open));
    chat.ok(&Principal::Root, create("system:room", PostPolicy::Open));
    let blank = Op::CreateChannel {
        channel_id: "blank".into(),
        name: "  ".into(),
        post_policy: PostPolicy::Open,
    };
    assert_eq!(chat.refused(&ADA, blank), code::INVALID_INPUT);
}

#[test]
fn a_renamed_program_opens_rooms_under_every_name_it_has_had() {
    let chat = Chat::default();
    chat.store.renamed("forge", "ducktape-industries/forge");
    let renamed = Origin::Program("ducktape-industries/forge".into());
    let ctx = chat.store.exec(chat.env(renamed, Some(FORGE)));
    for own in ["forge:repo:2", "ducktape-industries-forge:repo:3"] {
        crate::Chat::execute(&ctx, create(own, PostPolicy::Open)).unwrap();
    }
    let squat = chat
        .store
        .refused(|| crate::Chat::execute(&ctx, create("bot:repo:4", PostPolicy::Open)));
    assert_eq!(squat.code, code::UNAUTHORIZED);
}

#[test]
fn nobody_squats_a_dm_id_with_a_plain_create() {
    let dm = dm_channel_id(3, 5);
    for who in [7, 3, 5] {
        let mut chat = Chat::default();
        let who = Principal::Account(who);
        let op = create(&dm, PostPolicy::Open);
        assert_eq!(chat.refused(&who, op), code::UNAUTHORIZED, "{who:?}");
        assert!(chat.store.borrow().state.is_empty());
        chat.ok(&Principal::Account(3), open_dm(5));
        for peer in [3, 5] {
            assert!(is_member(&chat, &dm, Principal::Account(peer)));
        }
    }
}

#[test]
fn an_agent_opens_a_dm_through_the_program_that_runs_it() {
    let mut chat = Chat::default();
    chat.height += 1;
    let run_by_harness = chat.env(
        Origin::Program("harness".into()),
        Some(Principal::Account(AGENT)),
    );
    let ctx = chat.store.exec(run_by_harness);
    crate::Chat::execute(&ctx, open_dm(2)).unwrap();
    let dm = dm_channel_id(2, AGENT);
    assert!(is_member(&chat, &dm, Principal::Account(AGENT)));
    assert!(is_member(&chat, &dm, BO));
}

#[test]
fn a_direct_room_another_program_asks_for_is_the_one_the_two_open_themselves() {
    let mut chat = Chat::default();
    let ctx = chat.next(&ADA);
    <crate::Chat as rooms_trait::Rooms>::open_direct(&ctx, 2).unwrap();
    let direct = rooms_trait::direct::between(1, 2);
    for peer in [ADA, BO] {
        assert!(is_member(&chat, &direct, peer));
    }
    chat.ok(&BO, open_dm(1));

    let asked = rooms_trait::Op::OpenDirect { with: 2 };
    let sealed = ::program::within::Sealed::of::<rooms_trait::Op>(&asked).bytes();
    let own = Op::CreateDmChannel {
        counterpart: 2,
        name: identity_role::name_and_number("", 2),
    };
    assert_eq!(
        crate::describe_by_trait(&sealed),
        Some(crate::describe(&own))
    );
}

#[test]
fn a_dm_opens_to_any_account_that_exists() {
    let mut chat = Chat::default();
    for counterpart in [2, AGENT, 900, SUSPENDED, REVOKED] {
        chat.ok(&ADA, open_dm(counterpart));
    }
    assert_eq!(chat.refused(&ADA, open_dm(404)), code::INVALID_INPUT);
}

#[test]
fn a_rename_takes_a_name_and_a_channel_that_exists() {
    let mut chat = Chat::with_channel(PostPolicy::Open);
    chat.ok(&ADA, rename("General chat"));
    assert_eq!(chat.channel().name, "General chat");
    assert_eq!(chat.refused(&ADA, rename("")), code::INVALID_INPUT);
    let nowhere = Op::RenameChannel {
        channel_id: "nowhere".into(),
        name: "x".into(),
    };
    assert_eq!(chat.refused(&ADA, nowhere), code::NOT_FOUND);
}

#[test]
fn members_list_by_account_number_across_pages() {
    let mut chat = Chat::with_channel(PostPolicy::MembersOnly);
    let people = (1..=300).map(|number| crate::Profile {
        number,
        name: format!("user{number}"),
        kind: crate::Kind::User,
    });
    let programs = roster().into_iter().filter(|known| known.number > 300);
    chat.store
        .identity(people.chain(programs).collect::<Vec<_>>());
    for number in (1..=300).rev() {
        chat.ok(&ADA, membership(Principal::Account(number), true));
    }
    let mut listed = Vec::new();
    let mut after = None;
    loop {
        let Reply::Members(members) = chat.ask(Query::Members {
            channel_id: "general".into(),
            page: PageRequest { after, limit: None },
        }) else {
            panic!("members answer members");
        };
        listed.extend(members.items.into_iter().map(|row| row.principal));
        after = members.next;
        if after.is_none() {
            break;
        }
    }
    let numbers: Vec<Principal> = (1..=300).map(Principal::Account).collect();
    assert_eq!(listed, numbers);
}

#[test]
fn a_channel_keeps_whatever_meta_it_is_given_and_reads_it_back() {
    let mut chat = Chat::with_channel(PostPolicy::Open);
    assert!(meta_of(&chat, "general").is_empty(), "made without meta");
    chat.ok(&ADA, set_meta("category", "Jobs"));
    chat.ok(&ADA, set_meta("", "any key, any value"));
    chat.ok(&ADA, set_meta("category", "Teams"));
    let held = meta(&[("", "any key, any value"), ("category", "Teams")]);
    assert_eq!(meta_of(&chat, "general"), held);
    let Reply::Channels(listed) = chat.ask(Query::Channels {
        page: PageRequest::every(),
    }) else {
        panic!("channels answer channels");
    };
    assert_eq!(listed.items[0].meta, held);
    chat.ok(&ADA, remove_meta("category"));
    let left = meta(&[("", "any key, any value")]);
    assert_eq!(meta_of(&chat, "general"), left);
    chat.ok(&ADA, remove_meta(""));
    assert!(
        !CHANNEL_META.has(&chat.reads(), &"general".to_owned()),
        "the last key takes its row"
    );
    let before = chat.store.borrow().state.clone();
    chat.ok(&ADA, remove_meta("category"));
    assert_eq!(
        chat.store.borrow().state,
        before,
        "a key that is not there is no change"
    );
    chat.ok(&ADA, archive(true));
    chat.ok(&ADA, set_meta("category", "Old"));
    assert_eq!(meta_of(&chat, "general"), meta(&[("category", "Old")]));
}

#[test]
fn a_channel_created_with_meta_holds_it_and_passes_every_create_check() {
    let mut chat = Chat::default();
    let jobs = || meta(&[("category", "Jobs")]);
    chat.ok(&ADA, create_with_meta("j-020", jobs()));
    assert_eq!(meta_of(&chat, "j-020"), jobs());
    assert_eq!(chat.ask_channel("j-020").channel.owner, ADA);
    chat.ok(&ADA, create_with_meta("plain", BTreeMap::new()));
    assert!(meta_of(&chat, "plain").is_empty());
    assert!(!CHANNEL_META.has(&chat.reads(), &"plain".to_owned()));
    let dm = dm_channel_id(1, 2);
    for (id, refusal) in [
        ("j-020", code::ALREADY_EXISTS),
        ("forge:repo:1", code::UNAUTHORIZED),
        (dm.as_str(), code::UNAUTHORIZED),
        ("a/b", code::INVALID_INPUT),
    ] {
        let refused = chat.refused(&BO, create_with_meta(id, jobs()));
        assert_eq!(refused, refusal, "{id}");
    }
    let blank = Op::CreateChannelWithMeta {
        channel_id: "blank".into(),
        name: "  ".into(),
        post_policy: PostPolicy::Open,
        meta: jobs(),
    };
    assert_eq!(chat.refused(&ADA, blank), code::INVALID_INPUT);
}

#[test]
fn meta_takes_a_channel_that_exists_and_no_dm_takes_any() {
    let mut chat = Chat::default();
    chat.ok(&ADA, open_dm(2));
    let dm = dm_channel_id(1, 2);
    let set = |channel: &str| Op::SetChannelMeta {
        channel_id: channel.into(),
        key: "category".into(),
        value: "Jobs".into(),
    };
    let remove = |channel: &str| Op::RemoveChannelMeta {
        channel_id: channel.into(),
        key: "category".into(),
    };
    for who in [&ADA, &BO, &CY] {
        assert_eq!(chat.refused(who, set(&dm)), code::UNAUTHORIZED);
        assert_eq!(chat.refused(who, remove(&dm)), code::UNAUTHORIZED);
    }
    assert_eq!(chat.refused(&ADA, set("nowhere")), code::NOT_FOUND);
    assert_eq!(chat.refused(&ADA, remove("nowhere")), code::NOT_FOUND);
}

pub(super) fn open_dm(counterpart: u64) -> Op {
    Op::CreateDmChannel {
        counterpart,
        name: "dm".into(),
    }
}

pub(super) fn rename(name: &str) -> Op {
    Op::RenameChannel {
        channel_id: "general".into(),
        name: name.into(),
    }
}

pub(super) fn archive(archived: bool) -> Op {
    Op::SetChannelArchived {
        channel_id: "general".into(),
        archived,
    }
}

pub(super) fn membership(principal: Principal, member: bool) -> Op {
    Op::SetMembership {
        channel_id: "general".into(),
        principal,
        member,
    }
}

pub(super) fn set_meta(key: &str, value: &str) -> Op {
    Op::SetChannelMeta {
        channel_id: "general".into(),
        key: key.into(),
        value: value.into(),
    }
}

#[test]
fn names_answer_each_room_an_id_names_and_leave_out_the_rest() {
    let mut chat = Chat::with_channel(PostPolicy::Open);
    chat.ok(
        &ADA,
        create_with_meta("design", meta(&[("rules", "be brief")])),
    );
    let general = chat.ask_channel("general").channel.name;
    let ids = vec!["design".into(), "gone".into(), "general".into()];
    let Reply::Names(names) = chat.ask(Query::Names { ids }) else {
        panic!()
    };
    assert_eq!(
        names,
        [
            ("design".to_owned(), "design".to_owned()),
            ("general".to_owned(), general)
        ]
    );
}

pub(super) fn remove_meta(key: &str) -> Op {
    Op::RemoveChannelMeta {
        channel_id: "general".into(),
        key: key.into(),
    }
}

fn create_with_meta(id: &str, meta: BTreeMap<String, String>) -> Op {
    Op::CreateChannelWithMeta {
        channel_id: id.into(),
        name: id.into(),
        post_policy: PostPolicy::Open,
        meta,
    }
}

pub(super) fn meta(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(key, value)| (key.to_string(), value.to_string()))
        .collect()
}

pub(super) fn meta_of(chat: &Chat, id: &str) -> BTreeMap<String, String> {
    chat.ask_channel(id).meta
}

impl Chat {
    fn ask_channel(&self, id: &str) -> ChannelInfo {
        let Reply::Channel(Some(info)) = self.ask(Query::Channel {
            channel_id: id.into(),
        }) else {
            panic!("{id} reads back");
        };
        info
    }
}

pub(super) fn is_member(chat: &Chat, channel: &str, principal: Principal) -> bool {
    crate::state::MEMBERS.has(&chat.reads(), &(channel.to_owned(), principal))
}

pub(super) fn posting(post_policy: PostPolicy) -> Op {
    Op::SetPostPolicy {
        channel_id: "general".into(),
        post_policy,
    }
}

#[test]
fn no_direct_room_changes_its_posting() {
    let mut chat = Chat::default();
    chat.ok(&ADA, open_dm(2));
    let dm = Op::SetPostPolicy {
        channel_id: dm_channel_id(1, 2),
        post_policy: PostPolicy::Open,
    };
    assert_eq!(chat.refused(&ADA, dm), code::UNAUTHORIZED);
    let nowhere = Op::SetPostPolicy {
        channel_id: "nowhere".into(),
        post_policy: PostPolicy::Open,
    };
    assert_eq!(chat.refused(&ADA, nowhere), code::NOT_FOUND);
}

#[test]
fn seated_answers_the_rooms_of_those_asked_an_account_holds_a_seat_in_in_the_order_asked() {
    let mut chat = Chat::with_channel(PostPolicy::MembersOnly);
    chat.ok(&ADA, create("team", PostPolicy::MembersOnly));
    chat.ok(&ADA, create("open", PostPolicy::Open));
    chat.ok(&ADA, membership(BO, true));
    chat.ok(
        &ADA,
        Op::SetMembership {
            channel_id: "team".into(),
            principal: BO,
            member: true,
        },
    );
    chat.ok(&ADA, open_dm(2));
    let dm = dm_channel_id(1, 2);
    let asked = Query::Seated {
        principal: BO,
        channel_ids: vec![
            "team".into(),
            "open".into(),
            "nowhere".into(),
            dm.clone(),
            "general".into(),
        ],
    };
    let seated = vec!["team".to_owned(), dm, "general".to_owned()];
    assert_eq!(chat.ask(asked), Reply::Seated(seated));
}

#[test]
fn a_channel_is_created_once_owned_by_its_creator() {
    let mut chat = Chat::with_channel(PostPolicy::Open);
    assert_eq!(chat.ask_channel("general").channel.owner, ADA);
    let again = chat.refused(&BO, create("general", PostPolicy::Open));
    assert_eq!(again, code::ALREADY_EXISTS);
}

#[test]
fn a_program_under_an_owner_names_its_rooms_by_its_slug() {
    let mut chat = Chat::default();
    let room = crate::namespace::id("ducktape-industries/voice", "call");
    assert_eq!(room, "ducktape-industries-voice:call");
    for who in [ADA, FORGE] {
        assert_eq!(
            chat.refused(&who, create(&room, PostPolicy::Open)),
            code::UNAUTHORIZED
        );
    }
    assert_eq!(
        chat.refused(
            &VOICE,
            create("ducktape-industries/voice:call", PostPolicy::Open)
        ),
        code::INVALID_INPUT
    );
    chat.ok(&VOICE, create(&room, PostPolicy::Open));
    assert!(crate::namespace::is_of(&room, "ducktape-industries/voice"));
    assert!(!crate::namespace::is_of(&room, "ducktape-industries"));
    assert!(crate::namespace::is_of("forge:repo:1", "forge"));
}

#[test]
fn a_dm_seats_both_accounts_opens_once_and_keeps_others_out() {
    let mut chat = Chat::default();
    let opened = |chat: &Chat, seated: [&str; 2]| {
        let opened: crate::OpenedRoom = abi::decode(&chat.store.borrow().output).unwrap();
        assert_eq!(opened.channel_id, dm_channel_id(1, 2));
        assert_eq!(opened.seated, seated);
    };
    chat.ok(&ADA, open_dm(2));
    let dm = dm_channel_id(1, 2);
    opened(&chat, ["user1 (account 1)", "user2 (account 2)"]);
    let first = chat.store.borrow().state.clone();
    chat.store.borrow_mut().output.clear();
    chat.ok(&BO, open_dm(1));
    opened(&chat, ["user2 (account 2)", "user1 (account 1)"]);
    assert_eq!(
        chat.store.borrow().state,
        first,
        "opening it again changes nothing"
    );
    let access = chat.access(&dm);
    assert_eq!(access.readers, conversations::Readers::Peers(vec![1, 2]));
    assert_eq!(access.posting, conversations::Posting::Asked);
    assert!(access.group.is_some());
    assert!(chat.may_post(&dm, &BO));
    assert!(!chat.may_post(&dm, &CY));
    assert_eq!(chat.refused(&ADA, open_dm(1)), code::INVALID_INPUT);
    let program = Principal::Account(902);
    chat.ok(&program, open_dm(1));
    assert!(is_member(&chat, &dm_channel_id(1, 902), program));
}

#[test]
fn a_dm_stays_open_once_its_counterpart_is_suspended() {
    let mut chat = Chat::default();
    chat.ok(&BO, open_dm(AGENT));
    let dm = dm_channel_id(2, AGENT);
    let mut roster = roster();
    for profile in &mut roster {
        if let crate::Kind::Program { standing, .. } = &mut profile.kind
            && profile.number == AGENT
        {
            *standing = crate::Standing::Suspended;
        }
    }
    chat.store.identity(roster);
    chat.ok(&CY, open_dm(AGENT));
    chat.ok(&BO, open_dm(AGENT));
    assert!(is_member(&chat, &dm, Principal::Account(AGENT)));
    assert!(chat.may_post(&dm, &BO));
}

#[test]
fn neither_dm_peer_reshapes_the_room() {
    let mut chat = Chat::default();
    chat.ok(&ADA, open_dm(2));
    let dm = dm_channel_id(1, 2);
    let seat = |principal: Principal, member: bool| Op::SetMembership {
        channel_id: dm.clone(),
        principal,
        member,
    };
    for (who, principal, member) in [
        (&ADA, CY, true),
        (&ADA, BO, false),
        (&ADA, ADA, false),
        (&BO, CY, true),
        (&BO, ADA, false),
        (&CY, CY, true),
    ] {
        assert_eq!(
            chat.refused(who, seat(principal, member)),
            code::UNAUTHORIZED
        );
    }
    let rename = |name: &str| Op::RenameChannel {
        channel_id: dm.clone(),
        name: name.into(),
    };
    let archive = |archived| Op::SetChannelArchived {
        channel_id: dm.clone(),
        archived,
    };
    for who in [&ADA, &BO, &CY] {
        assert_eq!(chat.refused(who, rename("ours")), code::UNAUTHORIZED);
        assert_eq!(chat.refused(who, archive(true)), code::UNAUTHORIZED);
        assert_eq!(chat.refused(who, archive(false)), code::UNAUTHORIZED);
    }
    assert!(chat.may_post(&dm, &BO));
    assert!(!chat.may_post(&dm, &CY));
}

#[test]
fn an_archived_channel_is_closed_to_posts_until_unarchived_and_conversations_is_told_each_time() {
    let mut chat = Chat::with_channel(PostPolicy::Open);
    assert_eq!(
        chat.access("general").posting,
        conversations::Posting::Anyone
    );
    chat.ok(&ADA, archive(true));
    assert_eq!(chat.retold(), ["general"]);
    assert_eq!(
        chat.access("general").posting,
        conversations::Posting::Closed
    );
    chat.ok(&ADA, archive(false));
    assert_eq!(chat.retold(), ["general"]);
    assert_eq!(
        chat.access("general").posting,
        conversations::Posting::Anyone
    );
}

#[test]
fn members_are_seated_and_unseated_and_each_seat_is_followed() {
    let mut chat = Chat::with_channel(PostPolicy::MembersOnly);
    assert_eq!(
        chat.access("general").posting,
        conversations::Posting::Asked
    );
    assert!(!chat.may_post("general", &BO));
    chat.ok(&ADA, membership(BO, true));
    assert_eq!(chat.follows(), [("general".to_owned(), 2, true)]);
    assert!(chat.may_post("general", &BO));
    let Reply::Members(members) = chat.ask(Query::Members {
        channel_id: "general".into(),
        page: PageRequest::every(),
    }) else {
        panic!("members answer members");
    };
    let seated: Vec<Principal> = members.items.into_iter().map(|row| row.principal).collect();
    assert_eq!(seated, [ADA, BO]);
    chat.ok(&ADA, membership(BO, false));
    assert_eq!(chat.follows(), [("general".to_owned(), 2, false)]);
    assert!(!chat.may_post("general", &BO));
    assert!(
        chat.may_post("general", &ADA),
        "its owner posts seated or not"
    );
}

#[test]
fn a_room_gone_members_only_shuts_out_who_is_not_seated_and_conversations_is_told() {
    let mut chat = Chat::with_channel(PostPolicy::Open);
    chat.ok(&ADA, membership(BO, true));
    chat.sent();
    assert!(chat.may_post("general", &CY));
    chat.ok(&ADA, posting(PostPolicy::MembersOnly));
    assert_eq!(chat.retold(), ["general"]);
    assert_eq!(
        chat.access("general").posting,
        conversations::Posting::Asked
    );
    assert!(chat.may_post("general", &BO));
    assert!(!chat.may_post("general", &CY));
    chat.ok(&ADA, posting(PostPolicy::Open));
    assert_eq!(chat.retold(), ["general"]);
    assert!(chat.may_post("general", &CY));
}
