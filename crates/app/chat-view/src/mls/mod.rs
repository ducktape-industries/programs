//! This device's MLS member over openmls: its signature key, its KeyPackages' private keys and every
//! sealed room's group in one storage, which the view keeps sealed on the device after each step.
pub(crate) mod kept;
pub(crate) mod random;

use std::collections::BTreeMap;
use std::time::{Duration, UNIX_EPOCH};

use borsh::{BorshDeserialize, BorshSerialize};
use openmls::prelude::tls_codec::{Deserialize as _, Serialize as _};
use openmls::prelude::{
    BasicCredential, Capabilities, Ciphersuite, CredentialWithKey, ExtensionType, GroupId, KeyPackage, KeyPackageIn,
    LeafNodeIndex, MIXED_PLAINTEXT_WIRE_FORMAT_POLICY, MlsGroup, MlsGroupCreateConfig,
    MlsGroupJoinConfig, MlsMessageBodyIn, MlsMessageIn, MlsMessageOut, ProcessedMessageContent,
    ProtocolMessage, ProtocolVersion, StagedWelcome,
};
use openmls_basic_credential::SignatureKeyPair;
use openmls_rust_crypto::OpenMlsRustCrypto;
use openmls_traits::OpenMlsProvider;

pub(crate) const SUITE: Ciphersuite = Ciphersuite::MLS_128_DHKEMX25519_AES128GCM_SHA256_Ed25519;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Refused(pub(crate) String);

fn refused<E: std::fmt::Debug>(what: &'static str) -> impl FnOnce(E) -> Refused {
    move |error| Refused(format!("{what}: {error:?}"))
}

fn no_group() -> Refused {
    Refused("this device holds no group for the room".to_owned())
}

#[derive(BorshSerialize, BorshDeserialize)]
struct Kept {
    signature_key: Vec<u8>,
    values: Vec<(Vec<u8>, Vec<u8>)>,
    cursors: BTreeMap<String, u64>,
    pending: BTreeMap<String, Vec<u8>>,
}

pub(crate) enum Heard {
    Said(Vec<u8>, Vec<u8>),
    Moved,
    Removed,
}

pub(crate) fn set_time(ms: u64) {
    openmls::clock::set_now(UNIX_EPOCH + Duration::from_millis(ms));
}

pub(crate) struct Member {
    chain: Vec<u8>,
    account: u64,
    provider: OpenMlsRustCrypto,
    signer: SignatureKeyPair,
    cursors: BTreeMap<String, u64>,
    pending: BTreeMap<String, Vec<u8>>,
}

impl Member {
    pub(crate) fn new(chain: &[u8], account: u64) -> Result<Member, Refused> {
        let provider = OpenMlsRustCrypto::default();
        let signer =
            SignatureKeyPair::new(SUITE.signature_algorithm()).map_err(refused("signature key"))?;
        signer
            .store(provider.storage())
            .map_err(refused("signature key"))?;
        Ok(Member {
            chain: chain.to_vec(),
            account,
            provider,
            signer,
            cursors: BTreeMap::new(),
            pending: BTreeMap::new(),
        })
    }

