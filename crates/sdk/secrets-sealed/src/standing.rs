//! How a secret stands with every page of its readers read, why its value should be changed, and the
//! secrets an account made or was let read.
use error::Error;
use secrets_contract::{
    AccountNumber, CopyState, CurrentValue, PageRequest, ReaderStanding, RefRow, SecretRef, ask,
};
use store::all_pages;

use crate::{Client, PAGE};

/// How a secret's value stands to its owner and to each reader, those taken off since it was put too.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stands {
    pub value: Option<CurrentValue>,
    /// The node on which an earlier version's vault still keeps a plain file of it.
    pub plain_on: Option<Vec<u8>>,
    pub owner: ReaderStanding,
    pub readers: Vec<ReaderStanding>,
}

/// Why a value should be changed where it is used: somebody who may not read it now may have it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ToChange {
    /// A vault kept it readable on a computer.
    pub was_in_vault: bool,
    /// Accounts that a key which could open their copy has left since.
    pub key_left: Vec<AccountNumber>,
    pub taken_off: Vec<AccountNumber>,
}

impl ToChange {
    pub fn is_nothing(&self) -> bool {
        *self == Self::default()
    }
}

impl Stands {
    /// The accounts beside the owner that may read it now.
    pub fn let_in(&self) -> impl Iterator<Item = AccountNumber> + '_ {
        let let_in = (self.readers.iter()).filter(|reader| reader.state != CopyState::TakenOff);
        let_in.map(|reader| reader.account)
    }

    pub fn to_change(&self) -> ToChange {
        let Some(value) = &self.value else {
            return ToChange::default();
        };
        let named = |of: fn(&ReaderStanding) -> bool| {
            let each = std::iter::once(&self.owner).chain(&self.readers);
            let named = each.filter(|reader| of(reader));
            named.map(|reader| reader.account).collect()
        };
        ToChange {
            was_in_vault: value.was_in_vault,
            key_left: named(|reader| reader.key_left),
            taken_off: named(|reader| reader.state == CopyState::TakenOff),
        }
    }
}

/// How a secret stands, or none where there is no such secret.
pub async fn stands(client: &impl Client, of: &SecretRef) -> Result<Option<Stands>, Error> {
    let mut read: Option<Stands> = None;
    let mut after = None;
    loop {
        let asked = ask::Standing {
            owner: of.owner,
            name: of.name.clone(),
            page: PageRequest::resume(after, PAGE),
        };
        let Some(standing) = client.answer(asked).await? else {
            return Ok(None);
        };
        let mut readers = read.take().map(|read| read.readers).unwrap_or_default();
        readers.extend(standing.readers.items);
        let stands = Stands {
            value: standing.value,
            plain_on: standing.plain_on,
            owner: standing.owner,
            readers,
        };
        after = standing.readers.next;
        if after.is_none() {
            return Ok(Some(stands));
        }
        read = Some(stands);
    }
}

/// The secrets an account made.
pub async fn mine(client: &impl Client, owner: AccountNumber) -> Result<Vec<RefRow>, Error> {
    all_pages(|after| async move {
        let page = PageRequest::resume(after, PAGE);
        let page = client.answer(ask::Refs { owner, page }).await?;
        Ok((page.items, page.next))
    })
    .await
}

/// The secrets other accounts let an account read.
pub async fn shared(client: &impl Client, account: AccountNumber) -> Result<Vec<RefRow>, Error> {
    all_pages(|after| async move {
        let page = PageRequest::resume(after, PAGE);
        let page = client.answer(ask::Shared { account, page }).await?;
        Ok((page.items, page.next))
    })
    .await
}
