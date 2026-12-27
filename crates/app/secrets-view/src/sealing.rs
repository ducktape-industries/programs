//! The bytes this view seals and opens: a value for the vault, sealed to its node as (secrets, the
//! value with the secret it is for), and a value delivered to this device, opened with the key its
//! asks name.
use delivery::{FILE_KEY, KEY, PAYLOAD_NONCE, Seeds};
use secrets_contract::Bound;

pub(crate) const DRAWN: usize = KEY + FILE_KEY + PAYLOAD_NONCE;

pub(crate) fn seeds(drawn: &[u8]) -> Option<Seeds> {
    let (ephemeral, rest) = drawn.split_first_chunk::<KEY>()?;
    let (file_key, rest) = rest.split_first_chunk::<FILE_KEY>()?;
    let nonce = rest.first_chunk::<PAYLOAD_NONCE>()?;
    Some(Seeds {
        ephemeral: *ephemeral,
        file_key: *file_key,
        nonce: *nonce,
    })
}

pub(crate) fn for_vault(node: &[u8], seeds: &Seeds, value: &Bound) -> Result<Vec<u8>, String> {
    let node: [u8; KEY] = node
        .try_into()
        .map_err(|_| format!("a node's key is {KEY} bytes"))?;
    let recipient = delivery::node_recipient(&node).map_err(|refused| refused.to_string())?;
    let plain = abi::encode(&(secrets_contract::PROGRAM.to_owned(), abi::encode(value)));
    delivery::seal(recipient, seeds, &plain).map_err(|refused| refused.to_string())
}

pub(crate) fn recipient(device: &[u8; KEY]) -> [u8; KEY] {
    delivery::public(device)
}

pub(crate) fn opened(device: &[u8; KEY], sealed: &[u8]) -> Result<String, String> {
    let plain = delivery::age::open(device, sealed).map_err(|refused| refused.to_string())?;
    String::from_utf8(plain).map_err(|_| "the value is not text".to_owned())
}
