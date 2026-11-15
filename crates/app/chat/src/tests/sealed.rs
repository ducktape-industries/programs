//! Sealed rooms on MLS: a device's KeyPackages, a group's commits checked against its leaf table and
//! identity's device records, and posts held while the group is behind, over openmls devices.
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use ::program::{Error, Origin, Roster, Sibling, code, identity_role};
use openmls::prelude::tls_codec::{Deserialize as TlsDeserialize, Serialize as TlsSerialize};
use openmls::prelude::{
    BasicCredential, Ciphersuite, CredentialWithKey, GroupId, KeyPackage as MlsKeyPackage,
    LeafNodeIndex, MIXED_PLAINTEXT_WIRE_FORMAT_POLICY, MlsGroup, MlsGroupCreateConfig,
    MlsGroupJoinConfig, MlsMessageBodyIn, MlsMessageIn, MlsMessageOut, ProcessedMessageContent,
    ProtocolMessage, StagedWelcome,
};
use openmls::treesync::LeafNodeParameters;
use openmls_basic_credential::SignatureKeyPair;
use openmls_rust_crypto::OpenMlsRustCrypto;
use openmls_traits::OpenMlsProvider;
use store::PageResponse;

use super::*;
use crate::Block;

const ROOM: &str = "dm-1-2";
const TEAM: &str = "team";
const SUITE: Ciphersuite = Ciphersuite::MLS_128_DHKEMX25519_AES128GCM_SHA256_Ed25519;

fn laptop(account: u64) -> Vec<u8> {
    account.to_be_bytes().to_vec()
}

fn phone(account: u64) -> Vec<u8> {
    vec![account as u8, 2]
}

fn tablet(account: u64) -> Vec<u8> {
    vec![account as u8, 3]
}

#[derive(Default)]
struct Registry {
    devices: BTreeMap<Vec<u8>, ::identity::Device>,
    removed: Vec<::identity::Removed>,
}

type Shared = Rc<RefCell<Registry>>;

impl Registry {
    fn remove(&mut self, key: &[u8]) {
        let Some(device) = self.devices.remove(key) else {
            panic!("no device to remove");
        };
        let seq = self.removed.len() as u64 + 1;
        self.removed.push(::identity::Removed {
            seq,
            key: key.to_vec(),
            account: device.account,
            program: None,
        });
    }
}

fn held_keys() -> Roster {
    let held = (1..=7u64).flat_map(|n| [(laptop(n), n), (phone(n), n), (tablet(n), n)]);
    Roster {
        keys: held.collect(),
        profiles: roster().into_iter().map(|p| (p.number, p)).collect(),
    }
}

fn identity_answer(roster: &Roster, registry: &Registry, request: &[u8]) -> Result<Vec<u8>, Error> {
    let asked: Result<::identity::Query, _> = abi::decode(request);
    let reply = match asked {
        Ok(::identity::Query::Device { key }) => {
            ::identity::Reply::Device(registry.devices.get(&key).cloned())
        }
        Ok(::identity::Query::Devices { account, .. }) => {
            let items = (registry.devices.values())
                .filter(|device| device.account == account)
                .cloned()
                .collect();
            ::identity::Reply::Devices(PageResponse {
                height: 0,
                items,
                next: None,
            })
        }
        Ok(::identity::Query::Removals { after, limit }) => ::identity::Reply::Removals {
            removed: (registry.removed.iter())
                .filter(|removed| removed.seq > after)
                .take(limit as usize)
                .cloned()
                .collect(),
            head: registry.removed.len() as u64,
        },
        _ => return identity_role(roster, request),
    };
    Ok(abi::encode(&reply))
}

struct Handset {
    key: Vec<u8>,
    provider: OpenMlsRustCrypto,
    signer: SignatureKeyPair,
    credential: CredentialWithKey,
    group: Option<MlsGroup>,
}

