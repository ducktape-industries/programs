//! A value opened from the copy this account has of it, or why this device opens none.
use error::Error;
use mls_view::{Device as _, fault, ready};
use secret_copy::Opening;
use secrets_contract::{KeptCopy, PageRequest, SecretRef, ask};
use zeroize::Zeroizing;

use crate::{AccountNumber, Client as _, Held, Holder, Slot, Unlanded, here, keys};

/// A value as this device opened it, and its number.
pub struct Opened {
    pub number: u64,
    pub value: Zeroizing<Vec<u8>>,
}

/// Why a value does not open here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Shut {
    NoSuchSecret,
    /// Its owner has not let this account read it.
    NotOffered,
    NoValue,
    /// This account has no copy yet: a device of the owner's seals it one.
    NoCopy,
    /// The copy is sealed under a key that this device does not reach, and another one may.
    OnAnotherDevice,
    Failed(Error),
    /// What was sent for it ended as [`Unlanded::Otherwise`] says.
    Unlanded(Error),
}

impl From<Error> for Shut {
    fn from(error: Error) -> Self {
        Shut::Failed(error)
    }
}

impl From<Unlanded> for Shut {
    fn from(unlanded: Unlanded) -> Self {
        match unlanded {
            Unlanded::Refused(refused) => Shut::Failed(refused),
            Unlanded::Otherwise(ended) => Shut::Unlanded(ended),
        }
    }
}

/// Opens this account's copy, once `enter` brought this device into the account.
pub async fn open<H: Holder>(
    host: &H::Host,
    slot: &Slot<H>,
    me: AccountNumber,
    of: &SecretRef,
) -> Result<Opened, Shut> {
    let held = ready(host, slot, me).await?;
    opened::<H>(host, &held, of).await
}

pub(crate) async fn opened<H: Holder>(
    host: &H::Host,
    held: &Held<H>,
    of: &SecretRef,
) -> Result<Opened, Shut> {
    let asked = ask::Copy {
        owner: of.owner,
        name: of.name.clone(),
        reader: held.account,
    };
    match host.query(asked).await? {
        Some(copy) => of_copy::<H>(host, held, of, copy).await,
        None => Err(why_no_copy::<H>(host, held, of).await?),
    }
}

async fn of_copy<H: Holder>(
    host: &H::Host,
    held: &Held<H>,
    of: &SecretRef,
    copy: KeptCopy,
) -> Result<Opened, Shut> {
    let key = keys::account_key::<H>(host, held, &copy.account_key).await?;
    let key = key.ok_or(Shut::OnAnotherDevice)?;
    let sealed = host.blob(&copy.blob).await?;
    let here = here::<H>(host, held).await?;
    let at = here.at(of, held.account, copy.account_key);
    let value = Opening::of_account_key(key.seed()).open(&sealed, &at);
    let value =
        value.map_err(|_| fault("the copy of this value was not sealed to this account"))?;
    Ok(Opened {
        number: copy.value,
        value: Zeroizing::new(value),
    })
}

async fn why_no_copy<H: Holder>(
    host: &H::Host,
    held: &Held<H>,
    of: &SecretRef,
) -> Result<Shut, Error> {
    let (owner, name) = (of.owner, of.name.clone());
    let page = PageRequest::first(1);
    let standing = host.query(ask::Standing { owner, name, page }).await?;
    let Some(standing) = standing else {
        return Ok(Shut::NoSuchSecret);
    };
    let asked = ask::MayRead {
        owner,
        name: of.name.clone(),
        account: held.account,
    };
    let may_read = host.query(asked).await?;
    Ok(match (may_read, standing.value) {
        (false, _) => Shut::NotOffered,
        (true, None) => Shut::NoValue,
        (true, Some(_)) => Shut::NoCopy,
    })
}
