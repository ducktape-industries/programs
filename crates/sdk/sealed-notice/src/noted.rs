//! The notice of an item that its program keeps by the trait `encryption`: words encrypted for the thing the
//! item is in, in one form for every such program.
use encryption_contract::{Noted, Sealed as Text};
use notifier_trait::Sealed;
use thing_keys::{At, Lent, ThingKey, Words, notice_of};

use crate::{Opened, Said};

pub(crate) fn lent_as(sealed: &Sealed) -> Option<Vec<u8>> {
    let noted: Noted = abi::decode(&sealed.message).ok()?;
    Some(mls_keys::keys_of(&noted.by))
}

pub(crate) fn decrypted(
    lent: &[u8],
    network: &[u8],
    (kind, id, item): (&str, &str, &str),
    text: &Text,
) -> Option<Vec<u8>> {
    let lent: Vec<Lent> = abi::decode(lent).ok()?;
    let is_of_it = |lent: &&Lent| {
        (lent.kind.as_str(), lent.id.as_str(), lent.version) == (kind, id, text.version)
    };
    lent.iter().filter(is_of_it).find_map(|lent| {
        let at = At {
            network,
            bound_to: &lent.bound_to,
            kind,
            id,
            version: text.version,
        };
        let key = ThingKey::new(lent.key);
        key.decrypt(&at, item, &text.bytes).ok()
    })
}

pub(crate) fn opened(keys: &[u8], sealed: &Sealed, said: &Said) -> Option<Opened> {
    let noted: Noted = abi::decode(&sealed.message).ok()?;
    let name = notice_of(&noted.item);
    let of = (noted.kind.as_str(), noted.id.as_str(), name.as_str());
    let words = Words::of_plain(&decrypted(keys, said.network, of, &noted.sealed)?)?;
    Some(Opened {
        by: words.by.filter(|_| said.by.is_none()),
        text: words.text,
    })
}
