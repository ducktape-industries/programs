//! The file an exit publishes in its owner's files: its keys, certificate and resolver in clear,
//! and to each admitted phone, sealed to a key only that phone derives, where to dial it.
use serde::{Deserialize, Serialize};

use crate::KEY;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Public {
    pub name: String,
    pub group: u64,
    pub region: String,
    pub server_name: String,
    pub dns: String,
    pub reality_public: String,
    pub exit_public: String,
    pub certificate: Vec<String>,
    pub phones: Vec<Phone>,
}

/// One admitted phone: its account, its device key in hex, and its reach sealed for it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Phone {
    #[serde(skip)]
    pub sealed_to: [u8; KEY],
    pub account: u64,
    pub device: String,
    pub sealed: String,
}

/// Where a phone dials the exit: what only the admitted phones read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reach {
    pub address: String,
    pub tcp: Option<u16>,
    pub udp: Option<u16>,
}

impl Public {
    pub fn phone(&self, device: &[u8; KEY]) -> Option<&Phone> {
        let device = crate::hex(device);
        self.phones.iter().find(|phone| phone.device == device)
    }

    pub fn exit_key(&self) -> Option<[u8; KEY]> {
        crate::unhex(&self.exit_public)?.try_into().ok()
    }
}
