//! Sealed rooms on MLS: a device's KeyPackages, a group's commits checked against its leaf table and
//! identity's device records, and posts held while the group is behind, over openmls devices.
use std::rc::Rc;

use ::program::{Error, Origin, Sibling, code};
use identity_contract::mock::{Roster, identity_role};
use mls_groups::testing::{
    BasicCredential, Handset, MlsKeyPackage, OpenMlsProvider, Registry, Shared, bytes,
};

use super::*;
use crate::Block;

const ROOM: &str = "dm-1-2";
const TEAM: &str = "team";

fn laptop(account: u64) -> Vec<u8> {
    account.to_be_bytes().to_vec()
}

fn phone(account: u64) -> Vec<u8> {
    vec![account as u8, 2]
}

fn tablet(account: u64) -> Vec<u8> {
    vec![account as u8, 3]
}

fn held_keys() -> Roster {
    let held = (1..=7u64).flat_map(|n| [(laptop(n), n), (phone(n), n), (tablet(n), n)]);
    Roster {
        keys: held.collect(),
        profiles: roster().into_iter().map(|p| (p.number, p)).collect(),
    }
}

fn identity_answer(roster: &Roster, registry: &Registry, request: &[u8]) -> Result<Vec<u8>, Error> {
    match mls_groups::testing::identity_answer(registry, request) {
        Some(answer) => Ok(answer),
        None => identity_role(roster, request),
    }
}

fn handset(registry: &Shared, account: u64, key: Vec<u8>) -> Handset {
    let room = |id: &str| crate::group_id(b"net", &super::key(id));
    mls_groups::testing::handset(registry, ROOMS, b"net", room, account, key)
}

impl Talk {
    fn from(&mut self, who: &Principal, key: &[u8], op: Op) -> Result<(), Error> {
        self.height += 1;
        let ctx = (self.store).exec(self.env(Origin::Signed(key.to_vec()), Some(who.clone())));
        self.store
            .attempt(|| crate::Conversations::execute(&ctx, op))
    }
}

fn refusal(result: Result<(), Error>) -> String {
    match result {
        Ok(()) => panic!("taken, where a refusal was due"),
        Err(refused) => refused.code,
    }
}

fn dm() -> (Talk, Shared) {
    let mut chat = Talk::default();
    let registry: Shared = Rc::default();
    let roster = held_keys();
    let shared = registry.clone();
    let answer: Sibling =
        Box::new(move |_, request| identity_answer(&roster, &shared.borrow(), request));
    let identity = MockHost::role(abi::role::IDENTITY);
    chat.store.borrow_mut().siblings.insert(identity, answer);
    chat.open_dm(1, 2);
    (chat, registry)
}

fn publish(chat: &mut Talk, handset: &Handset, who: &Principal) -> MlsKeyPackage {
    let package = handset.key_package();
    let op = Op::PublishKeyPackages {
        program: ROOMS.into(),
        key_packages: vec![bytes(&package)],
        last_resort: None,
    };
    chat.from(who, &handset.key, op).unwrap();
    package
}

fn seal_group(root_key: &str) -> Op {
    Op::SealGroup {
        resource: room(root_key),
    }
}

fn commit_in(root_key: &str, commit: Vec<u8>, welcome: Option<Vec<u8>>) -> Op {
    Op::Commit {
        resource: room(root_key),
        commit,
        welcome,
    }
}

fn post_mls(root_key: &str, message_id: &str, message: Vec<u8>) -> Op {
    Op::PostMls {
        at: at(root_key, None),
        message_id: message_id.into(),
        message,
        in_timeline: false,
    }
}

fn group(chat: &Talk, root_key: &str) -> Option<crate::Group> {
    let asked = Query::Group {
        resource: room(root_key),
    };
    let Reply::Group(group) = chat.ask(asked) else {
        panic!("Group answers Group");
    };
    group
}

fn welcome_of(chat: &Talk, root_key: &str, epoch: u64) -> Option<Vec<u8>> {
    let asked = Query::Welcome {
        resource: room(root_key),
        epoch,
    };
    let Reply::Welcome(welcome) = chat.ask(asked) else {
        panic!("Welcome answers Welcome");
    };
    welcome
}

fn seq_of(chat: &Talk, message_id: &str) -> u64 {
    let held = crate::state::MESSAGE_IDS.get(&chat.reads(), &message_id.to_owned());
    held.unwrap().expect("the message was written").1
}

fn mls_posts(chat: &Talk, root_key: &str, after: u64) -> Vec<crate::MlsRow> {
    let asked = Query::MlsSealed {
        resource: room(root_key),
        after,
        limit: 10,
    };
    let Reply::MlsSealed(rows) = chat.ask(asked) else {
        panic!("MlsSealed answers MlsSealed");
    };
    rows
}

fn usable(chat: &Talk, device: &[u8]) -> Option<Vec<u8>> {
    let asked = Query::KeyPackages {
        program: ROOMS.into(),
        devices: vec![device.to_vec()],
    };
    let Reply::KeyPackages(mut answered) = chat.ask(asked) else {
        panic!("KeyPackages answers KeyPackages");
    };
    answered.remove(0).1
}

