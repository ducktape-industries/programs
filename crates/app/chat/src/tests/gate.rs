//! Chat on a `MockChain` beside access and conversations: a channel is its opener's to rename,
//! archive, seat and set the posting of until a list the opener sets in the access program lets
//! others do the same, or ownership hands it to another, whose it is from then on.
use ::program::{BlobId, MockChain, Origin, Ownership, Party, code};
use conversations::{Address, Resource};
use identity_role::mock::Profiles as _;
use identity_role::{Category, Kind, Profile, Standing};

use crate::{Op, PageRequest, PostPolicy, Principal, Query, Reply};

const ADA: &[u8] = b"ada-key";
const BO: &[u8] = b"bo-key";
const CY: &[u8] = b"cy-key";

fn chain() -> MockChain {
    let mut chain = MockChain::default();
    identity_role::mock::answer_identity(&chain);
    chain.seat::<crate::Chat>(crate::PROGRAM);
    chain.seat::<access::Access>("access");
    chain.seat::<conversations::Conversations>(conversations::PROGRAM);
    chain.seat::<scheduler::Scheduler>(scheduler::PROGRAM);
    chain.register(crate::PROGRAM, 900);
    chain.register("access", 901);
    chain.register(conversations::PROGRAM, 902);
    for (key, number) in [(ADA, 1), (BO, 2), (CY, 3)] {
        chain.hold(key.to_vec(), number);
    }
    chain.init(crate::PROGRAM, &()).unwrap();
    let create = Op::CreateChannel {
        channel_id: "general".into(),
        name: "general".into(),
        post_policy: PostPolicy::Open,
    };
    chain.submit(signed(ADA), crate::PROGRAM, &create).unwrap();
    chain
}

fn signed(key: &[u8]) -> Origin {
    Origin::Signed(key.to_vec())
}

fn run(chain: &MockChain, key: &[u8], op: &Op) -> Result<(), String> {
    chain
        .submit(signed(key), crate::PROGRAM, op)
        .map(drop)
        .map_err(|refusal| refusal.code)
}

fn post(chain: &MockChain, key: &[u8], id: &str) -> Result<(), String> {
    post_in(chain, key, "general", id)
}

fn post_in(chain: &MockChain, key: &[u8], room: &str, id: &str) -> Result<(), String> {
    let op = conversations::Op::PostText {
        at: Address::of(Resource::new(crate::PROGRAM, crate::discussed::ROOM, room)),
        message_id: id.into(),
        text: "hello".into(),
    };
    chain
        .submit(signed(key), conversations::PROGRAM, &op)
        .map(drop)
        .map_err(|refusal| refusal.code)
}

fn rename(name: &str) -> Op {
    Op::RenameChannel {
        channel_id: "general".into(),
        name: name.into(),
    }
}

fn set_meta(value: &str) -> Op {
    Op::SetChannelMeta {
        channel_id: "general".into(),
        key: "category".into(),
        value: value.into(),
    }
}

fn remove_meta() -> Op {
    Op::RemoveChannelMeta {
        channel_id: "general".into(),
        key: "category".into(),
    }
}

fn list(chain: &MockChain, key: &[u8], at: String, list: Ownership) -> Result<(), String> {
    let set = access::Op::Set {
        program: crate::PROGRAM.into(),
        key: at,
        list: Some(list),
    };
    chain
        .submit(signed(key), "access", &set)
        .map(drop)
        .map_err(|refusal| refusal.code)
}