fn handset(registry: &Shared, account: u64, key: Vec<u8>) -> Handset {
    let provider = OpenMlsRustCrypto::default();
    let signer = SignatureKeyPair::new(SUITE.signature_algorithm()).unwrap();
    signer.store(provider.storage()).unwrap();
    let credential = CredentialWithKey {
        credential: BasicCredential::new(crate::credential(b"net", account)).into(),
        signature_key: signer.public().into(),
    };
    let mls_signature_key: [u8; 32] = signer.public().try_into().unwrap();
    let entry = ::identity::DeviceEntry {
        program: "chat".into(),
        agreement_key: [0; 32],
        mls_signature_key,
        signature: vec![],
        added_at: 0,
    };
    let device = ::identity::Device {
        account,
        key: key.clone(),
        kind: ::identity::DeviceKind::Person,
        entries: vec![entry],
    };
    registry.borrow_mut().devices.insert(key.clone(), device);
    Handset {
        key,
        provider,
        signer,
        credential,
        group: None,
    }
}

fn wire(message: &MlsMessageOut) -> Vec<u8> {
    message.tls_serialize_detached().unwrap()
}

fn bytes(package: &MlsKeyPackage) -> Vec<u8> {
    package.tls_serialize_detached().unwrap()
}

impl Handset {
    fn key_package(&self) -> MlsKeyPackage {
        MlsKeyPackage::builder()
            .build(SUITE, &self.provider, &self.signer, self.credential.clone())
            .unwrap()
            .key_package()
            .clone()
    }

    fn found(&mut self, channel_id: &str) {
        let config = MlsGroupCreateConfig::builder()
            .ciphersuite(SUITE)
            .wire_format_policy(MIXED_PLAINTEXT_WIRE_FORMAT_POLICY)
            .use_ratchet_tree_extension(true)
            .build();
        let id = GroupId::from_slice(&crate::group_id(b"net", channel_id));
        let group = MlsGroup::new_with_group_id(
            &self.provider,
            &self.signer,
            &config,
            id,
            self.credential.clone(),
        )
        .unwrap();
        self.group = Some(group);
    }

    fn add(&mut self, packages: &[MlsKeyPackage]) -> (Vec<u8>, Vec<u8>) {
        let (provider, signer) = (&self.provider, &self.signer);
        let group = self.group.as_mut().expect("in a group");
        let (commit, welcome, _) = group.add_members(provider, signer, packages).unwrap();
        (wire(&commit), wire(&welcome))
    }

    fn remove(&mut self, leaves: &[u32]) -> Vec<u8> {
        let leaves: Vec<LeafNodeIndex> = leaves.iter().map(|leaf| LeafNodeIndex::new(*leaf)).collect();
        let (provider, signer) = (&self.provider, &self.signer);
        let group = self.group.as_mut().expect("in a group");
        let (commit, _, _) = group.remove_members(provider, signer, &leaves).unwrap();
        wire(&commit)
    }

    fn replace(&mut self, leaves: &[u32], packages: Vec<MlsKeyPackage>) -> (Vec<u8>, Vec<u8>) {
        let (provider, signer) = (&self.provider, &self.signer);
        let group = self.group.as_mut().expect("in a group");
        let bundle = group
            .commit_builder()
            .propose_adds(packages)
            .propose_removals(leaves.iter().map(|leaf| LeafNodeIndex::new(*leaf)))
            .load_psks(provider.storage())
            .unwrap()
            .build(provider.rand(), provider.crypto(), signer, |_| true)
            .unwrap()
            .stage_commit(provider)
            .unwrap();
        let (commit, welcome, _) = bundle.into_messages();
        (wire(&commit), wire(&welcome.expect("an add carries a welcome")))
    }

    fn update(&mut self) -> Vec<u8> {
        let (provider, signer) = (&self.provider, &self.signer);
        let group = self.group.as_mut().expect("in a group");
        let bundle = group
            .self_update(provider, signer, LeafNodeParameters::default())
            .unwrap();
        wire(bundle.commit())
    }