fn swept(chat: &Talk) -> (u64, u64) {
    let Reply::Swept { swept, head } = chat.ask(Query::Swept) else {
        panic!("Swept answers Swept");
    };
    (swept, head)
}

fn accounts_of(group: &crate::Group) -> Vec<Option<u64>> {
    let leaves = group.leaves.iter();
    leaves
        .map(|leaf| leaf.as_ref().map(|leaf| leaf.account))
        .collect()
}

fn joined(chat: &mut Talk, registry: &Shared) -> (Handset, Handset) {
    let mut ada = handset(registry, 1, laptop(1));
    let mut bo = handset(registry, 2, laptop(2));
    let bos = publish(chat, &bo, &BO);
    chat.from(&ADA, &ada.key.clone(), seal_group(ROOM)).unwrap();
    ada.found(ROOM);
    let (commit, welcome) = ada.add(&[bos]);
    chat.from(
        &ADA,
        &ada.key.clone(),
        commit_in(ROOM, commit, Some(welcome)),
    )
    .unwrap();
    ada.merge();
    bo.join(&welcome_of(chat, ROOM, 0).unwrap());
    (ada, bo)
}

#[test]
fn a_dm_seals_on_a_device_and_its_first_commit_adds_the_other_persons_published_device() {
    let (mut chat, registry) = dm();
    let mut ada = handset(&registry, 1, laptop(1));
    let mut bo = handset(&registry, 2, laptop(2));
    let bos = publish(&mut chat, &bo, &BO);
    assert_eq!(usable(&chat, &bo.key), Some(bytes(&bos)));
    let key = ada.key.clone();
    chat.from(&ADA, &key, seal_group(ROOM)).unwrap();
    let sealed = group(&chat, ROOM).unwrap();
    assert_eq!((sealed.epoch, sealed.behind), (0, true));
    assert_eq!(sealed.seated, [2]);
    assert_eq!(accounts_of(&sealed), [Some(1)]);

    ada.found(ROOM);
    let early = ada.say("too early");
    let held = refusal(chat.from(&ADA, &key, post_mls(ROOM, "early", early)));
    assert_eq!(
        held,
        code::WRONG_STATE,
        "the room waits for the commit that adds bo"
    );

    let (commit, welcome) = ada.add(&[bos]);
    chat.from(&ADA, &key, commit_in(ROOM, commit, Some(welcome)))
        .unwrap();
    ada.merge();
    let grown = group(&chat, ROOM).unwrap();
    assert_eq!((grown.epoch, grown.behind), (1, false));
    assert_eq!(accounts_of(&grown), [Some(1), Some(2)]);
    assert_eq!(usable(&chat, &bo.key), None, "the add used bo's package up");

    bo.join(&welcome_of(&chat, ROOM, 0).unwrap());
    let hello = ada.say("hello");
    chat.from(&ADA, &key, post_mls(ROOM, "hello", hello))
        .unwrap();
    let seq = seq_of(&chat, "hello");
    let posts = mls_posts(&chat, ROOM, seq - 1);
    assert_eq!((posts[0].epoch, posts[0].author.clone()), (1, ADA));
    assert_eq!(bo.hear(&posts[0].message), Ok(Some(b"hello".to_vec())));
    let shown = crate::state::message(&chat.reads(), &super::key(ROOM), seq).unwrap();
    assert_eq!(shown.blocks, [Block::paragraph(crate::SEALED)]);

    let stale = {
        let mut late = handset(&registry, 2, phone(2));
        late.found(ROOM);
        late.say("wrong group epoch")
    };
    let at_zero = refusal(chat.from(&BO, &bo.key.clone(), post_mls(ROOM, "stale", stale)));
    assert_eq!(at_zero, code::WRONG_STATE);

    chat.ok(
        &ADA,
        Op::Delete {
            resource: room(ROOM),
            seq,
        },
    );
    assert!(mls_posts(&chat, ROOM, 0).is_empty());
}

#[test]
fn a_commit_is_taken_at_the_groups_epoch_from_its_committers_device_adding_published_packages() {
    let (mut chat, registry) = dm();
    let mut ada = handset(&registry, 1, laptop(1));
    let ada_phone = handset(&registry, 1, phone(1));
    let bo = handset(&registry, 2, laptop(2));
    let bos = publish(&mut chat, &bo, &BO);
    let key = ada.key.clone();
    chat.from(&ADA, &key, seal_group(ROOM)).unwrap();
    ada.found(ROOM);

    let (commit, welcome) = ada.add(&[bo.key_package()]);
    let unpublished = refusal(chat.from(&ADA, &key, commit_in(ROOM, commit, Some(welcome))));
    assert_eq!(unpublished, code::INVALID_INPUT);
    ada.clear();

    let (commit, welcome) = ada.add(&[bos]);
    let framed_elsewhere = commit_in(ROOM, commit.clone(), Some(welcome.clone()));
    assert_eq!(
        refusal(chat.from(&ADA, &ada_phone.key, framed_elsewhere)),
        code::UNAUTHORIZED
    );
    assert_eq!(
        refusal(chat.from(&ADA, &key, commit_in(ROOM, commit.clone(), None))),
        code::INVALID_INPUT,
        "an add carries its welcome"
    );
    assert_eq!(
        refusal(chat.from(&ADA, &key, commit_in(ROOM, b"garbage".to_vec(), None))),
        code::INVALID_INPUT
    );
    chat.from(
        &ADA,
        &key,
        commit_in(ROOM, commit.clone(), Some(welcome.clone())),
    )
    .unwrap();
    ada.merge();
    assert_eq!(
        refusal(chat.from(&ADA, &key, commit_in(ROOM, commit, Some(welcome)))),
        code::WRONG_STATE,
        "the same commit again is at a past epoch"
    );
}

