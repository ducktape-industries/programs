//! A value sealed to its readers a page of them at a time: put, handed to readers let in later, and
//! handed on where a copy is owed.
use std::collections::{BTreeMap, BTreeSet};

use error::Error;
use mls_member::random;
use mls_view::{Device as _, Store as _, fault};
use secrets_contract::{
    Access, AccountNumber, BlobId, Op, OwedCopy, PageRequest, SealedCopy, SealingKey, SecretKind,
    SecretRef, ask,
};

use crate::keys::{Reader, reader};
use crate::opening::{Opened, Shut, open, opened};
use crate::{Client, Held, Here, Holder, PAGE, Slot, Stands, Unlanded, here, keys};

/// A value to put, and over what.
pub struct New<'a> {
    /// How the secret of this name stands now; none where there is no such secret, and it is made.
    pub over: Option<&'a Stands>,
    /// What people see beside its name; none leaves the label it has.
    pub label: Option<&'a str>,
    /// The accounts let in with it, beside those that are.
    pub readers: &'a [AccountNumber],
    pub value: &'a [u8],
}

/// Why a value was not put.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unput {
    /// The account whose secret it is keeps no key, and could: every later copy is sealed from its own.
    OwnerHasNoKey,
    /// Nobody who may read it keeps a key, so it would be sealed to nobody and lost.
    NobodyHasAKey,
    Failed(Error),
    /// What was sent ended as [`Unlanded::Otherwise`] says.
    Unlanded(Error),
}

impl From<Error> for Unput {
    fn from(error: Error) -> Self {
        Unput::Failed(error)
    }
}

impl From<Unlanded> for Unput {
    fn from(unlanded: Unlanded) -> Self {
        match unlanded {
            Unlanded::Refused(refused) => Unput::Failed(refused),
            Unlanded::Otherwise(ended) => Unput::Unlanded(ended),
        }
    }
}

type Keys = BTreeMap<AccountNumber, SealingKey>;

/// Puts a value, sealed to the owner and to everyone who may read it. Answers which of them keep no
/// key yet: each gets a copy once it does, from a device of the owner's.
pub async fn put(
    client: &impl Client,
    of: &SecretRef,
    new: New<'_>,
) -> Result<Vec<AccountNumber>, Unput> {
    let here = Here::of(client).await?;
    let all = all_readers(of, &new);
    let keys = keys::of_accounts(client, &here, &all).await?;
    if !keys.contains_key(&of.owner) {
        only_for_others(client, of.owner).await?;
    }
    let (mut now, others): (Vec<_>, Vec<_>) =
        (keys.iter()).partition(|(account, _)| **account == of.owner);
    now.extend(others);
    let later = now.split_off(now.len().min(PAGE as usize));
    let copies = sealed(client, &here, of, new.value, &now).await?;
    let first = copies.first().ok_or(Unput::NobodyHasAKey)?.clone();
    let landed = client.land(ops_of(of, &new, copies)).await;
    let Some(number) = number_of(client, of, &first).await? else {
        landed?;
        return Ok(without_a_key(&all, &keys));
    };
    for page in later.chunks(PAGE as usize) {
        let copies = sealed(client, &here, of, new.value, page).await?;
        client.land(vec![hand(of, number, copies)]).await?;
    }
    Ok(without_a_key(&all, &keys))
}

/// An owner who can keep no key makes a value for others alone; one who could and keeps none would
/// lose it, with nobody to seal a later copy.
async fn only_for_others(client: &impl Client, owner: AccountNumber) -> Result<(), Unput> {
    match reader(client, owner).await? {
        Some(Reader::Person | Reader::Agent { .. }) => Err(Unput::OwnerHasNoKey),
        Some(Reader::Nobody) | None => Ok(()),
    }
}

fn all_readers(of: &SecretRef, new: &New<'_>) -> BTreeSet<AccountNumber> {
    let let_in = new.over.into_iter().flat_map(Stands::let_in);
    let named = new.readers.iter().copied().chain([of.owner]);
    named.chain(let_in).collect()
}

fn ops_of(of: &SecretRef, new: &New<'_>, copies: Vec<SealedCopy>) -> Vec<Op> {
    let name = || of.name.clone();
    let named = match (new.over, new.label) {
        (None, label) => Some(Op::Create {
            name: name(),
            kind: SecretKind::Value,
            label: label.unwrap_or(&of.name).to_owned(),
            access: Access::default(),
        }),
        (Some(_), Some(label)) => Some(Op::Relabel {
            name: name(),
            label: label.to_owned(),
        }),
        (Some(_), None) => None,
    };
    let let_in = (!new.readers.is_empty()).then(|| offer(of, new.readers));
    let value_now = new.over.and_then(|stands| stands.value.as_ref());
    let put = Op::Put {
        name: name(),
        over: value_now.map(|value| value.number),
        copies,
    };
    named.into_iter().chain(let_in).chain([put]).collect()
}

fn offer(of: &SecretRef, accounts: &[AccountNumber]) -> Op {
    Op::Offer {
        name: of.name.clone(),
        accounts: accounts.to_vec(),
    }
}

fn without_a_key<'a>(
    readers: impl IntoIterator<Item = &'a AccountNumber>,
    keys: &Keys,
) -> Vec<AccountNumber> {
    let lacks = readers
        .into_iter()
        .filter(|reader| !keys.contains_key(*reader));
    lacks.copied().collect()
}

/// The copies that ops name, which one `put` of the client's brought together.
pub fn copies_in(ops: &[Op]) -> Vec<BlobId> {
    let copies = ops.iter().flat_map(|op| match op {
        Op::Put { copies, .. } | Op::Hand { copies, .. } => copies.as_slice(),
        _ => &[],
    });
    copies.map(|copy| copy.blob).collect()
}

