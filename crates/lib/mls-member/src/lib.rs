//! A device's MLS member over openmls, for a view whose program keeps MLS groups (mls-groups): its
//! signature key, its KeyPackages' private keys and each group it holds in one storage, which the
//! view keeps sealed on the device (`kept`) after each step, its randomness from host.random.
pub mod kept;
pub mod random;

use std::collections::BTreeMap;
use std::time::{Duration, UNIX_EPOCH};

use borsh::{BorshDeserialize, BorshSerialize};
use openmls::prelude::tls_codec::{Deserialize as _, Serialize as _};
use openmls::prelude::{
    BasicCredential, Capabilities, Ciphersuite, CredentialWithKey, ExtensionType, GroupId,
    KeyPackage, KeyPackageIn, LeafNodeIndex, MIXED_PLAINTEXT_WIRE_FORMAT_POLICY, MlsGroup,
    MlsGroupCreateConfig, MlsGroupJoinConfig, MlsMessageBodyIn, MlsMessageIn, MlsMessageOut,
    ProcessedMessageContent, ProtocolMessage, ProtocolVersion, StagedWelcome,
};
use openmls_basic_credential::SignatureKeyPair;
use openmls_rust_crypto::OpenMlsRustCrypto;
use openmls_traits::OpenMlsProvider;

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

#[derive(BorshSerialize, BorshDeserialize)]
struct Kept {
    signature_key: Vec<u8>,
    values: Vec<(Vec<u8>, Vec<u8>)>,
    cursors: BTreeMap<String, u64>,
    pending: BTreeMap<String, Vec<u8>>,
}

#[derive(BorshSerialize, BorshDeserialize)]
struct Snapshot {
    group: Vec<u8>,
    values: Vec<(Vec<u8>, Vec<u8>)>,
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

pub struct Past {
    provider: OpenMlsRustCrypto,
    group: MlsGroup,
}

impl Past {
    pub fn open(snapshot: &[u8]) -> Result<Past, Refused> {
        let snapshot: Snapshot = borsh::from_slice(snapshot).map_err(refused("snapshot"))?;
        let provider = OpenMlsRustCrypto::default();
        provider
            .storage()
            .values
            .write()
            .map_err(|_| Refused("MLS storage is poisoned".to_owned()))?
            .extend(snapshot.values);
        let group = MlsGroup::load(provider.storage(), &GroupId::from_slice(&snapshot.group))
            .map_err(refused("MLS group state"))?
            .ok_or_else(no_group)?;
        Ok(Past { provider, group })
    }

    pub fn epoch(&self) -> u64 {
        self.group.epoch().as_u64()
    }

    pub fn hear(&mut self, sent: &[u8]) -> Result<Heard, Refused> {
        heard(&self.provider, &mut self.group, sent)
    }
}

pub enum Heard {
    Said(Vec<u8>, Vec<u8>),
    Moved,
    Removed,
}

pub fn set_time(ms: u64) {
    openmls::clock::set_now(UNIX_EPOCH + Duration::from_millis(ms));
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
        let mut values: Vec<(Vec<u8>, Vec<u8>)> = match self.provider.storage().values.read() {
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
        let capabilities = Capabilities::builder()
            .extensions(vec![ExtensionType::LastResort])
            .build();
        let builder = KeyPackage::builder().leaf_node_capabilities(capabilities);
        let builder = match last_resort {
            true => builder.mark_as_last_resort(),
            false => builder,
        };
        let bundle = builder
            .build(SUITE, &self.provider, &self.signer, self.credential())
            .map_err(refused("KeyPackage"))?;
        bundle
            .key_package()
            .tls_serialize_detached()
            .map_err(refused("KeyPackage"))
    }

    fn group_id(&self, place: &str) -> GroupId {
        GroupId::from_slice(&(self.group_id)(&self.chain, place))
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
        let mut taken: Vec<(Vec<u8>, Vec<u8>)> = (values.iter())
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
        let mut group = self.group(place)?;
        let _ = group.clear_pending_commit(self.provider.storage());
        let mut packages = Vec::new();
        for bytes in adds {
            let package = KeyPackageIn::tls_deserialize_exact(bytes)
                .map_err(refused("KeyPackage"))?
                .validate(self.provider.crypto(), ProtocolVersion::Mls10)
                .map_err(refused("KeyPackage"))?;
            packages.push(package);
        }
        let bundle = group
            .commit_builder()
            .propose_adds(packages)
            .propose_removals(removes.iter().map(|leaf| LeafNodeIndex::new(*leaf)))
            .load_psks(self.provider.storage())
            .map_err(refused("commit"))?
            .build(
                self.provider.rand(),
                self.provider.crypto(),
                &self.signer,
                |_| true,
            )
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
        let sent = group
            .create_unconfirmed_message(&self.provider, &self.signer, plain)
            .map_err(refused("message"))?;
        group
            .confirm_application_message(self.provider.storage(), sent.epoch, sent.generation)
            .map_err(refused("message"))?;
        wire(&sent.message)
    }
}

fn wire(message: &MlsMessageOut) -> Result<Vec<u8>, Refused> {
    message
        .tls_serialize_detached()
        .map_err(refused("MLS message"))
}

#[cfg(test)]
mod tests;