#[test]
fn a_gone_device_holds_the_room_until_a_sweep_marks_it_and_a_commit_removes_its_leaf() {
    let (mut chat, registry) = dm();
    let (mut ada, mut bo) = joined(&mut chat, &registry);
    let key = ada.key.clone();
    registry.borrow_mut().remove(&bo.key);

    let first = ada.say("still there?");
    let unswept = refusal(chat.from(&ADA, &key, post_mls(ROOM, "m1", first.clone())));
    assert_eq!(unswept, code::WRONG_STATE, "sweep first");
    chat.ok(&CY, Op::Sweep { limit: 10 });
    assert!(group(&chat, ROOM).unwrap().behind);
    let behind = refusal(chat.from(&ADA, &key, post_mls(ROOM, "m1", first)));
    assert_eq!(behind, code::WRONG_STATE, "commit first");

    let keeps_the_leaf = ada.update();
    assert_eq!(
        refusal(chat.from(&ADA, &key, commit_in(ROOM, keeps_the_leaf, None))),
        code::WRONG_STATE
    );
    ada.clear();
    let removal = ada.remove(&[1]);
    chat.from(&ADA, &key, commit_in(ROOM, removal, None))
        .unwrap();
    ada.merge();
    let left = group(&chat, ROOM).unwrap();
    assert_eq!((left.epoch, left.behind), (2, false));
    assert_eq!(accounts_of(&left), [Some(1)]);

    let after = ada.say("after");
    chat.from(&ADA, &key, post_mls(ROOM, "m2", after.clone()))
        .unwrap();
    assert!(
        bo.hear(&after).is_err(),
        "a removed device reads nothing after"
    );
}

#[test]
fn a_reader_seated_or_unseated_holds_a_sealed_group_until_a_commit_matches_it() {
    let (mut chat, registry) = dm();
    chat.open_room(TEAM, Posting::Asked);
    chat.seat(TEAM, &BO, true);
    let mut ada = handset(&registry, 1, laptop(1));
    let bo = handset(&registry, 2, laptop(2));
    let cy = handset(&registry, 3, laptop(3));
    let key = ada.key.clone();
    let bos = publish(&mut chat, &bo, &BO);
    chat.from(&ADA, &key, seal_group(TEAM)).unwrap();
    ada.found(TEAM);
    let (commit, welcome) = ada.add(&[bos]);
    chat.from(&ADA, &key, commit_in(TEAM, commit, Some(welcome)))
        .unwrap();
    ada.merge();
    assert!(!group(&chat, TEAM).unwrap().behind);

    let cys = publish(&mut chat, &cy, &CY);
    chat.seat(TEAM, &CY, true);
    let held = group(&chat, TEAM).unwrap();
    assert_eq!((held.behind, held.seated), (true, vec![3]));
    let leaves_cy_out = ada.update();
    assert_eq!(
        refusal(chat.from(&ADA, &key, commit_in(TEAM, leaves_cy_out, None))),
        code::WRONG_STATE
    );
    ada.clear();
    let (commit, welcome) = ada.add(&[cys]);
    chat.from(&ADA, &key, commit_in(TEAM, commit, Some(welcome)))
        .unwrap();
    ada.merge();
    let grown = group(&chat, TEAM).unwrap();
    assert_eq!((grown.behind, grown.epoch), (false, 2));
    assert_eq!(accounts_of(&grown), [Some(1), Some(2), Some(3)]);

    chat.seat(TEAM, &BO, false);
    assert!(group(&chat, TEAM).unwrap().behind);
    let keeps_bo = ada.update();
    assert_eq!(
        refusal(chat.from(&ADA, &key, commit_in(TEAM, keeps_bo, None))),
        code::WRONG_STATE
    );
    ada.clear();
    let removal = ada.remove(&[1]);
    chat.from(&ADA, &key, commit_in(TEAM, removal, None))
        .unwrap();
    assert!(!group(&chat, TEAM).unwrap().behind);
}

