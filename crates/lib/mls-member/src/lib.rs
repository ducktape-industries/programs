//! A device's MLS member over openmls, for a view whose program keeps MLS groups (mls-groups): its
//! signature key, its KeyPackages' private keys and each group it holds in one storage, which the
//! view keeps sealed on the device (`kept`) after each step, its randomness from host.random.
pub mod account;
pub mod form;
pub mod kept;
pub mod random;
mod reader;

use std::collections::BTreeMap;

use borsh::{BorshDeserialize, BorshSerialize};
use openmls::component::{ComponentId, ComponentType};
use openmls::components::vc_derivation_info::{
    EmulationEpochState, EpochId, KeyPackageUpload, VC_COMPONENT_ID, VcEmulationBindings,
    VirtualClientsError, assemble_vc_key_package_upload, process_vc_key_package_upload,
};
use openmls::credentials::NewSignerBundle;
use openmls::extensions::{AppDataDictionary, AppDataDictionaryExtension, Extension, Extensions};
use openmls::key_packages::{KeyPackageBundle, VcKeyPackageBatchBuilder};
use openmls::prelude::tls_codec::{Deserialize as _, DeserializeBytes as _, Serialize as _};
use openmls::prelude::{
    BasicCredential, Capabilities, Ciphersuite, CredentialWithKey, ExtensionType, GroupId,
    KeyPackage, KeyPackageBuilder, KeyPackageIn, LeafNodeIndex, MIXED_PLAINTEXT_WIRE_FORMAT_POLICY,
    MlsGroup, MlsGroupCreateConfig, MlsGroupJoinConfig, MlsMessageBodyIn, MlsMessageIn,
    MlsMessageOut, ProcessedMessageContent, ProtocolMessage, ProtocolVersion, StagedWelcome,
};
use openmls::prelude::{GroupEpoch, LeafNode, LeafNodeParameters};
use openmls_basic_credential::SignatureKeyPair;
use openmls_rust_crypto::OpenMlsRustCrypto;
use openmls_traits::OpenMlsProvider;
use openmls_traits::crypto::OpenMlsCrypto as _;
use openmls_traits::storage::StorageProvider as _;
use openmls_traits::types::HashType;

pub const SUITE: Ciphersuite = Ciphersuite::MLS_128_DHKEMX25519_AES128GCM_SHA256_Ed25519;

pub type GroupIdOf = fn(&[u8], &str) -> Vec<u8>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refused(pub String);

fn refused<E: std::fmt::Debug>(what: &'static str) -> impl FnOnce(E) -> Refused {
    move |error| Refused(format!("{what}: {error:?}"))
}

fn no_group() -> Refused {
    Refused("this device holds no group for the place".to_owned())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub device: Vec<u8>,
    pub mls_signature_key: [u8; 32],
}

fn holds(leaf: &mls_groups::Leaf, target: &Target) -> bool {
    !leaf.rejoining
        && leaf.device == target.device
        && leaf.mls_signature_key == target.mls_signature_key
}

pub fn changes(group: &mls_groups::Group, wanted: &[Target]) -> (Vec<u32>, Vec<Vec<u8>>) {
    let removes = (group.leaves.iter().enumerate())
        .filter_map(|(index, leaf)| {
            let leaf = leaf.as_ref()?;
            let kept = wanted.iter().any(|target| holds(leaf, target));
            (!kept).then_some(index as u32)
        })
        .collect();
    let leafless = (wanted.iter())
        .filter(|target| !(group.leaves.iter().flatten()).any(|leaf| holds(leaf, target)))
        .map(|target| target.device.clone())
        .collect();
    (removes, leafless)
}

type Rows = Vec<(Vec<u8>, Vec<u8>)>;

#[derive(BorshSerialize, BorshDeserialize)]
struct Kept {
    signature_key: Vec<u8>,
    values: Rows,
    cursors: BTreeMap<String, u64>,
    pending: BTreeMap<String, Vec<u8>>,
}

#[derive(BorshSerialize, BorshDeserialize)]
struct Snapshot {
    group: Vec<u8>,
    values: Rows,
}

fn holds_part(key: &[u8], part: &[u8]) -> bool {
    key.windows(part.len()).any(|window| window == part)
}

fn heard(
    provider: &OpenMlsRustCrypto,
    group: &mut MlsGroup,
    sent: &[u8],
) -> Result<Heard, Refused> {
    let message = MlsMessageIn::tls_deserialize_exact(sent).map_err(refused("MLS message"))?;
    let protocol: ProtocolMessage = message
        .try_into_protocol_message()
        .map_err(refused("MLS message"))?;
    let processed = group
        .process_message(provider, protocol)
        .map_err(refused("MLS message"))?;
    let sender = BasicCredential::try_from(processed.credential().clone())
        .map(|credential| credential.identity().to_vec())
        .unwrap_or_default();
    match processed.into_content() {
        ProcessedMessageContent::ApplicationMessage(said) => {
            Ok(Heard::Said(said.into_bytes(), sender))
        }
        ProcessedMessageContent::StagedCommitMessage(staged) => {
            group
                .merge_staged_commit(provider, *staged)
                .map_err(refused("commit"))?;
            match group.is_active() {
                true => Ok(Heard::Moved),
                false => Ok(Heard::Removed),
            }
        }
        _ => Err(Refused("neither a message nor a commit".to_owned())),
    }
}