    fn merge(&mut self) {
        let provider = &self.provider;
        self.group.as_mut().unwrap().merge_pending_commit(provider).unwrap();
    }

    fn clear(&mut self) {
        let storage = self.provider.storage();
        self.group.as_mut().unwrap().clear_pending_commit(storage).unwrap();
    }

    fn say(&mut self, text: &str) -> Vec<u8> {
        let (provider, signer) = (&self.provider, &self.signer);
        let group = self.group.as_mut().expect("in a group");
        wire(&group.create_message(provider, signer, text.as_bytes()).unwrap())
    }

    fn join(&mut self, welcome: &[u8]) {
        let message = MlsMessageIn::tls_deserialize_exact(welcome).unwrap();
        let MlsMessageBodyIn::Welcome(welcome) = message.extract() else {
            panic!("not a welcome");
        };
        let config = MlsGroupJoinConfig::builder()
            .wire_format_policy(MIXED_PLAINTEXT_WIRE_FORMAT_POLICY)
            .use_ratchet_tree_extension(true)
            .build();
        let group = StagedWelcome::new_from_welcome(&self.provider, &config, welcome, None)
            .unwrap()
            .into_group(&self.provider)
            .unwrap();
        self.group = Some(group);
    }

    fn hear(&mut self, sent: &[u8]) -> Result<Option<Vec<u8>>, String> {
        let message = MlsMessageIn::tls_deserialize_exact(sent).map_err(|e| format!("{e:?}"))?;
        let protocol: ProtocolMessage = message
            .try_into_protocol_message()
            .map_err(|e| format!("{e:?}"))?;
        let provider = &self.provider;
        let group = self.group.as_mut().ok_or("in no group")?;
        let processed = group
            .process_message(provider, protocol)
            .map_err(|e| format!("{e:?}"))?;
        match processed.into_content() {
            ProcessedMessageContent::ApplicationMessage(said) => Ok(Some(said.into_bytes())),
            ProcessedMessageContent::StagedCommitMessage(staged) => {
                group
                    .merge_staged_commit(provider, *staged)
                    .map_err(|e| format!("{e:?}"))?;
                Ok(None)
            }
            _ => Ok(None),
        }
    }
}

impl Chat {
    fn from(&mut self, who: &Principal, key: &[u8], op: Op) -> Result<(), Error> {
        self.height += 1;
        let ctx = (self.store).exec(self.env(Origin::Signed(key.to_vec()), Some(who.clone())));
        self.store.attempt(|| crate::Chat::execute(&ctx, op))
    }
}

fn refusal(result: Result<(), Error>) -> String {
    match result {
        Ok(()) => panic!("taken, where a refusal was due"),
        Err(refused) => refused.code,
    }
}

fn dm() -> (Chat, Shared) {
    let mut chat = Chat::default();
    let registry: Shared = Rc::default();
    let roster = held_keys();
    let shared = registry.clone();
    let answer: Sibling = Box::new(move |_, request| {
        identity_answer(&roster, &shared.borrow(), request)
    });
    let identity = MockHost::role(abi::role::IDENTITY);
    chat.store.borrow_mut().siblings.insert(identity, answer);
    let open = Op::CreateDmChannel {
        counterpart: 2,
        name: "ada and bo".into(),
    };
    chat.ok(&ADA, open);
    (chat, registry)
}

fn publish(chat: &mut Chat, handset: &Handset, who: &Principal) -> MlsKeyPackage {
    let package = handset.key_package();
    let op = Op::PublishKeyPackages {
        key_packages: vec![bytes(&package)],
        last_resort: None,
    };
    chat.from(who, &handset.key, op).unwrap();
    package
}

fn seal_group(channel_id: &str) -> Op {
    Op::SealGroup {
        channel_id: channel_id.into(),
    }
}