#[test]
fn a_key_package_carries_its_devices_chat_key_and_its_account_and_one_time_ones_go_first() {
    let (mut chat, registry) = dm();
    let bo = handset(&registry, 2, laptop(2));
    let other = handset(&registry, 2, phone(2));
    let publish_op = |package: Vec<u8>| Op::PublishKeyPackages {
        program: ROOMS.into(),
        key_packages: vec![package],
        last_resort: None,
    };
    let others = bytes(&other.key_package());
    assert_eq!(
        refusal(chat.from(&BO, &bo.key.clone(), publish_op(others))),
        code::INVALID_INPUT,
        "its leaf key is another device's"
    );
    let mut posing = handset(&registry, 2, tablet(2));
    posing.credential.credential = BasicCredential::new(crate::credential(b"net", 1)).into();
    let named_ada = bytes(&posing.key_package());
    assert_eq!(
        refusal(chat.from(&BO, &posing.key.clone(), publish_op(named_ada))),
        code::INVALID_INPUT,
        "its credential names another account"
    );
    assert_eq!(
        refusal(chat.from(&BO, &bo.key.clone(), publish_op(b"garbage".to_vec()))),
        code::INVALID_INPUT
    );
    let unlisted = handset(&registry, 1, phone(1));
    registry.borrow_mut().remove(&unlisted.key);
    let package = bytes(&unlisted.key_package());
    assert_eq!(
        refusal(chat.from(&ADA, &unlisted.key.clone(), publish_op(package))),
        code::UNAUTHORIZED,
        "a device with no chat entry in identity publishes nothing"
    );

    let one_time = bytes(&bo.key_package());
    let last = bytes(&bo.key_package());
    let both = Op::PublishKeyPackages {
        program: ROOMS.into(),
        key_packages: vec![one_time.clone()],
        last_resort: Some(last.clone()),
    };
    chat.from(&BO, &bo.key.clone(), both).unwrap();
    assert_eq!(usable(&chat, &bo.key), Some(one_time));
}

#[test]
fn a_room_sealed_before_mls_keeps_its_history_readable_and_takes_a_group() {
    let (mut chat, registry) = dm();
    chat.ok(&ADA, post(ROOM, "old", "before", None));
    let seq = seq_of(&chat, "old");
    {
        let ctx = chat.next(&ADA);
        crate::state::ROOM_EPOCHS.put(&ctx, &super::key(ROOM), &3);
        let body = crate::state::Body {
            epoch: 3,
            nonce: [7; 24],
            ct: b"opaque".to_vec(),
        };
        crate::state::SEALED_BODIES.put(&ctx, &(super::key(ROOM), seq), &body);
    }
    let asked = Query::Sealed {
        resource: room(ROOM),
        seqs: vec![seq],
    };
    let Reply::Sealed(old) = chat.ask(asked) else {
        panic!("Sealed answers Sealed");
    };
    assert_eq!((old[0].epoch, old[0].ct.clone()), (3, b"opaque".to_vec()));

    let mut ada = handset(&registry, 1, laptop(1));
    let key = ada.key.clone();
    ada.found(ROOM);
    let early = ada.say("new");
    assert_eq!(
        refusal(chat.from(&ADA, &key, post_mls(ROOM, "new", early))),
        code::WRONG_STATE,
        "a room sealed before MLS awaits its group"
    );
    assert_eq!(
        chat.refused(&ADA, post(ROOM, "plain", "in the clear", None)),
        code::WRONG_STATE
    );
    chat.from(&ADA, &key, seal_group(ROOM)).unwrap();
    assert_eq!(group(&chat, ROOM).unwrap().seated, [2]);
}

#[test]
fn swept_answers_how_far_chat_has_read_identitys_removal_log() {
    let (mut chat, registry) = dm();
    let (_ada, bo) = joined(&mut chat, &registry);
    assert_eq!(swept(&chat), (0, 0));
    registry.borrow_mut().remove(&bo.key);
    assert_eq!(swept(&chat), (0, 1));
    chat.ok(&CY, Op::Sweep { limit: 10 });
    assert_eq!(swept(&chat), (1, 1));
}

#[test]
fn only_a_persons_device_holds_key_packages_and_only_a_leaf_posts() {
    let (mut chat, registry) = dm();
    let (mut ada, _bo) = joined(&mut chat, &registry);
    let node = handset(&registry, 2, phone(2));
    if let Some(device) = registry.borrow_mut().devices.get_mut(&node.key) {
        device.kind = ::identity::DeviceKind::Node;
    }
    let packages = Op::PublishKeyPackages {
        program: ROOMS.into(),
        key_packages: vec![bytes(&node.key_package())],
        last_resort: None,
    };
    assert_eq!(
        refusal(chat.from(&BO, &node.key, packages)),
        code::UNAUTHORIZED
    );
    assert_eq!(usable(&chat, &node.key), None);

    let unleaved = handset(&registry, 1, phone(1));
    let said = ada.say("from a key the group never added");
    let posted = chat.from(&ADA, &unleaved.key, post_mls(ROOM, "m1", said));
    assert_eq!(refusal(posted), code::UNAUTHORIZED);
}

