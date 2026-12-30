//! A mail's notice: who wrote it, and its subject over its first words, out of its envelope. What was lent
//! for it is a version of its mailbox's key, or for an earlier mail the keys the mailbox had of its own.
use email_contract::{Keyring, MAILBOX, Noted, NotedBy, PROGRAM, Sender};
use mail::sealing::{KEY, Kept};
use notifier_trait::Sealed;

use crate::{Opened, noted};

pub(crate) fn lent_as(sealed: &Sealed) -> Option<Vec<u8>> {
    let noted: NotedBy = abi::decode(&sealed.message).ok()?;
    Some(mls_keys::keys_of(&noted.by))
}

fn kept<'a>(noted: &'a Noted, network: &'a [u8]) -> Kept<'a> {
    Kept {
        network,
        program: PROGRAM,
        address: &noted.address,
        mail: noted.sealed.id,
    }
}

pub(crate) fn opened(keys: &[u8], sealed: &Sealed, network: &[u8]) -> Option<Opened> {
    let NotedBy { mail: noted, .. } = abi::decode(&sealed.message).ok()?;
    let (id, item) = (noted.mailbox.to_string(), noted.sealed.item());
    let of = (MAILBOX, id.as_str(), item.as_str());
    let content = noted::decrypted(keys, network, of, &noted.sealed.under_a_key()?)?;
    said(&noted, content.try_into().ok()?, network)
}

pub(crate) fn opened_by_its_own(keys: &[u8], sealed: &Sealed, network: &[u8]) -> Option<Opened> {
    let noted: Noted = abi::decode(&sealed.message).ok()?;
    let keys: Vec<Keyring> = abi::decode(keys).ok()?;
    let its_own = (keys.into_iter()).find(|keys| keys.mailbox == noted.mailbox)?;
    let mut of_it = (its_own.secrets.into_iter()).filter(|(n, _)| *n == noted.sealed.key);
    let kept = kept(&noted, network);
    let content = of_it.find_map(|(_, secret)| kept.content(secret, &noted.sealed).ok())?;
    said(&noted, content, network)
}

fn said(noted: &Noted, content: [u8; KEY], network: &[u8]) -> Option<Opened> {
    let envelope = kept(noted, network).envelope(&content, &noted.sealed);
    let envelope = envelope.ok()?;
    let from = envelope.from;
    let is_named = envelope.sender == Sender::Confirmed && !from.name.is_empty();
    let lines = [envelope.subject, envelope.first_words];
    let lines: Vec<String> = (lines.into_iter())
        .filter(|line| !line.is_empty())
        .collect();
    Some(Opened {
        by: Some(if is_named { from.name } else { from.address }),
        text: lines.join("\n"),
    })
}