    pub(crate) fn load(chain: &[u8], account: u64, bytes: &[u8]) -> Result<Member, Refused> {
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
            provider,
            signer,
            cursors: kept.cursors,
            pending: kept.pending,
        })
    }

    pub(crate) fn kept(&self) -> Vec<u8> {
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

    pub(crate) fn signature_key(&self) -> [u8; 32] {
        let mut key = [0u8; 32];
        key.copy_from_slice(&self.signer.public()[..32]);
        key
    }

    pub(crate) fn cursor(&self, channel: &str) -> u64 {
        self.cursors.get(channel).copied().unwrap_or(0)
    }

    pub(crate) fn read_to(&mut self, channel: &str, seq: u64) {
        self.cursors.insert(channel.to_owned(), seq);
    }

    pub(crate) fn pending(&self, channel: &str) -> Option<Vec<u8>> {
        self.pending.get(channel).cloned()
    }

    pub(crate) fn last_resort(&self, bytes: &[u8]) -> Option<bool> {
        let package = KeyPackageIn::tls_deserialize_exact(bytes).ok()?;
        let package = package
            .validate(self.provider.crypto(), ProtocolVersion::Mls10)
            .ok()?;
        Some(package.last_resort())
    }

    fn credential(&self) -> CredentialWithKey {
        CredentialWithKey {
            credential: BasicCredential::new(chat::credential(&self.chain, self.account)).into(),
            signature_key: self.signer.public().into(),
        }
    }

    pub(crate) fn key_package(&self, last_resort: bool) -> Result<Vec<u8>, Refused> {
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

    fn group_id(&self, channel: &str) -> GroupId {
        GroupId::from_slice(&chat::group_id(&self.chain, channel))
    }

    fn group(&self, channel: &str) -> Result<MlsGroup, Refused> {
        let group = MlsGroup::load(self.provider.storage(), &self.group_id(channel))
            .map_err(refused("MLS group state"))?;
        group.filter(MlsGroup::is_active).ok_or_else(no_group)
    }

    pub(crate) fn epoch(&self, channel: &str) -> Option<u64> {
        self.group(channel).ok().map(|group| group.epoch().as_u64())
    }

    pub(crate) fn leaf(&self, channel: &str) -> Option<u32> {
        self.group(channel).ok().map(|group| group.own_leaf_index().u32())
    }

    pub(crate) fn found(&mut self, channel: &str) -> Result<(), Refused> {
        self.forget(channel);
        let config = MlsGroupCreateConfig::builder()
            .ciphersuite(SUITE)
            .wire_format_policy(MIXED_PLAINTEXT_WIRE_FORMAT_POLICY)
            .use_ratchet_tree_extension(true)
            .build();
        MlsGroup::new_with_group_id(
            &self.provider,
            &self.signer,
            &config,
            self.group_id(channel),
            self.credential(),
        )
        .map_err(refused("MLS group"))?;
        self.cursors.remove(channel);
        Ok(())
    }

    pub(crate) fn forget(&mut self, channel: &str) {
        self.pending.remove(channel);
        if let Ok(Some(mut group)) = MlsGroup::load(self.provider.storage(), &self.group_id(channel))
        {
            let _ = group.delete(self.provider.storage());
        }
    }

    pub(crate) fn propose(
        &mut self,
        channel: &str,
        adds: &[Vec<u8>],
        removes: &[u32],
    ) -> Result<(Vec<u8>, Option<Vec<u8>>), Refused> {
        let mut group = self.group(channel)?;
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
        self.pending.insert(channel.to_owned(), commit.clone());
        Ok((commit, welcome))
    }

    pub(crate) fn settle(&mut self, channel: &str, landed: bool) -> Result<(), Refused> {
        self.pending.remove(channel);
        let mut group = self.group(channel)?;
        match landed {
            true => group
                .merge_pending_commit(&self.provider)
                .map_err(refused("own commit")),
            false => group
                .clear_pending_commit(self.provider.storage())
                .map_err(refused("own commit")),
        }
    }

    pub(crate) fn join(&mut self, channel: &str, welcome: &[u8]) -> Result<(), Refused> {
        self.forget(channel);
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
        match group.group_id() == &self.group_id(channel) {
            true => Ok(()),
            false => Err(Refused("the Welcome is for another room's group".to_owned())),
        }
    }

    pub(crate) fn hear(&mut self, channel: &str, sent: &[u8]) -> Result<Heard, Refused> {
        let mut group = self.group(channel)?;
        let message = MlsMessageIn::tls_deserialize_exact(sent).map_err(refused("MLS message"))?;
        let protocol: ProtocolMessage = message
            .try_into_protocol_message()
            .map_err(refused("MLS message"))?;
        let processed = group
            .process_message(&self.provider, protocol)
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
                    .merge_staged_commit(&self.provider, *staged)
                    .map_err(refused("commit"))?;
                match group.is_active() {
                    true => Ok(Heard::Moved),
                    false => {
                        let _ = group.delete(self.provider.storage());
                        self.cursors.remove(channel);
                        Ok(Heard::Removed)
                    }
                }
            }
            _ => Err(Refused("neither a post nor a commit".to_owned())),
        }
    }

    pub(crate) fn say(&mut self, channel: &str, plain: &[u8]) -> Result<Vec<u8>, Refused> {
        let mut group = self.group(channel)?;
        let message = group
            .create_message(&self.provider, &self.signer, plain)
            .map_err(refused("post"))?;
        wire(&message)
    }
}

fn wire(message: &MlsMessageOut) -> Result<Vec<u8>, Refused> {
    message.tls_serialize_detached().map_err(refused("MLS message"))
}

#[cfg(test)]
mod tests;
