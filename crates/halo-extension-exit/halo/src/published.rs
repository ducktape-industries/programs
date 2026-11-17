//! What an exit publishes, built from its keys, settings and admitted phones (lib/exit's
//! `published` format), and the record a new publish is judged by: its inputs and the file.
use base64::Engine as _;
use exit::published::{Phone, Public, Reach};

use crate::{Device, Keys, Named, Settings};

pub fn base64_url(bytes: &[u8]) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

pub fn base64(bytes: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

pub fn public(
    named: &Named,
    settings: &Settings,
    keys: &Keys,
    certificate: Vec<String>,
    devices: &[Device],
) -> Public {
    let phones = devices
        .iter()
        .filter_map(|device| {
            let shared = exit::shared(&keys.exit, &device.agreement).ok()?;
            Some(Phone {
                sealed_to: exit::sealed_to(&shared),
                account: device.account,
                device: exit::hex(&device.agreement),
                sealed: String::new(),
            })
        })
        .collect();
    Public {
        name: named.name.clone(),
        group: settings.group,
        region: settings.region.clone(),
        server_name: settings.handshake.server.clone(),
        dns: settings.dns.clone(),
        reality_public: base64_url(&exit::public(&keys.reality)),
        exit_public: exit::hex(&exit::public(&keys.exit)),
        certificate,
        phones,
    }
}

pub fn inputs(public: &Public, reach: &Reach) -> Result<Vec<u8>, serde_json::Error> {
    serde_json::to_vec(&(public, reach))
}

pub fn record(inputs: &[u8; 32], written: &[u8; 32]) -> Vec<u8> {
    [inputs.as_slice(), written.as_slice()].concat()
}

pub fn is_current(record: Option<&[u8]>, inputs: &[u8; 32], on_chain: Option<&[u8; 32]>) -> bool {
    on_chain.is_some_and(|file| record == Some(self::record(inputs, file).as_slice()))
}