#[test]
fn a_channel_is_its_openers_to_rename_archive_and_unseat_until_it_lists_others() {
    let chain = chain();
    let unauthorized = Err(code::UNAUTHORIZED.to_owned());
    assert_eq!(run(&chain, BO, &rename("mine")), unauthorized);
    let archive = Op::SetChannelArchived {
        channel_id: "general".into(),
        archived: true,
    };
    assert_eq!(run(&chain, BO, &archive), unauthorized);
    let seat = |member| Op::SetMembership {
        channel_id: "general".into(),
        principal: crate::Principal::Account(3),
        member,
    };
    run(&chain, BO, &seat(true)).unwrap();
    assert_eq!(run(&chain, BO, &seat(false)), unauthorized);
    run(&chain, ADA, &rename("General")).unwrap();
    let bo = Ownership::Listed(vec![Party::Account(2)]);
    assert_eq!(list(&chain, BO, "general".into(), bo.clone()), unauthorized);
    list(&chain, ADA, "general".into(), bo).unwrap();
    run(&chain, BO, &rename("Bo's")).unwrap();
    run(&chain, BO, &seat(false)).unwrap();
}

#[test]
fn a_refused_join_names_the_owner_to_ask_or_says_nobody_signs_for_it() {
    let mut chain = chain();
    chain.seat::<ownership::Ownership>(ownership::PROGRAM);
    let program = Origin::Program(conversations::PROGRAM.into());
    let of_the_program = crate::namespace::id(conversations::PROGRAM, "log");
    let rooms = [
        (
            signed(ADA),
            "team".to_owned(),
            "Ask account 1 to send a SetMembership of your account there".to_owned(),
        ),
        (
            program,
            of_the_program,
            format!(
                "Nobody signs for account 902 here: it is the program {}'s own",
                conversations::PROGRAM
            ),
        ),
    ];
    for (opener, room, next) in rooms {
        let create = Op::CreateChannel {
            channel_id: room.clone(),
            name: room.clone(),
            post_policy: PostPolicy::MembersOnly,
        };
        chain.submit(opener, crate::PROGRAM, &create).unwrap();
        let join = Op::Join {
            channel_id: room,
            joined: true,
        };
        let refused = chain.submit(signed(BO), crate::PROGRAM, &join).unwrap_err();
        assert_eq!(refused.code, code::UNAUTHORIZED);
        assert!(refused.message.ends_with(&next), "{refused}");
    }
}

fn beside_ownership() -> MockChain {
    let mut chain = chain();
    chain.seat::<ownership::Ownership>(ownership::PROGRAM);
    chain.seat::<scheduler::Scheduler>(scheduler::PROGRAM);
    chain.register(ownership::PROGRAM, 903);
    chain
}

fn upgraded(chain: &MockChain) {
    let older = BlobId::Sha256([1; 32]);
    chain.upgrade(crate::PROGRAM, older).unwrap();
    for _ in 0..12 {
        run(chain, CY, &Op::CarryOn).unwrap();
    }
}

fn adas_room(chain: &MockChain, id: &str) {
    let create = Op::CreateChannel {
        channel_id: id.into(),
        name: id.into(),
        post_policy: PostPolicy::MembersOnly,
    };
    run(chain, ADA, &create).unwrap();
    let leave = Op::Join {
        channel_id: id.into(),
        joined: false,
    };
    run(chain, ADA, &leave).unwrap();
}

fn hand(chain: &MockChain, key: &[u8], room: &str, to: ownership::Party) {
    let transfer = ownership::Op::Transfer {
        program: crate::PROGRAM.into(),
        key: crate::owned_key(room),
        to,
    };
    chain
        .submit(signed(key), ownership::PROGRAM, &transfer)
        .unwrap();
}

fn owner_of(chain: &MockChain, room: &str) -> Principal {
    let asked = Query::Channel {
        channel_id: room.into(),
    };
    let Reply::Channel(Some(info)) = chain.query(crate::PROGRAM, &asked).unwrap() else {
        panic!("{room} is open");
    };
    let listed = Query::Channels {
        page: PageRequest::first(20),
    };
    let Reply::Channels(rooms) = chain.query(crate::PROGRAM, &listed).unwrap() else {
        panic!("the rooms are listed");
    };
    let in_the_list = rooms.items.iter().find(|each| each.channel.id == room);
    assert_eq!(in_the_list, Some(&info));
    info.channel.owner
}