#[test]
fn a_device_that_replaces_its_chat_entry_is_removed_and_added_again_in_one_commit() {
    let (mut chat, registry) = dm();
    let (mut ada, old) = joined(&mut chat, &registry);
    publish(&mut chat, &old, &BO);
    let mut bo = handset(&registry, 2, old.key.clone());
    registry.borrow_mut().removed.push(::identity::Removed {
        seq: 1,
        key: bo.key.clone(),
        account: 2,
        program: Some(ROOMS.into()),
    });
    let fresh = publish(&mut chat, &bo, &BO);
    assert_eq!(
        usable(&chat, &bo.key),
        Some(bytes(&fresh)),
        "none under the old key"
    );
    chat.ok(&CY, Op::Sweep { limit: 10 });
    assert!(group(&chat, ROOM).unwrap().behind);

    let (commit, welcome) = ada.replace(&[1], vec![fresh]);
    chat.from(
        &ADA,
        &ada.key.clone(),
        commit_in(ROOM, commit, Some(welcome)),
    )
    .unwrap();
    ada.merge();
    let regrouped = group(&chat, ROOM).unwrap();
    assert_eq!((regrouped.epoch, regrouped.behind), (2, false));
    assert_eq!(accounts_of(&regrouped), [Some(1), Some(2)]);

    bo.join(&welcome_of(&chat, ROOM, 1).unwrap());
    let said = ada.say("again");
    chat.from(&ADA, &ada.key.clone(), post_mls(ROOM, "m1", said.clone()))
        .unwrap();
    assert_eq!(bo.hear(&said).unwrap(), Some(b"again".to_vec()));
}

#[test]
fn a_device_that_cannot_join_asks_to_rejoin_and_is_removed_and_added_again_in_one_commit() {
    let (mut chat, registry) = dm();
    let (mut ada, mut bo) = joined(&mut chat, &registry);
    let stranger = handset(&registry, 1, phone(1));
    let asked = Op::Rejoin {
        resource: room(ROOM),
    };
    assert_eq!(
        refusal(chat.from(&ADA, &stranger.key, asked.clone())),
        code::UNAUTHORIZED
    );
    chat.from(&BO, &bo.key.clone(), asked).unwrap();
    let marked = group(&chat, ROOM).unwrap();
    assert!(marked.behind);
    assert!(marked.leaves[1].as_ref().unwrap().rejoining);

    let keeps_the_leaf = ada.update();
    assert_eq!(
        refusal(chat.from(
            &ADA,
            &ada.key.clone(),
            commit_in(ROOM, keeps_the_leaf, None)
        )),
        code::WRONG_STATE
    );
    ada.clear();
    let again = publish(&mut chat, &bo, &BO);
    let (commit, welcome) = ada.replace(&[1], vec![again]);
    chat.from(
        &ADA,
        &ada.key.clone(),
        commit_in(ROOM, commit, Some(welcome)),
    )
    .unwrap();
    ada.merge();
    let regrouped = group(&chat, ROOM).unwrap();
    assert_eq!((regrouped.epoch, regrouped.behind), (2, false));
    assert!(!regrouped.leaves[1].as_ref().unwrap().rejoining);

    let mut left = bo.group.take().unwrap();
    left.delete(bo.provider.storage()).unwrap();
    bo.join(&welcome_of(&chat, ROOM, 1).unwrap());
    let said = ada.say("back in");
    chat.from(&ADA, &ada.key.clone(), post_mls(ROOM, "m1", said.clone()))
        .unwrap();
    assert_eq!(bo.hear(&said).unwrap(), Some(b"back in".to_vec()));
}

#[test]
fn a_handed_key_package_is_taken_only_under_its_programs_entry() {
    let (mut chat, registry) = dm();
    let ada = handset(&registry, 1, phone(1));
    let package = bytes(&ada.key_package());
    let adopt = |chat: &mut Talk, program: &str, device: Vec<u8>| {
        let ctx = chat.next(&ROOM_PROGRAM);
        let program = ::program::ProgramId::from(program);
        let bytes = package.clone();
        chat.store
            .attempt(|| {
                mls_groups::adopt_key_package(
                    &ctx,
                    &program,
                    device,
                    bytes,
                    false,
                    crate::sealed::PEOPLE,
                )
            })
            .unwrap()
    };
    assert!(!adopt(&mut chat, "elsewhere", phone(1)));
    assert!(!adopt(&mut chat, ROOMS, phone(2)));
    assert_eq!(usable(&chat, &phone(1)), None);
    assert!(adopt(&mut chat, ROOMS, phone(1)));
    assert_eq!(usable(&chat, &phone(1)), Some(package));
}

fn device_handset(registry: &Shared, account: u64, key: Vec<u8>) -> Handset {
    let devices = |place: &str| crate::group_id(b"net", place);
    mls_groups::testing::handset(registry, ROOMS, b"net", devices, account, key)
}

fn devices_of(account: u64) -> String {
    format!("devices/{ROOMS}/{account}/0")
}

fn devices_at(chat: &Talk, account: u64) -> Option<(u64, crate::Group)> {
    let asked = Query::DeviceGroup {
        program: ROOMS.into(),
        account,
    };
    let Reply::DeviceGroup(group) = chat.ask(asked) else {
        panic!("DeviceGroup answers DeviceGroup");
    };
    group
}