fn binding_of(provider: &OpenMlsRustCrypto, group: &MlsGroup) -> Option<EpochId> {
    let bindings: Result<Option<VcEmulationBindings>, _> =
        provider.storage().vc_emulation_bindings(group.group_id());
    bindings.ok()??.get(group.epoch()).cloned()
}

fn holds_state(provider: &OpenMlsRustCrypto, emulation: &EpochId) -> bool {
    let state: Result<Option<EmulationEpochState>, _> =
        provider.storage().vc_emulation_epoch_state(emulation);
    matches!(state, Ok(Some(_)))
}

pub fn share_name(emulation: &[u8]) -> Result<[u8; 32], Refused> {
    let provider = OpenMlsRustCrypto::default();
    let hashed = (provider.crypto())
        .hash(HashType::Sha2_256, emulation)
        .map_err(refused("emulation epoch name"))?;
    hashed
        .try_into()
        .map_err(|_| Refused("a SHA-256 hash is not 32 bytes".to_owned()))
}

const EMULATIONS: &str = "emulation/";
const LISTED: &str = "emulations listed";
const NAMED: &str = "group named/";

fn named_row(place: &str) -> String {
    format!("{NAMED}{place}\n")
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    let digits = text.as_bytes();
    if !digits.len().is_multiple_of(2) {
        return None;
    }
    let digit = |b: u8| (b as char).to_digit(16).map(|d| d as u8);
    (digits.chunks(2))
        .map(|pair| Some(digit(pair[0])? << 4 | digit(pair[1])?))
        .collect()
}

