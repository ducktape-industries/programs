//! The secrets of an account's key that this device has, by version: kept under a key of the device's
//! own, each taken only where it makes the public half that stands on chain, and sealed for the
//! account's other devices under an epoch or a later version.
use std::collections::BTreeMap;

use borsh::{BorshDeserialize, BorshSerialize};
use error::Error;
use mls_contract::{AccountKey, AccountNumber, NONCE, Under, Version, secret_bound_to};
use mls_keys::{Store, keep_sealed, kept_sealed};
use mls_view::fault;
use seal::account::{Opening, SCHEME, earlier};
use seal::{KEY, open_bytes, seal_bytes};

const KEPT_KEY: &str = "account/key";

pub(crate) type Secret = [u8; KEY];

#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub(crate) struct Kept {
    secrets: BTreeMap<u32, Secret>,
    /// The generations before this one are read to their end, and this device's state of them is gone.
    pub(crate) read_before: u64,
}

fn label(account: AccountNumber) -> String {
    format!("account/secrets/{account}")
}

pub(crate) async fn kept(store: &impl Store, account: AccountNumber) -> Result<Kept, Error> {
    let opened = kept_sealed(store, KEPT_KEY, &label(account)).await?;
    let Some(bytes) = opened else {
        return Ok(Kept::default());
    };
    Kept::try_from_slice(&bytes)
        .map_err(|_| fault("this device's secrets are kept in another shape"))
}

pub(crate) async fn keep(
    store: &impl Store,
    account: AccountNumber,
    kept: &Kept,
) -> Result<(), Error> {
    let bytes = program::abi::encode(kept);
    keep_sealed(store, KEPT_KEY, &label(account), &bytes).await
}

pub(crate) fn random<const N: usize>() -> Result<[u8; N], Error> {
    mls_member::random::bytes().ok_or_else(|| fault("no randomness seeded"))
}

fn is_of(secret: &Secret, key: &AccountKey) -> bool {
    key.scheme == SCHEME && Opening::of(secret).sealing_key() == key.public
}

impl Kept {
    pub(crate) fn secret(&self, version: u32) -> Option<Secret> {
        self.secrets.get(&version).copied()
    }

    /// Takes a secret that something gave for a version, where this device has none for it and it is the
    /// right one.
    pub(crate) fn take(&mut self, version: u32, secret: Secret, versions: &[Version]) {
        if self.secrets.contains_key(&version) {
            return;
        }
        let named = versions.iter().find(|stands| stands.key.version == version);
        if named.is_some_and(|stands| is_of(&secret, &stands.key)) {
            self.secrets.insert(version, secret);
        }
    }

    /// Opens every version that lies under one this device has. `versions` come newest first, so what a
    /// later one opens is there for those before it.
    pub(crate) fn go_down(&mut self, network: &[u8], account: AccountNumber, versions: &[Version]) {
        for version in versions {
            let sealed = Sealed {
                network,
                account,
                version: version.key.version,
            };
            for row in &version.under {
                let under = self.secret(row.later).map(|later| earlier(&later));
                let opened =
                    under.and_then(|key| sealed.open(&key, Under::Version(row.later), &row.sealed));
                if let Some(secret) = opened {
                    self.take(version.key.version, secret, versions);
                }
            }
        }
    }
}

/// Which secret a sealed one is.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Sealed<'a> {
    pub(crate) network: &'a [u8],
    pub(crate) account: AccountNumber,
    pub(crate) version: u32,
}

impl Sealed<'_> {
    fn bound_to(&self, under: Under) -> Vec<u8> {
        secret_bound_to(self.network, self.account, self.version, under)
    }

    /// The nonce, and after it the secret under `key`.
    pub(crate) fn seal(
        &self,
        key: &Secret,
        under: Under,
        secret: &Secret,
    ) -> Result<Vec<u8>, Error> {
        let nonce: [u8; NONCE] = random()?;
        let sealed = seal_bytes(key, &nonce, &self.bound_to(under), secret);
        let sealed =
            sealed.map_err(|refused| fault(format!("a secret does not seal: {refused:?}")))?;
        Ok([nonce.as_slice(), &sealed].concat())
    }

    pub(crate) fn open(&self, key: &Secret, under: Under, sealed: &[u8]) -> Option<Secret> {
        let (nonce, sealed) = sealed.split_first_chunk::<NONCE>()?;
        let opened = open_bytes(key, nonce, &self.bound_to(under), sealed).ok()?;
        opened.try_into().ok()
    }
}