fn device_group(chat: &Talk, account: u64) -> Option<crate::Group> {
    devices_at(chat, account).map(|(_, group)| group)
}

fn seal_devices(generation: u64) -> Op {
    Op::SealDevices {
        program: ROOMS.into(),
        generation,
    }
}

fn commit_devices(commit: Vec<u8>, welcome: Option<Vec<u8>>, chain: Vec<u8>) -> Op {
    Op::CommitDevices {
        program: ROOMS.into(),
        commit,
        welcome,
        chain,
    }
}

fn archive(epoch: u64, devices_epoch: u64, sealed: Vec<u8>) -> Op {
    Op::Archive {
        resource: room(ROOM),
        epoch,
        generation: 0,
        devices_epoch,
        sealed,
    }
}

#[test]
fn a_device_group_takes_its_accounts_devices_and_keeps_the_archive_chain_its_commits_carry() {
    let (mut chat, registry) = dm();
    let mut ada = device_handset(&registry, 1, laptop(1));
    let adas_phone = device_handset(&registry, 1, phone(1));
    let phone_package = publish(&mut chat, &adas_phone, &ADA);
    let key = ada.key.clone();
    let seal = seal_devices(0);
    chat.from(&ADA, &key, seal.clone()).unwrap();
    ada.found(&devices_of(1));
    assert_eq!(accounts_of(&device_group(&chat, 1).unwrap()), [Some(1)]);
    assert_eq!(
        refusal(chat.from(&ADA, &key, seal)),
        code::WRONG_STATE,
        "one device group an account"
    );

    let (grow, welcome) = ada.add(&[phone_package]);
    let unchained = commit_devices(grow.clone(), Some(welcome.clone()), vec![]);
    assert_eq!(
        refusal(chat.from(&ADA, &key, unchained)),
        code::INVALID_INPUT,
        "a device group commit carries its chain"
    );
    chat.from(&ADA, &key, commit_devices(grow, Some(welcome), vec![7; 48]))
        .unwrap();
    ada.merge();
    assert_eq!(
        accounts_of(&device_group(&chat, 1).unwrap()),
        [Some(1), Some(1)]
    );
    let asked = Query::ArchiveChain {
        program: ROOMS.into(),
        account: 1,
        generation: 0,
        from: 0,
        limit: 10,
    };
    let Reply::ArchiveChain(chain) = chat.ask(asked) else {
        panic!("ArchiveChain answers ArchiveChain");
    };
    assert_eq!(chain, [(1, vec![7; 48])]);
    let asked = Query::DeviceWelcome {
        program: ROOMS.into(),
        account: 1,
        generation: 0,
        epoch: 0,
    };
    let Reply::Welcome(welcome) = chat.ask(asked) else {
        panic!("DeviceWelcome answers Welcome");
    };
    assert!(welcome.is_some());
    assert_eq!(device_group(&chat, 2), None);
}

#[test]
fn an_archive_row_comes_from_a_device_of_the_room_and_of_its_device_group_and_the_first_stays() {
    let (mut chat, registry) = dm();
    let (ada, _bo) = joined(&mut chat, &registry);
    let key = ada.key.clone();
    assert_eq!(
        refusal(chat.from(&ADA, &key, archive(1, 0, vec![1]))),
        code::WRONG_STATE,
        "no device group yet"
    );
    let mut devices = device_handset(&registry, 1, laptop(1));
    chat.from(&ADA, &key, seal_devices(0)).unwrap();
    devices.found(&devices_of(1));
    assert_eq!(
        refusal(chat.from(&ADA, &key, archive(2, 0, vec![1]))),
        code::INVALID_INPUT,
        "the room is at epoch 1"
    );
    assert_eq!(
        refusal(chat.from(&ADA, &key, archive(1, 1, vec![1]))),
        code::INVALID_INPUT,
        "the device group is at epoch 0"
    );
    chat.from(&ADA, &key, archive(1, 0, vec![1])).unwrap();
    chat.from(&ADA, &key, archive(1, 0, vec![2])).unwrap();
    let elsewhere = Op::Archive {
        resource: room(ROOM),
        epoch: 1,
        generation: 1,
        devices_epoch: 0,
        sealed: vec![4],
    };
    assert_eq!(
        refusal(chat.from(&ADA, &key, elsewhere)),
        code::WRONG_STATE,
        "rows go under the current device group"
    );
    assert_eq!(
        refusal(chat.from(&BO, &laptop(2), archive(1, 0, vec![3]))),
        code::WRONG_STATE,
        "bo has no device group"
    );
    let asked = Query::Archived {
        resource: room(ROOM),
        account: 1,
        from: 0,
        limit: 10,
    };
    let Reply::Archived(rows) = chat.ask(asked) else {
        panic!("Archived answers Archived");
    };
    assert_eq!(
        rows,
        [crate::ArchiveRow {
            epoch: 1,
            generation: 0,
            devices_epoch: 0,
            sealed: vec![1],
        }]
    );
}

