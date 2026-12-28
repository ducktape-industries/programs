//! The bytes this view seals and opens: a value for the vault, bound to the secret it is for, and a
//! value delivered to this device, opened with the key its asks name.
use abi::role::halo::{Bound, Sealed};
use delivery::{KEY, Seeds};

pub(crate) fn for_vault(
    node: &[u8],
    seeds: &Seeds,
    (owner, name): (u64, &str),
    value: Vec<u8>,
) -> Result<Vec<u8>, String> {
    let node: [u8; KEY] = node
        .try_into()
        .map_err(|_| say!(nodes_key_is_other_than, bytes = KEY))?;
    let to = secrets_contract::bound_to(owner, name);
    let plain = abi::encode(&Sealed {
        program: secrets_contract::PROGRAM.to_owned(),
        value: abi::encode(&Bound { to, value }),
    });
    delivery::seal_to_node(&node, seeds, &plain).map_err(|refused| refused.to_string())
}

pub(crate) fn recipient(device: &[u8; KEY]) -> [u8; KEY] {
    delivery::public(device)
}

pub(crate) fn opened(device: &[u8; KEY], sealed: &[u8]) -> Result<String, String> {
    let plain = delivery::age::open(device, sealed).map_err(|refused| refused.to_string())?;
    String::from_utf8(plain).map_err(|_| say!(value_is_not_text).to_owned())
}