/// The number of the value a copy put just now is of: none where it did not land, or where another
/// device put one after it already.
async fn number_of(
    client: &impl Client,
    of: &SecretRef,
    copy: &SealedCopy,
) -> Result<Option<u64>, Error> {
    let asked = ask::Copy {
        owner: of.owner,
        name: of.name.clone(),
        reader: copy.reader,
    };
    let kept = client.answer(asked).await?;
    Ok(kept
        .filter(|kept| kept.blob == copy.blob)
        .map(|kept| kept.value))
}

fn hand(of: &SecretRef, value: u64, copies: Vec<SealedCopy>) -> Op {
    Op::Hand {
        owner: of.owner,
        name: of.name.clone(),
        value,
        copies,
    }
}

async fn sealed(
    client: &impl Client,
    here: &Here,
    of: &SecretRef,
    value: &[u8],
    to: &[(&AccountNumber, &SealingKey)],
) -> Result<Vec<SealedCopy>, Error> {
    if to.is_empty() {
        return Ok(Vec::new());
    }
    let mut copies = Vec::new();
    for (reader, key) in to {
        let at = here.at(of, **reader, key.account_key);
        let random = random::bytes().ok_or_else(|| fault("no randomness seeded"))?;
        let copy = secret_copy::seal(&key.public, value, &at, random);
        copies.push(copy.map_err(|refused| {
            fault(format!(
                "account {reader}'s key takes no value: {refused:?}"
            ))
        })?);
    }
    let blobs = client.put(copies).await?;
    let named = to
        .iter()
        .zip(blobs)
        .map(|((reader, key), blob)| SealedCopy {
            reader: **reader,
            account_key: key.account_key,
            blob,
        });
    Ok(named.collect())
}

/// Lets accounts read a secret of `me`'s and hands each that keeps a key its copy, where this device
/// opens the value. Answers which of them have none yet: a device of `me`'s that opens it hands them one.
pub async fn share<H: Holder>(
    host: &H::Host,
    slot: &Slot<H>,
    me: AccountNumber,
    name: &str,
    accounts: &[AccountNumber],
) -> Result<Vec<AccountNumber>, Shut> {
    let of = SecretRef {
        owner: me,
        name: name.to_owned(),
    };
    let opened = match open::<H>(host, slot, me, &of).await {
        Ok(opened) => Some(opened),
        Err(why @ (Shut::NoSuchSecret | Shut::Failed(_))) => return Err(why),
        Err(_) => None,
    };
    offers(host, &of, accounts, opened.as_ref()).await
}

async fn offers(
    client: &impl Client,
    of: &SecretRef,
    accounts: &[AccountNumber],
    opened: Option<&Opened>,
) -> Result<Vec<AccountNumber>, Shut> {
    let here = Here::of(client).await?;
    let to: BTreeSet<AccountNumber> = accounts.iter().copied().collect();
    let keys = match opened {
        Some(_) => keys::of_accounts(client, &here, &to).await?,
        None => Keys::new(),
    };
    let mut ops = vec![offer(of, accounts)];
    if let Some(opened) = opened {
        let to: Vec<_> = keys.iter().collect();
        for page in to.chunks(PAGE as usize) {
            let copies = sealed(client, &here, of, &opened.value, page).await?;
            ops.push(hand(of, opened.number, copies));
            client.land(std::mem::take(&mut ops)).await?;
        }
    }
    if !ops.is_empty() {
        client.land(ops).await?;
    }
    Ok(without_a_key(accounts, &keys))
}

/// Seals the copies this account's devices owe: its own under the key it has now, and those of the
/// readers of its secrets that keep a key and have none.
pub(crate) async fn pay<H: Holder>(host: &H::Host, held: &Held<H>) -> Result<(), Error> {
    let mut page = PageRequest::first(PAGE);
    loop {
        let account = held.account;
        let owed = host.query(ask::Owed { account, page }).await?;
        for (of, readers) in by_secret(owed.items) {
            if let Err(refused) = pay_one::<H>(host, held, &of, &readers).await {
                host.log(&format!(
                    "secrets: a copy is still owed to a reader of {}/{}: {}",
                    of.owner, of.name, refused.message
                ));
            }
        }
        match owed.next {
            Some(next) => page = PageRequest::resume(Some(next), PAGE),
            None => return Ok(()),
        }
    }
}

fn by_secret(owed: Vec<OwedCopy>) -> Vec<(SecretRef, Vec<AccountNumber>)> {
    let mut each: BTreeMap<(AccountNumber, String), Vec<AccountNumber>> = BTreeMap::new();
    for copy in owed {
        let readers = each.entry((copy.owner, copy.name)).or_default();
        readers.push(copy.reader);
    }
    let named = |((owner, name), readers)| (SecretRef { owner, name }, readers);
    each.into_iter().map(named).collect()
}

async fn pay_one<H: Holder>(
    host: &H::Host,
    held: &Held<H>,
    of: &SecretRef,
    readers: &[AccountNumber],
) -> Result<(), Error> {
    let opened = match opened::<H>(host, held, of).await {
        Ok(opened) => opened,
        Err(Shut::Failed(error)) => return Err(error),
        Err(_) => return Ok(()),
    };
    if !held.local.shared.may_write() {
        return Ok(());
    }
    let here = here::<H>(host, held).await?;
    let keys = keys::of_accounts(host, &here, &readers.iter().copied().collect()).await?;
    let to: Vec<_> = keys.iter().collect();
    let copies = sealed(host, &here, of, &opened.value, &to).await?;
    match copies.is_empty() {
        true => Ok(()),
        false => Ok(host.land(vec![hand(of, opened.number, copies)]).await?),
    }
}
