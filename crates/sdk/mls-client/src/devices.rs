//! What a person reads of their key: the account's devices, each with whether it has the key, and what
//! the account's recovery words open of it.
use std::collections::BTreeSet;

use error::Error;
use identity_contract::{Control, Life};
use mls_contract::{AccountNumber, ByWords, ForWords, KeyGroup, SealedSecret, ask, words_bound_to};
use mls_keys::recovery::Words;
use program::abi;

use crate::{Client, every};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HasKey {
    Has,
    /// It is known to the others, and none that has the key has been on since.
    Waits,
    /// No app has offered it to the others yet.
    Unopened,
}

/// A device of an account as its signing key names it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listed {
    pub signer: Vec<u8>,
    pub label: Option<String>,
    /// Its place among the account's keys, which names one that has no label.
    pub index: usize,
    pub key: HasKey,
}

fn has_key(group: &KeyGroup, signer: &[u8]) -> HasKey {
    let mut leaves = (group.seats.iter()).flat_map(|seats| seats.leaves.iter().flatten());
    if leaves.any(|leaf| leaf.counts & (leaf.device == signer)) {
        return HasKey::Has;
    }
    match group.devices.iter().any(|offered| offered.device == signer) {
        true => HasKey::Waits,
        false => HasKey::Unopened,
    }
}

/// The devices of an account, in the order identity keeps their keys. Its recovery words are none: they
/// are on paper and run no app.
pub async fn devices<C: Client>(
    host: &C,
    account: AccountNumber,
    group: &KeyGroup,
) -> Result<Vec<Listed>, Error> {
    let words = |page| identity_contract::ask::RecoveryKeys { account, page };
    let words = every(host, words).await?;
    let words: BTreeSet<Vec<u8>> = words.into_iter().map(|words| words.key).collect();
    let found = identity_contract::ask::Get { number: account };
    let found = host.query(found).await?;
    let keys = match found.map(|account| account.control) {
        Some(Control::User { keys }) => keys,
        Some(Control::Program {
            life: Life::Active { keys } | Life::Suspended { keys },
            ..
        }) => keys,
        _ => Vec::new(),
    };
    let listed = keys.into_iter().enumerate().map(|(index, key)| Listed {
        key: has_key(group, &key.key),
        label: key.label,
        signer: key.key,
        index,
    });
    Ok(listed
        .filter(|listed| !words.contains(&listed.signer))
        .collect())
}

/// Opens the copies that an account's devices left its recovery words, each with the version it is of. One
/// that does not open is passed over: any device of the account could have left it.
pub fn opened_by(
    words: &Words,
    chain_id: &str,
    account: AccountNumber,
    copies: &[SealedSecret],
) -> Vec<(u32, ForWords)> {
    let network = mls_view::network(chain_id);
    let opened = copies.iter().filter_map(|copy| {
        let bound_to = words_bound_to(network.as_bytes(), account, copy.version);
        let opened = words.open_bound(&copy.sealed, &bound_to)?;
        Some((copy.version, abi::decode(&opened).ok()?))
    });
    opened.collect()
}

/// The secrets that the recovery words with this signing key open, the newest version first.
pub async fn left_to<C: Client>(
    host: &C,
    account: AccountNumber,
    (signer, words): (&[u8], &Words),
) -> Result<Vec<ByWords>, Error> {
    let copies = |page| ask::Words {
        words: signer.to_vec(),
        account,
        page,
    };
    let copies = every(host, copies).await?;
    let opened = opened_by(words, &host.chain_id().await?, account, &copies);
    let secret = |(version, opened): (u32, ForWords)| ByWords {
        version,
        secret: opened.secret,
    };
    Ok(opened.into_iter().map(secret).collect())
}
