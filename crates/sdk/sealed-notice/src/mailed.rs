//! A mail's notice: who wrote it, and its subject over its first words, out of its envelope.
use email_contract::{Keyring, Noted, PROGRAM, Sender};
use mail::sealing::Kept;
use notifications_contract::Sealed;

use crate::Opened;

pub(crate) fn lent_as() -> Vec<u8> {
    mls_keys::keys_of(PROGRAM)
}

pub(crate) fn opened(keys: &[u8], sealed: &Sealed, network: &[u8]) -> Option<Opened> {
    let keys: Vec<Keyring> = abi::decode(keys).ok()?;
    let Noted {
        mailbox,
        address,
        sealed,
    } = abi::decode(&sealed.message).ok()?;
    let its_own = keys.into_iter().find(|keys| keys.mailbox == mailbox)?;
    let kept = Kept {
        network,
        program: PROGRAM,
        address: &address,
        mail: sealed.id,
    };
    let mut of_it = its_own
        .secrets
        .into_iter()
        .filter(|(n, _)| *n == sealed.key);
    let content = of_it.find_map(|(_, secret)| kept.content(secret, &sealed).ok())?;
    let envelope = kept.envelope(&content, &sealed).ok()?;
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