fn commit_in(channel_id: &str, commit: Vec<u8>, welcome: Option<Vec<u8>>) -> Op {
    Op::Commit {
        channel_id: channel_id.into(),
        commit,
        welcome,
    }
}

fn post_mls(channel_id: &str, message_id: &str, message: Vec<u8>) -> Op {
    Op::PostMls {
        channel_id: channel_id.into(),
        message_id: message_id.into(),
        thread: None,
        message,
    }
}

fn seat_in(channel: &str, who: &Principal, member: bool) -> Op {
    Op::SetMembership {
        channel_id: channel.into(),
        principal: who.clone(),
        member,
    }
}

fn group(chat: &Chat, channel_id: &str) -> Option<crate::Group> {
    let asked = Query::Group {
        channel_id: channel_id.into(),
    };
    let Reply::Group(group) = chat.ask(asked) else {
        panic!("Group answers Group");
    };
    group
}

fn welcome_of(chat: &Chat, channel_id: &str, epoch: u64) -> Option<Vec<u8>> {
    let asked = Query::Welcome {
        channel_id: channel_id.into(),
        epoch,
    };
    let Reply::Welcome(welcome) = chat.ask(asked) else {
        panic!("Welcome answers Welcome");
    };
    welcome
}

fn seq_of(chat: &Chat, message_id: &str) -> u64 {
    let held = crate::state::MESSAGE_IDS.get(&chat.reads(), &message_id.to_owned());
    held.unwrap().expect("the message was written").1
}

fn mls_posts(chat: &Chat, channel_id: &str, after: u64) -> Vec<crate::MlsRow> {
    let asked = Query::MlsSealed {
        channel_id: channel_id.into(),
        after,
        limit: 10,
    };
    let Reply::MlsSealed(rows) = chat.ask(asked) else {
        panic!("MlsSealed answers MlsSealed");
    };
    rows
}

fn usable(chat: &Chat, device: &[u8]) -> Option<Vec<u8>> {
    let asked = Query::KeyPackages {
        devices: vec![device.to_vec()],
    };
    let Reply::KeyPackages(mut answered) = chat.ask(asked) else {
        panic!("KeyPackages answers KeyPackages");
    };
    answered.remove(0).1
}

fn swept(chat: &Chat) -> (u64, u64) {
    let Reply::Swept { swept, head } = chat.ask(Query::Swept) else {
        panic!("Swept answers Swept");
    };
    (swept, head)
}

fn accounts_of(group: &crate::Group) -> Vec<Option<u64>> {
    let leaves = group.leaves.iter();
    leaves.map(|leaf| leaf.as_ref().map(|leaf| leaf.account)).collect()
}