#[test]
fn a_room_handed_to_another_owner_is_theirs_and_no_longer_its_openers() {
    let chain = beside_ownership();
    upgraded(&chain);
    let unauthorized = Err(code::UNAUTHORIZED.to_owned());
    adas_room(&chain, "team");
    post_in(&chain, ADA, "team", "m1").unwrap();
    assert_eq!(post_in(&chain, BO, "team", "m2"), unauthorized);

    hand(&chain, ADA, "team", ownership::Party::Account(2));
    assert_eq!(owner_of(&chain, "team"), Principal::Account(2));
    post_in(&chain, BO, "team", "m3").unwrap();
    assert_eq!(post_in(&chain, ADA, "team", "m4"), unauthorized);

    let renamed = Op::RenameChannel {
        channel_id: "team".into(),
        name: "Bo's team".into(),
    };
    assert_eq!(run(&chain, ADA, &renamed), unauthorized);
    run(&chain, BO, &renamed).unwrap();
    assert_eq!(owner_of(&chain, "team"), Principal::Account(2));

    hand(&chain, BO, "team", ownership::Party::Vote);
    assert_eq!(owner_of(&chain, "team"), Principal::Root);
    assert_eq!(post_in(&chain, BO, "team", "m5"), unauthorized);
}

#[test]
fn an_upgrade_finds_each_room_handed_over_before_it_and_leaves_a_direct_room_its_two() {
    let chain = beside_ownership();
    adas_room(&chain, "team");
    adas_room(&chain, "kept");
    let open = Op::CreateDmChannel {
        counterpart: 2,
        name: "Ada and Bo".into(),
    };
    run(&chain, ADA, &open).unwrap();
    let direct = crate::dm_channel_id(1, 2);
    for room in ["team", &direct] {
        hand(&chain, ADA, room, ownership::Party::Account(3));
    }
    upgraded(&chain);
    assert_eq!(owner_of(&chain, "team"), Principal::Account(3));
    assert_eq!(owner_of(&chain, "kept"), Principal::Account(1));
    assert_eq!(owner_of(&chain, &direct), Principal::Account(1));
}

#[test]
fn a_channels_meta_is_set_and_removed_by_whoever_may_rename_it() {
    let chain = chain();
    let unauthorized = Err(code::UNAUTHORIZED.to_owned());
    for op in [rename("mine"), set_meta("Jobs"), remove_meta()] {
        assert_eq!(run(&chain, BO, &op), unauthorized, "{op:?}");
    }
    for op in [rename("General"), set_meta("Jobs"), remove_meta()] {
        run(&chain, ADA, &op).unwrap();
    }
    let bo = Ownership::Listed(vec![Party::Account(2)]);
    list(&chain, ADA, "general".into(), bo).unwrap();
    for op in [rename("Bo's"), set_meta("Teams"), remove_meta()] {
        run(&chain, BO, &op).unwrap();
        assert_eq!(run(&chain, CY, &op), unauthorized, "{op:?}");
    }
    let opened = Op::CreateChannelWithMeta {
        channel_id: "bo".into(),
        name: "bo".into(),
        post_policy: PostPolicy::Open,
        meta: [("category".to_owned(), "Jobs".to_owned())].into(),
    };
    run(&chain, CY, &opened).unwrap();
}

#[test]
fn a_channels_posting_is_set_by_whoever_may_rename_it_and_conversations_keeps_to_it() {
    let chain = chain();
    let unauthorized = Err(code::UNAUTHORIZED.to_owned());
    let posting = |post_policy| Op::SetPostPolicy {
        channel_id: "general".into(),
        post_policy,
    };
    assert_eq!(
        run(&chain, BO, &posting(PostPolicy::MembersOnly)),
        unauthorized
    );
    run(&chain, ADA, &posting(PostPolicy::MembersOnly)).unwrap();
    assert_eq!(post(&chain, CY, "m1"), unauthorized);
    let bo = Ownership::Listed(vec![Party::Account(2)]);
    list(&chain, ADA, "general".into(), bo).unwrap();
    run(&chain, BO, &posting(PostPolicy::Open)).unwrap();
    post(&chain, CY, "m2").unwrap();
    let archive = Op::SetChannelArchived {
        channel_id: "general".into(),
        archived: true,
    };
    run(&chain, ADA, &archive).unwrap();
    assert_eq!(post(&chain, CY, "m3"), Err(code::WRONG_STATE.to_owned()));
}

