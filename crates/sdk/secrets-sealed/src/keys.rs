//! The key an account's copies are sealed to: made by each device of the account from the account's MLS
//! key, signed by that key and kept in secrets, where whoever seals to the account checks the signature
//! again; and what is to be known of an account before a secret is offered to it.
use std::collections::{BTreeMap, BTreeSet};

use devices_sealed::Shared;
use error::Error;
use identity_contract::{Category, Control, Life, ask as identity};
use mls_member::account::{AccountKey, is_signed_by};
use mls_view::{Device as _, fault, refused};
use secret_copy::Opening;
use secrets_contract::{AccountNumber, KEY_NAMESPACE, Op, SealingKey, ask, key_statement};

use crate::{Client, Held, Here, Holder, PAGE, Secrets, here};

/// A frame's signing puts the namespace first, its length as one byte for one this short.
pub(crate) fn signed_words(here: &Here, account: AccountNumber, public: &[u8]) -> Vec<u8> {
    let statement = key_statement(&here.network, &here.kept_as, account, public);
    let length = [KEY_NAMESPACE.len() as u8];
    [&length, KEY_NAMESPACE, &statement].concat()
}

/// An MLS key of the account that copies were sealed under, its live one or an earlier one: `keep` shared
/// each among the account's devices before anybody could seal to it.
pub(crate) async fn account_key<H: Holder>(
    host: &H::Host,
    held: &Held<H>,
    public: &[u8; 32],
) -> Result<Option<AccountKey>, Error> {
    let shared = devices_sealed::shared_secret::<Secrets<H>>(host, held, public).await?;
    match shared {
        Shared::Opened(secret) => AccountKey::read(&secret).map(Some).map_err(refused),
        Shared::Unkept | Shared::Unopenable => Ok(None),
    }
}

/// Says which key the account's copies are sealed to from now on, where secrets has another or none.
/// Its private half is shared by name first. identity keeps the newest key's alone, and a device that
/// starts the group anew makes one without what opens the key before: by its name that one still opens,
/// and so do the copies under it.
pub(crate) async fn keep<H: Holder>(
    host: &H::Host,
    held: &Held<H>,
    group: (&str, u64),
    account_key: [u8; 32],
) -> Result<(), Error> {
    let accounts = vec![held.account];
    let kept = host.query(ask::Keys { accounts }).await?;
    let is_kept = (kept.into_iter().flatten()).any(|kept| kept.account_key == account_key);
    if is_kept {
        return Ok(());
    }
    if !held.local.shared.may_write() {
        return Ok(());
    }
    let here = here::<H>(host, held).await?;
    let secret = live_secret::<H>(host, held, &here.kept_as, &account_key).await?;
    let key = AccountKey::read(&secret).map_err(refused)?;
    devices_sealed::share_secret::<Secrets<H>>(host, held, group, &account_key, &secret).await?;
    let public = Opening::of_account_key(key.seed()).sealing_key();
    let signature = key.sign(&signed_words(&here, held.account, &public));
    let op = Op::SetKey {
        account_key,
        signature: signature.map_err(refused)?.to_vec(),
        public,
    };
    Ok(host.land(vec![op]).await?)
}

async fn live_secret<H: Holder>(
    host: &H::Host,
    held: &Held<H>,
    kept_as: &str,
    public: &[u8; 32],
) -> Result<Vec<u8>, Error> {
    let group = devices_sealed::device_group(host, kept_as, held.account).await?;
    let newest = group.and_then(|group| group.account_key);
    let live = newest.filter(|newest| newest.mls_signature_key == *public);
    let secret = match live {
        Some(row) => devices_sealed::key_secret::<Secrets<H>>(host, held, kept_as, &row).await?,
        None => None,
    };
    secret.ok_or_else(|| fault("this device cannot open the account key it set"))
}

pub(crate) fn is_signed(here: &Here, account: AccountNumber, key: &SealingKey) -> bool {
    let words = signed_words(here, account, &key.public);
    let signature = <&[u8; 64]>::try_from(key.signature.as_slice());
    signature.is_ok_and(|signature| is_signed_by(&key.account_key, &words, signature))
}

/// What to seal a value to for each of `accounts` that keeps a key.
pub(crate) async fn of_accounts(
    client: &impl Client,
    here: &Here,
    accounts: &BTreeSet<AccountNumber>,
) -> Result<BTreeMap<AccountNumber, SealingKey>, Error> {
    let accounts: Vec<AccountNumber> = accounts.iter().copied().collect();
    let mut keys = BTreeMap::new();
    for page in accounts.chunks(PAGE as usize) {
        let accounts = page.to_vec();
        let kept = client.answer(ask::Keys { accounts }).await?;
        for (account, key) in page.iter().zip(kept) {
            let Some(key) = key else { continue };
            if !is_signed(here, *account, &key) {
                return Err(fault(format!(
                    "the network named a key for account {account} that the account's own key did not sign, so nothing was sealed"
                )));
            }
            keys.insert(*account, key);
        }
    }
    Ok(keys)
}

/// Who could open what is offered to an account.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reader {
    /// A person's own devices.
    Person,
    /// An agent, whose signing keys lie on computers: whoever controls one of those opens what the
    /// agent may read, and so does whoever manages the agent, who can add a key to it.
    Agent {
        manager: AccountNumber,
        /// The labels its keys were given, most often the name of the computer each is on.
        on: Vec<String>,
    },
    /// Nobody: it has no signing key, or it is a program's or another network's.
    Nobody,
}

pub async fn reader(client: &impl Client, account: AccountNumber) -> Result<Option<Reader>, Error> {
    let kept = client.answer(identity::Get { number: account }).await?;
    Ok(kept.map(|kept| match kept.control {
        Control::User { .. } => Reader::Person,
        Control::Program {
            manager,
            category: Category::Agent,
            life: Life::Active { keys } | Life::Suspended { keys },
            ..
        } if !keys.is_empty() => Reader::Agent {
            manager,
            on: keys.into_iter().filter_map(|key| key.label).collect(),
        },
        _ => Reader::Nobody,
    }))
}