fn joined(chat: &mut Chat, registry: &Shared) -> (Handset, Handset) {
    let mut ada = handset(registry, 1, laptop(1));
    let mut bo = handset(registry, 2, laptop(2));
    let bos = publish(chat, &bo, &BO);
    chat.from(&ADA, &ada.key.clone(), seal_group(ROOM)).unwrap();
    ada.found(ROOM);
    let (commit, welcome) = ada.add(&[bos]);
    chat.from(&ADA, &ada.key.clone(), commit_in(ROOM, commit, Some(welcome)))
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
    assert_eq!(held, code::WRONG_STATE, "the room waits for the commit that adds bo");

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
    chat.from(&ADA, &key, post_mls(ROOM, "hello", hello)).unwrap();
    let seq = seq_of(&chat, "hello");
    let posts = mls_posts(&chat, ROOM, seq - 1);
    assert_eq!((posts[0].epoch, posts[0].author.clone()), (1, ADA));
    assert_eq!(bo.hear(&posts[0].message), Ok(Some(b"hello".to_vec())));
    let shown = crate::state::message(&chat.reads(), ROOM, seq).unwrap();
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
        Op::DeleteMessage {
            channel_id: ROOM.into(),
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
    chat.from(&ADA, &key, commit_in(ROOM, commit.clone(), Some(welcome.clone())))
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
    chat.from(&ADA, &key, commit_in(ROOM, removal, None)).unwrap();
    ada.merge();
    let left = group(&chat, ROOM).unwrap();
    assert_eq!((left.epoch, left.behind), (2, false));
    assert_eq!(accounts_of(&left), [Some(1)]);

    let after = ada.say("after");
    chat.from(&ADA, &key, post_mls(ROOM, "m2", after.clone())).unwrap();
    assert!(bo.hear(&after).is_err(), "a removed device reads nothing after");
}

#[test]
fn a_reader_seated_or_unseated_holds_a_sealed_group_until_a_commit_matches_it() {
    let (mut chat, registry) = dm();
    chat.ok(&ADA, create(TEAM, PostPolicy::MembersOnly));
    chat.ok(&ADA, seat_in(TEAM, &BO, true));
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
    chat.ok(&ADA, seat_in(TEAM, &CY, true));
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

    chat.ok(&ADA, seat_in(TEAM, &BO, false));
    assert!(group(&chat, TEAM).unwrap().behind);
    let keeps_bo = ada.update();
    assert_eq!(
        refusal(chat.from(&ADA, &key, commit_in(TEAM, keeps_bo, None))),
        code::WRONG_STATE
    );
    ada.clear();
    let removal = ada.remove(&[1]);
    chat.from(&ADA, &key, commit_in(TEAM, removal, None)).unwrap();
    assert!(!group(&chat, TEAM).unwrap().behind);
}

#[test]
fn a_key_package_carries_its_devices_chat_key_and_its_account_and_one_time_ones_go_first() {
    let (mut chat, registry) = dm();
    let bo = handset(&registry, 2, laptop(2));
    let other = handset(&registry, 2, phone(2));
    let publish_op = |package: Vec<u8>| Op::PublishKeyPackages {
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
        crate::state::ROOM_EPOCHS.put(&ctx, &ROOM.to_owned(), &3);
        let body = crate::state::Body {
            epoch: 3,
            nonce: [7; 24],
            ct: b"opaque".to_vec(),
        };
        crate::state::SEALED_BODIES.put(&ctx, &(ROOM.to_owned(), seq), &body);
    }
    let asked = Query::Sealed {
        channel_id: ROOM.into(),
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
        key_packages: vec![bytes(&node.key_package())],
        last_resort: None,
    };
    assert_eq!(refusal(chat.from(&BO, &node.key, packages)), code::UNAUTHORIZED);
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
        program: Some("chat".into()),
    });
    let fresh = publish(&mut chat, &bo, &BO);
    assert_eq!(usable(&chat, &bo.key), Some(bytes(&fresh)), "none under the old key");
    chat.ok(&CY, Op::Sweep { limit: 10 });
    assert!(group(&chat, ROOM).unwrap().behind);

    let (commit, welcome) = ada.replace(&[1], vec![fresh]);
    chat.from(&ADA, &ada.key.clone(), commit_in(ROOM, commit, Some(welcome)))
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
        channel_id: ROOM.into(),
    };
    assert_eq!(refusal(chat.from(&ADA, &stranger.key, asked.clone())), code::UNAUTHORIZED);
    chat.from(&BO, &bo.key.clone(), asked).unwrap();
    let marked = group(&chat, ROOM).unwrap();
    assert!(marked.behind);
    assert!(marked.leaves[1].as_ref().unwrap().rejoining);

    let keeps_the_leaf = ada.update();
    assert_eq!(
        refusal(chat.from(&ADA, &ada.key.clone(), commit_in(ROOM, keeps_the_leaf, None))),
        code::WRONG_STATE
    );
    ada.clear();
    let again = publish(&mut chat, &bo, &BO);
    let (commit, welcome) = ada.replace(&[1], vec![again]);
    chat.from(&ADA, &ada.key.clone(), commit_in(ROOM, commit, Some(welcome)))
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
