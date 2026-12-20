//! Test devices for programs that keep MLS groups: an identity registry answering Device, Devices,
//! Departures and AccountLeaves, and an openmls handset per device that publishes, commits, joins,
//! opens its group's door, enters through one and speaks.
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use openmls::prelude::tls_codec::{Deserialize as _, Serialize as _};
use openmls::prelude::{
    Ciphersuite, CredentialWithKey, GroupId, KeyPackage, LeafNodeIndex,
    MIXED_PLAINTEXT_WIRE_FORMAT_POLICY, MlsGroup, MlsGroupCreateConfig, MlsGroupJoinConfig,
    MlsMessageBodyIn, MlsMessageIn, MlsMessageOut, ProcessedMessageContent, ProtocolMessage,
    StagedWelcome,
};
use openmls_basic_credential::SignatureKeyPair;
use openmls_rust_crypto::OpenMlsRustCrypto;
use store::PageResponse;

pub use openmls::prelude::{BasicCredential, KeyPackage as MlsKeyPackage};
pub use openmls_traits::OpenMlsProvider;

pub const SUITE: Ciphersuite = Ciphersuite::MLS_128_DHKEMX25519_AES128GCM_SHA256_Ed25519;

#[derive(Default)]
pub struct Registry {
    pub devices: BTreeMap<Vec<u8>, ::identity::Device>,
    pub removed: Vec<::identity::Removed>,
    pub groups: BTreeMap<(::program::ProgramId, u64), DeviceGroup>,
}

pub struct DeviceGroup {
    pub generation: u64,
    pub epoch: u64,
    pub behind: bool,
    pub mls_signature_key: Option<[u8; 32]>,
    pub devices: Vec<Vec<u8>>,
}

pub type Shared = Rc<RefCell<Registry>>;