#[test]
fn a_device_group_none_of_whose_leaves_is_live_starts_again_as_the_next_generation() {
    let (mut chat, registry) = dm();
    let mut old = device_handset(&registry, 1, laptop(1));
    chat.from(&ADA, &old.key.clone(), seal_devices(0)).unwrap();
    old.found(&devices_of(1));
    let fresh = device_handset(&registry, 1, phone(1));
    let key = fresh.key.clone();
    assert_eq!(
        refusal(chat.from(&ADA, &key, seal_devices(1))),
        code::WRONG_STATE,
        "the laptop is live and adds the phone"
    );
    let _replaced = device_handset(&registry, 1, laptop(1));
    assert_eq!(
        refusal(chat.from(&ADA, &key, seal_devices(2))),
        code::WRONG_STATE,
        "the next generation is 1"
    );
    chat.from(&ADA, &key, seal_devices(1)).unwrap();
    let (generation, group) = devices_at(&chat, 1).unwrap();
    assert_eq!((generation, accounts_of(&group)), (1, vec![Some(1)]));
    assert_eq!(
        group.leaves[0].as_ref().map(|leaf| leaf.device.clone()),
        Some(phone(1))
    );
}

fn account_handset(registry: &Shared, account: u64) -> Handset {
    handset(
        registry,
        account,
        mls_groups::account_device(ROOMS, account),
    )
}

fn account_key_op(epoch: u64, mls_signature_key: [u8; 32]) -> Op {
    Op::AccountKey {
        program: ROOMS.into(),
        generation: 0,
        epoch,
        mls_signature_key,
        sealed: vec![9; 88],
    }
}

fn account_key_of(chat: &Talk, account: u64) -> Option<crate::AccountKey> {
    let asked = Query::AccountKey {
        program: ROOMS.into(),
        account,
    };
    let Reply::AccountKey(row) = chat.ask(asked) else {
        panic!("AccountKey answers AccountKey");
    };
    row
}