fn emulation_in(provider: &OpenMlsRustCrypto, key: &[u8]) -> Option<Vec<u8>> {
    (0..key.len()).find_map(|start| {
        let mut read = serde_json::Deserializer::from_slice(&key[start..]).into_iter::<EpochId>();
        let emulation = read.next()?.ok()?;
        holds_state(provider, &emulation).then(|| emulation.as_bytes().to_vec())
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Binding {
    Unbound,
    Held,
    Missing(Vec<u8>),
}

/// One epoch as a device kept it: it opens each message of the epoch, several sealed under one key too.
pub struct Past {
    provider: OpenMlsRustCrypto,
    group: MlsGroup,
    before_any_was_heard: Option<Rows>,
}

fn rows_of(provider: &OpenMlsRustCrypto) -> Result<Rows, Refused> {
    let values = (provider.storage().values.read())
        .map_err(|_| Refused("MLS storage is poisoned".to_owned()))?;
    Ok(values.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
}

fn loaded(rows: Rows, id: &GroupId) -> Result<(OpenMlsRustCrypto, MlsGroup), Refused> {
    let provider = OpenMlsRustCrypto::default();
    provider
        .storage()
        .values
        .write()
        .map_err(|_| Refused("MLS storage is poisoned".to_owned()))?
        .extend(rows);
    let group = MlsGroup::load(provider.storage(), id)
        .map_err(refused("MLS group state"))?
        .ok_or_else(no_group)?;
    Ok((provider, group))
}

impl Past {
    pub fn open(snapshot: &[u8]) -> Result<Past, Refused> {
        let snapshot = form::read(snapshot)?;
        let snapshot: Snapshot = borsh::from_slice(snapshot).map_err(refused("snapshot"))?;
        let (provider, group) = loaded(snapshot.values, &GroupId::from_slice(&snapshot.group))?;
        Ok(Past {
            provider,
            group,
            before_any_was_heard: None,
        })
    }

    pub fn epoch(&self) -> u64 {
        self.group.epoch().as_u64()
    }

    pub fn binding(&self) -> Option<Vec<u8>> {
        binding_of(&self.provider, &self.group).map(|emulation| emulation.as_bytes().to_vec())
    }

    pub fn hold_share(&mut self, emulation: &[u8], share: &[u8]) -> Result<(), Refused> {
        let state: EmulationEpochState =
            serde_json::from_slice(form::read(share)?).map_err(refused("emulation epoch share"))?;
        self.provider
            .storage()
            .write_vc_emulation_epoch_state(&EpochId::new(emulation.to_vec()), &state)
            .map_err(refused("emulation epoch share"))
    }

    pub fn hear(&mut self, sent: &[u8]) -> Result<Heard, Refused> {
        let Some(rows) = &self.before_any_was_heard else {
            self.before_any_was_heard = Some(rows_of(&self.provider)?);
            return heard(&self.provider, &mut self.group, sent);
        };
        heard(&self.provider, &mut self.group, sent).or_else(|refusal| {
            let (provider, mut group) = loaded(rows.clone(), self.group.group_id())?;
            heard(&provider, &mut group, sent).map_err(|_| refusal)
        })
    }
}

pub enum Heard {
    Said(Vec<u8>, Vec<u8>),
    Moved,
    Removed,
}

pub struct Unconfirmed {
    pub message: Vec<u8>,
    pub epoch: u64,
    pub generation: u32,
    pub generation_id: Option<Vec<u8>>,
}

pub struct AccountPackages {
    pub one_time: Vec<Vec<u8>>,
    pub last_resort: Vec<u8>,
    pub last_resort_keys: Vec<u8>,
    pub upload: Vec<u8>,
}

enum Leafing<'a> {
    Kept,
    Advertised,
    Emulated(&'a [u8], Option<[u8; 32]>),
}

pub struct Member {
    chain: Vec<u8>,
    account: u64,
    group_id: GroupIdOf,
    provider: OpenMlsRustCrypto,
    signer: SignatureKeyPair,
    cursors: BTreeMap<String, u64>,
    pending: BTreeMap<String, Vec<u8>>,
}

impl Member {
    pub fn new(chain: &[u8], account: u64, group_id: GroupIdOf) -> Result<Member, Refused> {
        let provider = OpenMlsRustCrypto::default();
        let signer =
            SignatureKeyPair::new(SUITE.signature_algorithm()).map_err(refused("signature key"))?;
        signer
            .store(provider.storage())
            .map_err(refused("signature key"))?;
        Ok(Member {
            chain: chain.to_vec(),
            account,
            group_id,
            provider,
            signer,
            cursors: BTreeMap::new(),
            pending: BTreeMap::new(),
        })
    }

    pub fn load(
        chain: &[u8],
        account: u64,
        group_id: GroupIdOf,
        bytes: &[u8],
    ) -> Result<Member, Refused> {
        let kept: Kept = borsh::from_slice(bytes).map_err(refused("kept MLS state"))?;
        let provider = OpenMlsRustCrypto::default();
        provider
            .storage()
            .values
            .write()
            .map_err(|_| Refused("MLS storage is poisoned".to_owned()))?
            .extend(kept.values);
        let signer = SignatureKeyPair::read(
            provider.storage(),
            &kept.signature_key,
            SUITE.signature_algorithm(),
        )
        .ok_or_else(|| Refused("kept MLS state holds no signature key".to_owned()))?;
        Ok(Member {
            chain: chain.to_vec(),
            account,
            group_id,
            provider,
            signer,
            cursors: kept.cursors,
            pending: kept.pending,
        })
    }

    pub fn kept(&self) -> Vec<u8> {
        let mut values: Rows = match self.provider.storage().values.read() {
            Ok(values) => values.iter().map(|(k, v)| (k.clone(), v.clone())).collect(),
            Err(_) => Vec::new(),
        };
        values.sort();
        let kept = Kept {
            signature_key: self.signer.public().to_vec(),
            values,
            cursors: self.cursors.clone(),
            pending: self.pending.clone(),
        };
        borsh::to_vec(&kept).unwrap_or_default()
    }

    pub fn signature_key(&self) -> [u8; 32] {
        let mut key = [0u8; 32];
        key.copy_from_slice(&self.signer.public()[..32]);
        key
    }

    pub fn cursor(&self, place: &str) -> u64 {
        self.cursors.get(place).copied().unwrap_or(0)
    }

    pub fn read_to(&mut self, place: &str, seq: u64) {
        self.cursors.insert(place.to_owned(), seq);
    }

    pub fn pending(&self, place: &str) -> Option<Vec<u8>> {
        self.pending.get(place).cloned()
    }

    pub fn last_resort(&self, bytes: &[u8]) -> Option<bool> {
        let package = KeyPackageIn::tls_deserialize_exact(bytes).ok()?;
        let package = package
            .validate(self.provider.crypto(), ProtocolVersion::Mls10)
            .ok()?;
        Some(package.last_resort())
    }

    fn credential(&self) -> CredentialWithKey {
        CredentialWithKey {
            credential: BasicCredential::new(mls_groups::credential(&self.chain, self.account))
                .into(),
            signature_key: self.signer.public().into(),
        }
    }

    pub fn key_package(&self, last_resort: bool) -> Result<Vec<u8>, Refused> {
        let bundle = package_builder(last_resort)?
            .build(SUITE, &self.provider, &self.signer, self.credential())
            .map_err(refused("KeyPackage"))?;
        bundle
            .key_package()
            .tls_serialize_detached()
            .map_err(refused("KeyPackage"))
    }

    fn named(&self, place: &str) -> Option<Vec<u8>> {
        let of = named_row(place);
        let (row, _) = self.cursors.range(of.clone()..).next()?;
        unhex(row.strip_prefix(&of)?)
    }

    fn group_id(&self, place: &str) -> GroupId {
        let named = self.named(place);
        GroupId::from_slice(&named.unwrap_or_else(|| (self.group_id)(&self.chain, place)))
    }

    pub fn group_of(&self, place: &str) -> Vec<u8> {
        self.group_id(place).to_vec()
    }

    pub fn is_named(&self, place: &str, group_id: &[u8]) -> bool {
        self.group_id(place).as_slice() == group_id
    }

    pub fn name_group(&mut self, place: &str, group_id: &[u8]) {
        let of = named_row(place);
        self.cursors.retain(|row, _| !row.starts_with(&of));
        self.cursors.insert(format!("{of}{}", hex(group_id)), 1);
    }

    fn group(&self, place: &str) -> Result<MlsGroup, Refused> {
        let group = MlsGroup::load(self.provider.storage(), &self.group_id(place))
            .map_err(refused("MLS group state"))?;
        group.filter(MlsGroup::is_active).ok_or_else(no_group)
    }

    pub fn epoch(&self, place: &str) -> Option<u64> {
        self.group(place).ok().map(|group| group.epoch().as_u64())
    }

    pub fn leaf(&self, place: &str) -> Option<u32> {
        self.group(place)
            .ok()
            .map(|group| group.own_leaf_index().u32())
    }

    pub fn snapshot(&self, place: &str) -> Result<Vec<u8>, Refused> {
        let group = self.group(place)?;
        let id = serde_json::to_vec(group.group_id()).map_err(refused("group id"))?;
        let own = (group.own_leaf_node())
            .map(|leaf| serde_json::to_vec(leaf.encryption_key()))
            .transpose()
            .map_err(refused("leaf key"))?;
        let values = (self.provider.storage().values.read())
            .map_err(|_| Refused("MLS storage is poisoned".to_owned()))?;
        let mut taken: Rows = (values.iter())
            .filter(|(key, _)| {
                holds_part(key, &id) || own.as_deref().is_some_and(|own| holds_part(key, own))
            })
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect();
        taken.sort();
        let snapshot = Snapshot {
            group: group.group_id().as_slice().to_vec(),
            values: taken,
        };
        borsh::to_vec(&snapshot).map_err(refused("snapshot"))
    }

    pub fn reader(&self, place: &str) -> Result<Vec<u8>, Refused> {
        let group = self.group(place)?;
        let mut nobody = Member::new(&self.chain, self.account, self.group_id)?;
        nobody.name_group(place, group.group_id().as_slice());
        nobody.found(place)?;
        let reader = Snapshot {
            group: group.group_id().as_slice().to_vec(),
            values: reader::rows(&self.provider, &nobody.provider, group.group_id())?,
        };
        borsh::to_vec(&reader).map_err(refused("reader"))
    }

    pub fn adopt(&mut self, place: &str, snapshot: &[u8]) -> Result<(), Refused> {
        let snapshot = form::read(snapshot)?;
        let snapshot: Snapshot = borsh::from_slice(snapshot).map_err(refused("snapshot"))?;
        if snapshot.group != self.group_id(place).as_slice() {
            return Err(Refused(
                "the snapshot is of another place's group".to_owned(),
            ));
        }
        self.forget(place);
        self.provider
            .storage()
            .values
            .write()
            .map_err(|_| Refused("MLS storage is poisoned".to_owned()))?
            .extend(snapshot.values);
        self.group(place).map(|_| ())
    }

    pub fn share(&self, emulation: &[u8]) -> Result<Vec<u8>, Refused> {
        let state: Option<EmulationEpochState> = self
            .provider
            .storage()
            .vc_emulation_epoch_state(&EpochId::new(emulation.to_vec()))
            .map_err(refused("emulation epoch"))?;
        let state = state
            .ok_or_else(|| Refused("this device registered no such emulation epoch".to_owned()))?;
        serde_json::to_vec(&state).map_err(refused("emulation epoch"))
    }

    pub fn emulations(&self) -> Vec<Vec<u8>> {
        let listed = self.cursors.range(EMULATIONS.to_owned()..);
        let listed = listed.take_while(|(row, _)| row.starts_with(EMULATIONS));
        (listed.filter_map(|(row, _)| unhex(&row[EMULATIONS.len()..]))).collect()
    }

    fn listed(&mut self, emulation: &[u8]) {
        self.cursors
            .insert(format!("{EMULATIONS}{}", hex(emulation)), 1);
    }

    fn list_registered_before(&mut self) -> Result<(), Refused> {
        if self.cursors.contains_key(LISTED) {
            return Ok(());
        }
        let values = (self.provider.storage().values.read())
            .map_err(|_| Refused("MLS storage is poisoned".to_owned()))?;
        let keys: Vec<Vec<u8>> = (values.iter())
            .filter(|(_, value)| serde_json::from_slice::<EmulationEpochState>(value).is_ok())
            .map(|(key, _)| key.clone())
            .collect();
        drop(values);
        for key in keys {
            if let Some(emulation) = emulation_in(&self.provider, &key) {
                self.listed(&emulation);
            }
        }
        self.cursors.insert(LISTED.to_owned(), 1);
        Ok(())
    }

    pub fn export(&self, place: &str, label: &str, len: usize) -> Result<Vec<u8>, Refused> {
        let group = self.group(place)?;
        group
            .export_secret(self.provider.crypto(), label, &[], len)
            .map_err(refused("exported secret"))
    }

    pub fn export_pending(&self, place: &str, label: &str, len: usize) -> Result<Vec<u8>, Refused> {
        let group = self.group(place)?;
        let staged = group
            .pending_commit()
            .ok_or_else(|| Refused("no commit of this device is pending".to_owned()))?;
        staged
            .export_secret(self.provider.crypto(), label, &[], len)
            .map_err(refused("exported secret"))
    }

    pub fn found(&mut self, place: &str) -> Result<(), Refused> {
        self.forget(place);
        let config = MlsGroupCreateConfig::builder()
            .ciphersuite(SUITE)
            .wire_format_policy(MIXED_PLAINTEXT_WIRE_FORMAT_POLICY)
            .use_ratchet_tree_extension(true)
            .capabilities(vc_capabilities())
            .with_leaf_node_extensions(vc_extensions()?)
            .map_err(refused("VC leaf extensions"))?
            .build();
        MlsGroup::new_with_group_id(
            &self.provider,
            &self.signer,
            &config,
            self.group_id(place),
            self.credential(),
        )
        .map_err(refused("MLS group"))?;
        self.cursors.remove(place);
        Ok(())
    }

    pub fn forget(&mut self, place: &str) {
        self.pending.remove(place);
        if let Ok(Some(mut group)) = MlsGroup::load(self.provider.storage(), &self.group_id(place))
        {
            let _ = group.delete(self.provider.storage());
        }
    }

    pub fn propose(
        &mut self,
        place: &str,
        adds: &[Vec<u8>],
        removes: &[u32],
    ) -> Result<(Vec<u8>, Option<Vec<u8>>), Refused> {
        self.commit(place, adds, removes, Leafing::Kept)
    }

    pub fn advertise(&mut self, place: &str) -> Result<(Vec<u8>, Option<Vec<u8>>), Refused> {
        self.commit(place, &[], &[], Leafing::Advertised)
    }

    pub fn propose_emulated(
        &mut self,
        place: &str,
        emulation: &[u8],
        rotate: Option<[u8; 32]>,
        adds: &[Vec<u8>],
        removes: &[u32],
    ) -> Result<(Vec<u8>, Option<Vec<u8>>), Refused> {
        self.commit(place, adds, removes, Leafing::Emulated(emulation, rotate))
    }

    fn commit(
        &mut self,
        place: &str,
        adds: &[Vec<u8>],
        removes: &[u32],
        leafing: Leafing<'_>,
    ) -> Result<(Vec<u8>, Option<Vec<u8>>), Refused> {
        let mut group = self.group(place)?;
        if group.pending_commit().is_some() {
            let _ = group.clear_pending_commit(self.provider.storage());
            self.pending.remove(place);
        }
        let signer = self.own_signer(&group)?;
        let mut packages = Vec::new();
        for bytes in adds {
            let package = KeyPackageIn::tls_deserialize_exact(bytes)
                .map_err(refused("KeyPackage"))?
                .validate(self.provider.crypto(), ProtocolVersion::Mls10)
                .map_err(refused("KeyPackage"))?;
            packages.push(package);
        }
        let builder = group
            .commit_builder()
            .propose_adds(packages)
            .propose_removals(removes.iter().map(|leaf| LeafNodeIndex::new(*leaf)));
        let rotate = match leafing {
            Leafing::Emulated(_, rotate) => rotate,
            Leafing::Kept | Leafing::Advertised => None,
        };
        let builder = match leafing {
            Leafing::Kept => builder,
            Leafing::Advertised => builder
                .leaf_node_parameters(vc_leaf()?)
                .force_self_update(true),
            Leafing::Emulated(emulation, _) => builder
                .leaf_node_parameters(vc_leaf()?)
                .vc_emulation(
                    self.provider.crypto(),
                    self.provider.storage(),
                    EpochId::new(emulation.to_vec()),
                )
                .map_err(refused("commit"))?,
        };
        let loaded = builder
            .load_psks(self.provider.storage())
            .map_err(refused("commit"))?;
        let (rand, crypto) = (self.provider.rand(), self.provider.crypto());
        let built = match rotate {
            None => loaded.build(rand, crypto, &signer, |_| true),
            Some(key) => {
                let new_signer = self.signer_of(&key)?;
                let rotated = NewSignerBundle {
                    signer: &new_signer,
                    credential_with_key: self.account_credential(&key),
                };
                loaded.build_with_new_signer(rand, crypto, &signer, rotated, |_| true)
            }
        };
        let bundle = built
            .map_err(refused("commit"))?
            .stage_commit(&self.provider)
            .map_err(refused("commit"))?;
        let (commit, welcome, _) = bundle.into_messages();
        let welcome = welcome.as_ref().map(wire).transpose()?;
        let commit = wire(&commit)?;
        self.pending.insert(place.to_owned(), commit.clone());
        Ok((commit, welcome))
    }

    pub fn settle(&mut self, place: &str, landed: bool) -> Result<(), Refused> {
        self.pending.remove(place);
        let mut group = self.group(place)?;
        match landed {
            true => group
                .merge_pending_commit(&self.provider)
                .map_err(refused("own commit")),
            false => group
                .clear_pending_commit(self.provider.storage())
                .map_err(refused("own commit")),
        }
    }

    pub fn join(&mut self, place: &str, welcome: &[u8]) -> Result<(), Refused> {
        self.forget(place);
        let message = MlsMessageIn::tls_deserialize_exact(welcome).map_err(refused("Welcome"))?;
        let MlsMessageBodyIn::Welcome(welcome) = message.extract() else {
            return Err(Refused("not a Welcome".to_owned()));
        };
        let config = MlsGroupJoinConfig::builder()
            .wire_format_policy(MIXED_PLAINTEXT_WIRE_FORMAT_POLICY)
            .use_ratchet_tree_extension(true)
            .build();
        let group = StagedWelcome::new_from_welcome(&self.provider, &config, welcome, None)
            .map_err(refused("Welcome"))?
            .into_group(&self.provider)
            .map_err(refused("Welcome"))?;
        match group.group_id() == &self.group_id(place) {
            true => Ok(()),
            false => Err(Refused(
                "the Welcome is for another place's group".to_owned(),
            )),
        }
    }

    pub fn join_added(
        &mut self,
        place: &str,
        welcome: &[u8],
        commit: &[u8],
    ) -> Result<(), Refused> {
        let reusable = self.reusable_keys(commit)?;
        let joined = self.join(place, welcome);
        self.provider
            .storage()
            .values
            .write()
            .map_err(|_| Refused("MLS storage is poisoned".to_owned()))?
            .extend(reusable);
        joined
    }

    fn reusable_keys(&self, commit: &[u8]) -> Result<Rows, Refused> {
        let commit = mls_check::commit(commit).map_err(refused("commit"))?;
        let mut reusable = Vec::new();
        for add in commit.adds {
            let package = KeyPackageIn::tls_deserialize_exact(&add.key_package_bytes)
                .map_err(refused("KeyPackage"))?
                .validate(self.provider.crypto(), ProtocolVersion::Mls10)
                .map_err(refused("KeyPackage"))?;
            if !package.last_resort() {
                continue;
            }
            let hash = package
                .hash_ref(self.provider.crypto())
                .map_err(refused("KeyPackage"))?;
            reusable.push(serde_json::to_vec(&hash).map_err(refused("KeyPackage"))?);
        }
        let values = (self.provider.storage().values.read())
            .map_err(|_| Refused("MLS storage is poisoned".to_owned()))?;
        let kept = (values.iter())
            .filter(|(key, _)| reusable.iter().any(|hash| holds_part(key, hash)))
            .map(|(key, value)| (key.clone(), value.clone()));
        Ok(kept.collect())
    }

    pub fn emulate(&mut self, devices: &str) -> Result<Vec<u8>, Refused> {
        self.list_registered_before()?;
        let mut group = self.group(devices)?;
        let epoch = group
            .register_vc_emulation_epoch(self.provider.crypto(), self.provider.storage())
            .map_err(refused("emulation epoch"))?;
        let emulation = epoch.as_bytes().to_vec();
        self.listed(&emulation);
        Ok(emulation)
    }

    pub fn account_key(&self) -> Result<([u8; 32], Vec<u8>), Refused> {
        let signer =
            SignatureKeyPair::new(SUITE.signature_algorithm()).map_err(refused("account key"))?;
        let held = serde_json::to_vec(&signer).map_err(refused("account key"))?;
        Ok((key_of(signer.public())?, held))
    }

    pub fn hold_account_key(&mut self, held: &[u8]) -> Result<[u8; 32], Refused> {
        let signer: SignatureKeyPair =
            serde_json::from_slice(form::read(held)?).map_err(refused("account key"))?;
        signer
            .store(self.provider.storage())
            .map_err(refused("account key"))?;
        key_of(signer.public())
    }

    fn signer_of(&self, key: &[u8]) -> Result<SignatureKeyPair, Refused> {
        SignatureKeyPair::read(self.provider.storage(), key, SUITE.signature_algorithm())
            .ok_or_else(|| Refused("this device holds no signing key for the leaf".to_owned()))
    }

    fn own_signer(&self, group: &MlsGroup) -> Result<SignatureKeyPair, Refused> {
        let leaf = group.own_leaf_node().ok_or_else(no_group)?;
        self.signer_of(leaf.signature_key().as_slice())
    }

    fn account_credential(&self, key: &[u8; 32]) -> CredentialWithKey {
        CredentialWithKey {
            credential: BasicCredential::new(mls_groups::credential(&self.chain, self.account))
                .into(),
            signature_key: key.to_vec().into(),
        }
    }

    pub fn account_key_packages(
        &mut self,
        key: &[u8; 32],
        emulation: &[u8],
        count: usize,
    ) -> Result<(Vec<Vec<u8>>, Vec<u8>), Refused> {
        let (bundles, upload) = self.account_batch(key, emulation, &vec![false; count])?;
        Ok((packages_of(&bundles)?, upload))
    }

    pub fn account_packages(
        &mut self,
        key: &[u8; 32],
        emulation: &[u8],
        count: usize,
    ) -> Result<AccountPackages, Refused> {
        let mut reusable = vec![false; count];
        reusable.push(true);
        let (mut bundles, upload) = self.account_batch(key, emulation, &reusable)?;
        let last_resort =
            (bundles.pop()).ok_or_else(|| Refused("a batch holds no KeyPackage".to_owned()))?;
        Ok(AccountPackages {
            one_time: packages_of(&bundles)?,
            last_resort: package_of(&last_resort)?,
            last_resort_keys: serde_json::to_vec(&last_resort).map_err(refused("KeyPackage"))?,
            upload,
        })
    }

    pub fn hold_package(&mut self, keys: &[u8]) -> Result<(), Refused> {
        let bundle: KeyPackageBundle =
            serde_json::from_slice(form::read(keys)?).map_err(refused("KeyPackage"))?;
        let hash = bundle
            .key_package()
            .hash_ref(self.provider.crypto())
            .map_err(refused("KeyPackage"))?;
        self.provider
            .storage()
            .write_key_package(&hash, &bundle)
            .map_err(refused("KeyPackage"))
    }

    fn account_batch(
        &mut self,
        key: &[u8; 32],
        emulation: &[u8],
        reusable: &[bool],
    ) -> Result<(Vec<KeyPackageBundle>, Vec<u8>), Refused> {
        let signer = self.signer_of(key)?;
        let epoch = EpochId::new(emulation.to_vec());
        let mut batch =
            VcKeyPackageBatchBuilder::with_capacity(&self.provider, epoch.clone(), reusable.len())
                .map_err(refused("account KeyPackages"))?;
        for last_resort in reusable {
            batch
                .add_key_package(
                    package_builder(*last_resort)?,
                    SUITE,
                    self.provider.crypto(),
                    &signer,
                    self.account_credential(key),
                )
                .map_err(refused("account KeyPackages"))?;
        }
        let batch = batch
            .finalize(&self.provider)
            .map_err(refused("account KeyPackages"))?;
        let (bundles, infos) = batch.key_packages.into_iter().unzip();
        let upload =
            assemble_vc_key_package_upload(self.provider.storage(), epoch, batch.generation, infos)
                .map_err(refused("KeyPackage upload"))?;
        let upload = upload
            .tls_serialize_detached()
            .map_err(refused("KeyPackage upload"))?;
        Ok((bundles, upload))
    }

    pub fn shared(&self, place: &str) -> bool {
        let device = self.signer.public();
        self.group(place).ok().is_some_and(|group| {
            (group.own_leaf_node()).is_some_and(|leaf| leaf.signature_key().as_slice() != device)
        })
    }

    pub fn binding(&self, place: &str) -> Option<Binding> {
        let group = self.group(place).ok()?;
        let Some(emulation) = binding_of(&self.provider, &group) else {
            return Some(Binding::Unbound);
        };
        match holds_state(&self.provider, &emulation) {
            true => Some(Binding::Held),
            false => Some(Binding::Missing(emulation.as_bytes().to_vec())),
        }
    }

    pub fn bound(&self, place: &str) -> bool {
        self.binding(place) == Some(Binding::Held)
    }

    pub fn advertises(&self, place: &str) -> bool {
        (self.group(place).ok()).is_some_and(|group| group.own_leaf_node().is_some_and(lists_vc))
    }

    pub fn all_vc(&self, place: &str) -> bool {
        self.group(place).ok().is_some_and(|group| {
            let leaves = group.public_group();
            (group.members()).all(|member| leaves.leaf(member.index).is_some_and(lists_vc))
        })
    }

    pub fn say_unconfirmed(&mut self, place: &str, plain: &[u8]) -> Result<Unconfirmed, Refused> {
        let mut group = self.group(place)?;
        let signer = self.own_signer(&group)?;
        let sent = group
            .create_unconfirmed_message(&self.provider, &signer, plain)
            .map_err(refused("message"))?;
        Ok(Unconfirmed {
            message: wire(&sent.message)?,
            epoch: sent.epoch.as_u64(),
            generation: sent.generation,
            generation_id: sent.generation_id.map(|id| id.as_slice().to_vec()),
        })
    }

    pub fn confirm(&mut self, place: &str, epoch: u64, generation: u32) -> Result<(), Refused> {
        let mut group = self.group(place)?;
        group
            .confirm_application_message(
                self.provider.storage(),
                GroupEpoch::from(epoch),
                generation,
            )
            .map_err(refused("message"))
    }

    pub fn holds_key(&self, key: &[u8; 32]) -> bool {
        self.signer_of(key).is_ok()
    }

    pub fn retain(&mut self, devices: &str, upload: &[u8]) -> Result<(), Refused> {
        let upload = KeyPackageUpload::tls_deserialize_exact_bytes(form::read(upload)?)
            .map_err(refused("KeyPackage upload"))?;
        if self.leaf(devices) == Some(upload.leaf_index.u32()) {
            return Ok(());
        }
        match process_vc_key_package_upload(&self.provider, &upload) {
            Err(VirtualClientsError::MissingEmulationEpochState) => Ok(()),
            processed => processed.map_err(refused("KeyPackage upload")),
        }
    }

    pub fn hear(&mut self, place: &str, sent: &[u8]) -> Result<Heard, Refused> {
        let mut group = self.group(place)?;
        let heard = heard(&self.provider, &mut group, sent)?;
        if let Heard::Removed = heard {
            let _ = group.delete(self.provider.storage());
            self.cursors.remove(place);
        }
        Ok(heard)
    }

    pub fn say(&mut self, place: &str, plain: &[u8]) -> Result<Vec<u8>, Refused> {
        let mut group = self.group(place)?;
        let signer = self.own_signer(&group)?;
        let sent = group
            .create_unconfirmed_message(&self.provider, &signer, plain)
            .map_err(refused("message"))?;
        group
            .confirm_application_message(self.provider.storage(), sent.epoch, sent.generation)
            .map_err(refused("message"))?;
        wire(&sent.message)
    }
}

fn key_of(public: &[u8]) -> Result<[u8; 32], Refused> {
    public
        .try_into()
        .map_err(|_| Refused("an Ed25519 key is 32 bytes".to_owned()))
}

fn lists_vc(leaf: &LeafNode) -> bool {
    let Some(dictionary) = leaf.extensions().app_data_dictionary() else {
        return false;
    };
    let listed = dictionary
        .dictionary()
        .get(&ComponentId::from(ComponentType::AppComponents));
    listed.is_some_and(|listed| {
        Vec::<u16>::tls_deserialize_exact(listed).is_ok_and(|ids| ids.contains(&VC_COMPONENT_ID))
    })
}

fn vc_capabilities() -> Capabilities {
    Capabilities::builder()
        .extensions(vec![
            ExtensionType::LastResort,
            ExtensionType::AppDataDictionary,
        ])
        .build()
}

fn vc_extensions() -> Result<Extensions<LeafNode>, Refused> {
    let components = vec![VC_COMPONENT_ID]
        .tls_serialize_detached()
        .map_err(refused("VC components"))?;
    let mut dictionary = AppDataDictionary::new();
    dictionary.insert(ComponentId::from(ComponentType::AppComponents), components);
    let extension = Extension::AppDataDictionary(AppDataDictionaryExtension::new(dictionary));
    Extensions::from_vec(vec![extension]).map_err(refused("VC leaf extensions"))
}

fn package_of(bundle: &KeyPackageBundle) -> Result<Vec<u8>, Refused> {
    bundle
        .key_package()
        .tls_serialize_detached()
        .map_err(refused("KeyPackage"))
}

fn packages_of(bundles: &[KeyPackageBundle]) -> Result<Vec<Vec<u8>>, Refused> {
    bundles.iter().map(package_of).collect()
}

fn package_builder(last_resort: bool) -> Result<KeyPackageBuilder, Refused> {
    let builder = KeyPackage::builder()
        .leaf_node_capabilities(vc_capabilities())
        .leaf_node_extensions(vc_extensions()?);
    Ok(match last_resort {
        true => builder.mark_as_last_resort(),
        false => builder,
    })
}

fn vc_leaf() -> Result<LeafNodeParameters, Refused> {
    Ok(LeafNodeParameters::builder()
        .with_capabilities(vc_capabilities())
        .with_extensions(vc_extensions()?)
        .build())
}

fn wire(message: &MlsMessageOut) -> Result<Vec<u8>, Refused> {
    message
        .tls_serialize_detached()
        .map_err(refused("MLS message"))
}

#[cfg(test)]
mod tests;