#[test]
fn a_direct_room_takes_no_post_from_anyone_but_its_two_peers() {
    let chain = chain();
    chain.profile(Profile {
        number: 2,
        name: "bo".into(),
        kind: Kind::Program {
            manager: 1,
            category: Category::Agent,
            standing: Standing::Active,
            script: None,
        },
    });
    let open = Op::CreateDmChannel {
        counterpart: 2,
        name: "dm".into(),
    };
    run(&chain, ADA, &open).unwrap();
    let dm = crate::dm_channel_id(1, 2);
    let unauthorized = Err(code::UNAUTHORIZED.to_owned());
    assert_eq!(post_in(&chain, CY, &dm, "d1"), unauthorized);
    assert_ne!(post_in(&chain, BO, &dm, "d2"), unauthorized);
}

fn seq_of(chain: &MockChain, id: &str) -> u64 {
    let asked = conversations::Query::MessageById {
        message_id: id.into(),
    };
    match chain.query(conversations::PROGRAM, &asked).unwrap() {
        conversations::Reply::Message(Some(row)) => row.seq,
        other => panic!("{id} reads back: {other:?}"),
    }
}

#[test]
fn a_rooms_owner_deletes_anothers_message_through_chat_and_no_one_else_does() {
    let chain = chain();
    post(&chain, BO, "bo-1").unwrap();
    let seq = seq_of(&chain, "bo-1");
    let delete = Op::DeleteMessage {
        channel_id: "general".into(),
        seq,
    };
    assert_eq!(
        run(&chain, CY, &delete),
        Err(code::UNAUTHORIZED.to_string())
    );
    assert_eq!(run(&chain, ADA, &delete), Ok(()));
    let asked = conversations::Query::MessageById {
        message_id: "bo-1".into(),
    };
    let conversations::Reply::Message(Some(row)) =
        chain.query(conversations::PROGRAM, &asked).unwrap()
    else {
        panic!("bo-1 keeps its tombstone");
    };
    assert!(row.deleted);
}

#[test]
fn in_a_direct_room_its_owner_deletes_what_the_other_wrote() {
    let chain = chain();
    chain.profile(Profile {
        number: 2,
        name: "Bo".into(),
        kind: Kind::Program {
            script: None,
            manager: 1,
            category: Category::Agent,
            standing: Standing::Active,
        },
    });
    let open = Op::CreateDmChannel {
        counterpart: 2,
        name: "dm".into(),
    };
    run(&chain, ADA, &open).unwrap();
    let dm = crate::dm_channel_id(1, 2);
    post_in(&chain, BO, &dm, "d1").unwrap();
    let heads = conversations::Query::Heads {
        resources: vec![crate::discussed::resource(&dm)],
    };
    let newest = match chain.query(conversations::PROGRAM, &heads).unwrap() {
        conversations::Reply::Heads(heads) => heads[0].1,
        other => panic!("Heads answers each room's newest: {other:?}"),
    };
    let delete = Op::DeleteMessage {
        channel_id: dm,
        seq: newest,
    };
    assert_eq!(run(&chain, ADA, &delete), Ok(()));
}

#[test]
fn ownership_knows_a_room_by_the_key_it_always_had() {
    assert_eq!(crate::owned_key("general"), b"channel/general\0\0");
}

#[test]
#[allow(deprecated)]
fn recording_owners_by_hand_is_refused_as_a_room_has_its_own_from_the_start() {
    let adopt = Op::AdoptOwners {
        kind: "chat.channel".into(),
        after: None,
        limit: 10,
    };
    let refused = beside_ownership().submit(signed(ADA), crate::PROGRAM, &adopt);
    let refused = refused.unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT);
    assert!(refused.message.contains("on record as it is made"));
}