#[test]
fn an_account_leaf_signs_under_its_device_groups_key_and_each_device_of_that_group_acts_for_it() {
    let (mut chat, registry) = dm();
    let mut ada = device_handset(&registry, 1, laptop(1));
    let adas_phone = device_handset(&registry, 1, phone(1));
    let phone_package = publish(&mut chat, &adas_phone, &ADA);
    let laptop_key = ada.key.clone();
    chat.from(&ADA, &laptop_key, seal_devices(0)).unwrap();
    ada.found(&devices_of(1));
    let (grow, welcome) = ada.add(&[phone_package]);
    chat.from(
        &ADA,
        &laptop_key,
        commit_devices(grow, Some(welcome), vec![7; 48]),
    )
    .unwrap();
    ada.merge();

    let mut account = account_handset(&registry, 1);
    let signature_key: [u8; 32] = account.signer.public().try_into().unwrap();
    assert_eq!(
        refusal(chat.from(&ADA, &laptop_key, account_key_op(0, signature_key))),
        code::WRONG_STATE,
        "the account key is set on the device group's current epoch"
    );
    assert_eq!(
        refusal(chat.from(&ADA, &tablet(1), account_key_op(1, signature_key))),
        code::UNAUTHORIZED,
        "only a device of the device group sets it"
    );
    chat.from(&ADA, &adas_phone.key, account_key_op(1, signature_key))
        .unwrap();
    let unsealed = Op::AccountKey {
        program: ROOMS.into(),
        generation: 0,
        epoch: 1,
        mls_signature_key: signature_key,
        sealed: vec![],
    };
    assert_eq!(
        refusal(chat.from(&ADA, &adas_phone.key, unsealed)),
        code::INVALID_INPUT,
        "the account key travels sealed to the device group"
    );
    chat.from(&ADA, &adas_phone.key, account_key_op(1, signature_key))
        .unwrap();
    let row = account_key_of(&chat, 1).unwrap();
    assert_eq!(
        (row.epoch, row.mls_signature_key, row.sealed),
        (1, signature_key, vec![9; 88])
    );

    let package = account.key_package();
    let unuploaded = Op::PublishAccountKeyPackages {
        program: ROOMS.into(),
        key_packages: vec![bytes(&package)],
        last_resort: None,
        upload: vec![],
    };
    assert_eq!(
        refusal(chat.from(&ADA, &laptop_key, unuploaded)),
        code::INVALID_INPUT,
        "account packages carry their upload for the other devices"
    );
    let publish_account = Op::PublishAccountKeyPackages {
        program: ROOMS.into(),
        key_packages: vec![bytes(&package)],
        last_resort: None,
        upload: vec![5; 40],
    };
    assert_eq!(
        refusal(chat.from(&ADA, &tablet(1), publish_account.clone())),
        code::UNAUTHORIZED,
        "only a device of the device group publishes the account leaf's packages"
    );
    chat.from(&ADA, &laptop_key, publish_account).unwrap();
    assert_eq!(usable(&chat, &account.key), Some(bytes(&package)));
    let asked = Query::AccountUploads {
        program: ROOMS.into(),
        account: 1,
        from: 0,
        limit: 10,
    };
    let Reply::AccountUploads(uploads) = chat.ask(asked) else {
        panic!("AccountUploads answers AccountUploads");
    };
    assert_eq!(uploads, [(0, 1, vec![5; 40])]);

    let mut bo = handset(&registry, 2, laptop(2));
    let bo_key = bo.key.clone();
    chat.from(&BO, &bo_key, seal_group(ROOM)).unwrap();
    bo.found(ROOM);
    let (commit, welcome) = bo.add(&[package]);
    chat.from(&BO, &bo_key, commit_in(ROOM, commit, Some(welcome)))
        .unwrap();
    bo.merge();
    let leaves = group(&chat, ROOM).unwrap().leaves;
    let account_leaf = leaves[1].as_ref().map(|leaf| leaf.device.clone());
    assert_eq!(account_leaf, Some(account.key.clone()));
    account.join(&welcome_of(&chat, ROOM, 0).unwrap());

    let hello = account.say("from the account leaf");
    let as_account = |message_id: &str, message: Vec<u8>, generation: u8| Op::PostAccountMls {
        at: at(ROOM, None),
        message_id: message_id.into(),
        message,
        in_timeline: false,
        generation_id: vec![generation; 32],
    };
    assert_eq!(
        refusal(chat.from(&ADA, &tablet(1), as_account("outside", hello.clone(), 1))),
        code::UNAUTHORIZED,
        "a device outside the device group does not act for the account leaf"
    );
    assert_eq!(
        refusal(chat.from(&ADA, &adas_phone.key, post_mls(ROOM, "own", hello.clone()))),
        code::UNAUTHORIZED,
        "a device that holds no leaf of its own posts as the account leaf"
    );
    chat.from(
        &ADA,
        &adas_phone.key,
        as_account("inside", hello.clone(), 1),
    )
    .unwrap();
    assert_eq!(
        refusal(chat.from(&ADA, &laptop_key, as_account("twice", hello, 1))),
        code::WRONG_STATE,
        "one post a generation id an epoch"
    );
    let seq = seq_of(&chat, "inside");
    let posts = mls_posts(&chat, ROOM, seq - 1);
    assert_eq!(
        bo.hear(&posts[0].message),
        Ok(Some(b"from the account leaf".to_vec()))
    );

    let bos_phone = handset(&registry, 2, phone(2));
    let bos_phone_package = publish(&mut chat, &bos_phone, &BO);
    let (grow, welcome) = account.add(&[bos_phone_package]);
    assert_eq!(
        refusal(chat.from(
            &ADA,
            &tablet(1),
            commit_in(ROOM, grow.clone(), Some(welcome.clone()))
        )),
        code::UNAUTHORIZED,
        "an account leaf's commit is framed by a device of its device group"
    );
    chat.from(&ADA, &laptop_key, commit_in(ROOM, grow, Some(welcome)))
        .unwrap();
    assert_eq!(group(&chat, ROOM).unwrap().epoch, 2);

    let rejoin = Op::Rejoin {
        resource: room(ROOM),
    };
    chat.from(&ADA, &adas_phone.key, rejoin).unwrap();
    let marked = group(&chat, ROOM).unwrap();
    assert!(
        marked.behind && marked.leaves[1].as_ref().unwrap().rejoining,
        "a device of the device group asks the account leaf to rejoin"
    );

    registry.borrow_mut().remove(&adas_phone.key);
    chat.ok(&CY, Op::Sweep { limit: 10 });
    assert!(
        account_key_of(&chat, 1).unwrap().retired,
        "removing a device of the device group retires the account key"
    );
    assert_eq!(
        refusal(chat.from(&ADA, &laptop_key, account_key_op(1, signature_key))),
        code::WRONG_STATE,
        "a new account key waits until the device group commits the removed device out"
    );
}

#[test]
fn a_new_account_key_drops_the_packages_held_under_the_old_one() {
    let (mut chat, registry) = dm();
    let mut ada = device_handset(&registry, 1, laptop(1));
    let laptop_key = ada.key.clone();
    chat.from(&ADA, &laptop_key, seal_devices(0)).unwrap();
    ada.found(&devices_of(1));
    let first = account_handset(&registry, 1);
    let first_key: [u8; 32] = first.signer.public().try_into().unwrap();
    chat.from(&ADA, &laptop_key, account_key_op(0, first_key))
        .unwrap();
    let publish_account = Op::PublishAccountKeyPackages {
        program: ROOMS.into(),
        key_packages: vec![bytes(&first.key_package())],
        last_resort: None,
        upload: vec![5; 40],
    };
    chat.from(&ADA, &laptop_key, publish_account).unwrap();
    assert!(usable(&chat, &first.key).is_some());

    let second = account_handset(&registry, 1);
    let second_key: [u8; 32] = second.signer.public().try_into().unwrap();
    chat.from(&ADA, &laptop_key, account_key_op(0, second_key))
        .unwrap();
    assert_eq!(usable(&chat, &first.key), None);
    assert_eq!(
        account_key_of(&chat, 1).unwrap().mls_signature_key,
        second_key
    );
}
