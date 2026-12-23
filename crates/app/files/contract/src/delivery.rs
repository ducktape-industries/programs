//! Folder key delivery, distinct from the signature used to register a device.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use crate::AccountNumber;

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Admission {
    pub signer: Vec<u8>,
    pub generation: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Holder {
    pub device: Admission,
    pub acts: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kem {
    MlKem768,
    MlKem1024,
}

impl Kem {
    pub const fn key_length(self) -> usize {
        match self {
            Self::MlKem768 => 1184,
            Self::MlKem1024 => 1568,
        }
    }

    pub const fn ciphertext_length(self) -> usize {
        match self {
            Self::MlKem768 => 1088,
            Self::MlKem1024 => 1568,
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::MlKem768 => "ML-KEM-768",
            Self::MlKem1024 => "ML-KEM-1024",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Recipient {
    pub kind: String,
    pub public_key: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Request {
    pub account: AccountNumber,
    pub folder: String,
    pub epoch: u64,
    pub device: Admission,
    pub recipient: Recipient,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Envelope {
    pub encapsulation: Vec<u8>,
    pub wrapped: Vec<u8>,
}

impl Recipient {
    pub fn kem(&self) -> Option<Kem> {
        [Kem::MlKem768, Kem::MlKem1024]
            .into_iter()
            .find(|kem| kem.name() == self.kind)
    }
}

impl Request {
    pub fn context(&self, network: &[u8]) -> Vec<u8> {
        abi::encode(&("files/folder-key", network, self))
    }
}

pub const REKEY: &[u8] = b"files/personal/rekey";

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Personal {
    pub account: AccountNumber,
    pub epoch: u64,
    pub verifier: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct State {
    pub folder: String,
    pub personal: Personal,
    pub rotation_needed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Grant {
    pub request: Request,
    pub envelope: Envelope,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Rotation {
    pub verifier: Vec<u8>,
    pub chain: Vec<u8>,
    pub proof: Vec<u8>,
    pub next_proof: Vec<u8>,
}

impl Rotation {
    pub fn statement(
        &self,
        network: &[u8],
        folder: &str,
        previous: &Personal,
        device: &Admission,
    ) -> Vec<u8> {
        abi::encode(&(
            network,
            folder,
            previous,
            device,
            &self.verifier,
            &self.chain,
        ))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct FolderKey {
    pub verifier: Vec<u8>,
    pub proof: Vec<u8>,
}

impl FolderKey {
    pub fn statement(
        &self,
        network: &[u8],
        folder: &str,
        account: AccountNumber,
        device: &Admission,
    ) -> Vec<u8> {
        abi::encode(&(network, folder, account, device, &self.verifier))
    }
}