impl Registry {
    pub fn remove(&mut self, key: &[u8]) {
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

pub fn identity_answer(registry: &Registry, request: &[u8]) -> Option<Vec<u8>> {
    let reply = match abi::decode::<::identity::Query>(request).ok()? {
        ::identity::Query::Device { key } => {
            ::identity::Reply::Device(registry.devices.get(&key).cloned())
        }
        ::identity::Query::Devices { account, .. } => {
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
        ::identity::Query::Departures { accounts } => {
            let departed = |account: &u64| {
                let gone = (registry.removed.iter()).filter(|removed| removed.account == *account);
                gone.count() as u64
            };
            ::identity::Reply::Departures(accounts.iter().map(departed).collect())
        }
        ::identity::Query::AccountLeaves {
            program,
            accounts,
            device,
        } => {
            let leaf = |account: &u64| {
                let kept = registry.groups.get(&(program.clone(), *account))?;
                Some(::identity::AccountLeaf {
                    generation: kept.generation,
                    epoch: kept.epoch,
                    behind: kept.behind,
                    mls_signature_key: kept.mls_signature_key,
                    acts: kept.devices.contains(&device),
                })
            };
            ::identity::Reply::AccountLeaves(accounts.iter().map(leaf).collect())
        }
        _ => return None,
    };
    Some(abi::encode(&reply))
}

pub struct Handset {
    pub key: Vec<u8>,
    pub provider: OpenMlsRustCrypto,
    pub signer: SignatureKeyPair,
    pub credential: CredentialWithKey,
    pub group: Option<MlsGroup>,
    group_id: fn(&str) -> Vec<u8>,
}

pub fn handset(
    registry: &Shared,
    program: &str,
    chain_id: &[u8],
    group_id: fn(&str) -> Vec<u8>,
    account: u64,
    key: Vec<u8>,
) -> Handset {
    let provider = OpenMlsRustCrypto::default();
    let signer = SignatureKeyPair::new(SUITE.signature_algorithm()).unwrap();
    signer.store(provider.storage()).unwrap();
    let credential = CredentialWithKey {
        credential: BasicCredential::new(crate::credential(chain_id, account)).into(),
        signature_key: signer.public().into(),
    };
    let mls_signature_key: [u8; 32] = signer.public().try_into().unwrap();
    let entry = ::identity::DeviceEntry {
        program: program.into(),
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
        group_id,
    }
}

pub fn wire(message: &MlsMessageOut) -> Vec<u8> {
    message.tls_serialize_detached().unwrap()
}

pub fn bytes(package: &KeyPackage) -> Vec<u8> {
    package.tls_serialize_detached().unwrap()
}

impl Handset {
    pub fn key_package(&self) -> KeyPackage {
        KeyPackage::builder()
            .build(SUITE, &self.provider, &self.signer, self.credential.clone())
            .unwrap()
            .key_package()
            .clone()
    }

    pub fn found(&mut self, place: &str) {
        let config = MlsGroupCreateConfig::builder()
            .ciphersuite(SUITE)
            .wire_format_policy(MIXED_PLAINTEXT_WIRE_FORMAT_POLICY)
            .use_ratchet_tree_extension(true)
            .build();
        let id = GroupId::from_slice(&(self.group_id)(place));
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

    fn commit(
        &mut self,
        leaves: &[u32],
        packages: Vec<KeyPackage>,
        update: bool,
    ) -> (Vec<u8>, Option<Vec<u8>>) {
        let (provider, signer) = (&self.provider, &self.signer);
        let group = self.group.as_mut().expect("in a group");
        let bundle = group
            .commit_builder()
            .propose_adds(packages)
            .propose_removals(leaves.iter().map(|leaf| LeafNodeIndex::new(*leaf)))
            .force_self_update(update)
            .load_psks(provider.storage())
            .unwrap()
            .build(provider.rand(), provider.crypto(), signer, |_| true)
            .unwrap()
            .stage_commit(provider)
            .unwrap();
        let (commit, welcome, _) = bundle.into_messages();
        (wire(&commit), welcome.as_ref().map(wire))
    }

    pub fn add(&mut self, packages: &[KeyPackage]) -> (Vec<u8>, Vec<u8>) {
        self.replace(&[], packages.to_vec())
    }

    pub fn remove(&mut self, leaves: &[u32]) -> Vec<u8> {
        self.commit(leaves, vec![], false).0
    }

    pub fn replace(&mut self, leaves: &[u32], packages: Vec<KeyPackage>) -> (Vec<u8>, Vec<u8>) {
        let (commit, welcome) = self.commit(leaves, packages, false);
        (commit, welcome.expect("an add carries a welcome"))
    }

    pub fn update(&mut self) -> Vec<u8> {
        self.commit(&[], vec![], true).0
    }

    pub fn merge(&mut self) {
        let provider = &self.provider;
        self.group
            .as_mut()
            .unwrap()
            .merge_pending_commit(provider)
            .unwrap();
    }

    pub fn clear(&mut self) {
        let storage = self.provider.storage();
        self.group
            .as_mut()
            .unwrap()
            .clear_pending_commit(storage)
            .unwrap();
    }

    pub fn say(&mut self, text: &str) -> Vec<u8> {
        let (provider, signer) = (&self.provider, &self.signer);
        let group = self.group.as_mut().expect("in a group");
        let sent = group
            .create_unconfirmed_message(provider, signer, text.as_bytes())
            .unwrap();
        group
            .confirm_application_message(provider.storage(), sent.epoch, sent.generation)
            .unwrap();
        wire(&sent.message)
    }

    pub fn export(&self, label: &str) -> Vec<u8> {
        let group = self.group.as_ref().expect("in a group");
        group
            .export_secret(self.provider.crypto(), label, &[], 32)
            .unwrap()
    }

    pub fn join(&mut self, welcome: &[u8]) {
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

    pub fn door(&self) -> Vec<u8> {
        let group = self.group.as_ref().expect("in a group");
        let info = group
            .export_group_info(self.provider.crypto(), &self.signer, true)
            .unwrap();
        wire(&info)
    }

    pub fn enter(&mut self, door: &[u8], removing: Option<u32>) -> Vec<u8> {
        if let Some(mut old) = self.group.take() {
            old.delete(self.provider.storage()).unwrap();
        }
        let message = MlsMessageIn::tls_deserialize_exact(door).unwrap();
        let MlsMessageBodyIn::GroupInfo(info) = message.extract() else {
            panic!("not a GroupInfo");
        };
        let config = MlsGroupJoinConfig::builder()
            .wire_format_policy(MIXED_PLAINTEXT_WIRE_FORMAT_POLICY)
            .use_ratchet_tree_extension(true)
            .build();
        let (provider, signer) = (&self.provider, &self.signer);
        let (group, bundle) = MlsGroup::external_commit_builder()
            .with_config(config)
            .removing(removing.map(LeafNodeIndex::new))
            .build_group(provider, info, self.credential.clone())
            .unwrap()
            .load_psks(provider.storage())
            .unwrap()
            .build(provider.rand(), provider.crypto(), signer, |_| true)
            .unwrap()
            .finalize(provider)
            .unwrap();
        let (commit, _, _) = bundle.into_contents();
        self.group = Some(group);
        wire(&commit)
    }

    pub fn hear(&mut self, sent: &[u8]) -> Result<Option<Vec<u8>>, String> {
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
