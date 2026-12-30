//! What opens a mailbox's mail on this device: its key at the role `encryption`, whose code is asked for
//! each text, and for older mail the keys the mailbox had of its own: found among what readers brought to
//! it there, and brought where only its sealed conversation has them.
use std::collections::{BTreeMap, BTreeSet};
use std::pin::pin;

use conversations_sealed::{Holder, KeptBy, Opened, Sealed as Room, open_posts};
use devices_sealed::Groups as _;
use email_contract::{Earlier, ID, Keyring, Mailbox, MailboxId, MailboxKey, Sealed, What, item_id};
use encryption_contract::device::{self, Asks, Keys};
use encryption_contract::{Named, Resource, in_thing};
use error::Error;
use futures::future::{Either, join_all, select};
use mail::sealing::{KEY, public_of};
use mls_view::{Device, Store as _, ready};
use sha2::{Digest, Sha256};

use crate::listing::{every, mailboxes};
use crate::{Mailboxes, Opens, Slot, place, thing};

/// The secret halves of keys a mailbox had of its own, by their numbers.
pub type Secrets = BTreeSet<(u32, [u8; KEY])>;

/// The content keys of mails under a mailbox's key at the role `encryption`, by the mails' ids: each as
/// this device opens it, or why it does not.
pub type Contents = BTreeMap<[u8; ID], Result<[u8; KEY], device::Error>>;

const ROWS: u32 = 200;

/// Which of the keys a mailbox had of its own this device has.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stands {
    pub secrets: Secrets,
    pub lacks_older: bool,
    pub waits_for: BTreeSet<u32>,
    owed: Secrets,
}

pub(crate) fn earlier_key(n: u32, secret: [u8; KEY]) -> String {
    let public = Sha256::digest(public_of(secret));
    format!("key/{n}/{}", abi::hex(&public))
}

fn earlier_key_number(name: &str) -> Option<u32> {
    let (number, _) = name.strip_prefix("key/")?.split_once('/')?;
    number.parse().ok()
}

fn is_of(key: &MailboxKey, (n, secret): &(u32, [u8; KEY])) -> bool {
    *n == key.n && public_of(*secret) == key.public
}

fn holds_all(secrets: &Secrets, last: &MailboxKey) -> bool {
    let has_one = |n: u32| secrets.iter().any(|(of, _)| *of == n);
    let has_the_last = secrets.iter().any(|secret| is_of(last, secret));
    has_the_last && (1..last.n).all(has_one)
}

fn had(last: &MailboxKey, mut secrets: Secrets) -> Secrets {
    secrets.retain(|secret| secret.0 < last.n || is_of(last, secret));
    secrets
}

async fn brought_rows<H: Device>(
    host: &H,
    mailbox: MailboxId,
) -> Result<Vec<encryption_contract::Brought>, Error> {
    let ask = |page| encryption_contract::ask::Brought {
        thing: thing(mailbox),
        page,
    };
    every(host, ask).await
}

async fn opened<A: Asks>(
    keys: &Keys<A>,
    mailbox: MailboxId,
    rows: &[encryption_contract::Brought],
) -> Result<Secrets, device::Error> {
    let thing = thing(mailbox);
    let names = rows.iter().map(|row| row.name.as_str());
    let named = names.filter_map(|name| Some((earlier_key_number(name)?, name)));
    let named: BTreeSet<(u32, &str)> = named.collect();
    let mut secrets = Secrets::new();
    for (n, name) in named {
        let found = keys.brought(&thing, name).await?.into_iter();
        let its_own = found.filter(|secret| earlier_key(n, *secret) == name);
        secrets.extend(its_own.map(|secret| (n, secret)));
    }
    Ok(secrets)
}

async fn brought_here<H: Device, A: Asks>(
    host: &H,
    keys: &Keys<A>,
    mailbox: MailboxId,
) -> Result<(Secrets, BTreeSet<u32>), Error> {
    let rows = brought_rows(host, mailbox).await?;
    let secrets = match opened(keys, mailbox, &rows).await {
        Err(why @ device::Error::Failed(_)) => return Err(why.into()),
        read => read.unwrap_or_default(),
    };
    let had = secrets.iter().map(|(n, secret)| earlier_key(*n, *secret));
    let had: BTreeSet<String> = had.collect();
    let shut = rows.iter().filter(|row| !had.contains(&row.name));
    let under = shut.map(|row| row.sealed.version).collect();
    Ok((secrets, under))
}

async fn posts<H: Device>(host: &H, mailbox: MailboxId) -> Result<Vec<u64>, Error> {
    let mut posts: Vec<u64> = Vec::new();
    loop {
        let asked = conversations_contract::ask::MlsSealed {
            resource: thing(mailbox),
            after: posts.last().copied().unwrap_or_default(),
            limit: ROWS,
        };
        let rows = host.query(asked).await?;
        posts.extend(rows.iter().map(|row| row.seq));
        if rows.len() < ROWS as usize {
            return Ok(posts);
        }
    }
}

async fn in_its_conversation<S: Holder>(
    host: &S::Host,
    slot: &Slot<S>,
    me: u64,
    mailbox: MailboxId,
) -> Result<Secrets, Error> {
    let held = ready(host, slot, me).await?;
    let posts = posts(host, mailbox).await?;
    let opened = open_posts::<Mailboxes<S>>(host, &held, &place(mailbox), &posts).await?;
    let rings = opened.into_values().filter_map(|post| match post {
        Opened::Said(said) => Keyring::of_blocks(&said.blocks),
        _ => None,
    });
    let of_it = rings.filter(|ring| ring.mailbox == mailbox);
    Ok(of_it.flat_map(|ring| ring.secrets).collect())
}

async fn last_of_its_own<H: Device>(
    host: &H,
    me: u64,
    mailbox: MailboxId,
) -> Result<Option<MailboxKey>, Error> {
    let asked = email_contract::ask::Mailbox { mailbox };
    let row: Option<Mailbox> = host.query(asked).await?.and_then(|row| row.read());
    let row = row.filter(|row| row.readers.contains(&me));
    Ok(row.and_then(|row| row.key))
}

pub async fn read_its_own<S: Holder>(
    host: &S::Host,
    slot: &Slot<S>,
    me: u64,
    mailbox: MailboxId,
) -> Result<Stands, Error> {
    let Some(last) = last_of_its_own(host, me, mailbox).await? else {
        return Ok(Stands::default());
    };
    let secrets = in_its_conversation::<S>(host, slot, me, mailbox).await?;
    let secrets = had(&last, secrets);
    Ok(Stands {
        lacks_older: !holds_all(&secrets, &last),
        secrets,
        ..Stands::default()
    })
}

pub async fn read<S: Holder, A: Asks>(
    host: &S::Host,
    slot: &Slot<S>,
    keys: &Keys<A>,
    me: u64,
    mailbox: MailboxId,
) -> Result<Stands, Error> {
    let Some(last) = last_of_its_own(host, me, mailbox).await? else {
        return Ok(Stands::default());
    };
    let (there, shut_under) = brought_here(host, keys, mailbox).await?;
    let there = had(&last, there);
    if holds_all(&there, &last) {
        return Ok(Stands {
            secrets: there,
            ..Stands::default()
        });
    }
    let here = in_its_conversation::<S>(host, slot, me, mailbox).await?;
    let here = had(&last, here);
    let secrets = &there | &here;
    let lacks_older = !holds_all(&secrets, &last);
    Ok(Stands {
        lacks_older,
        waits_for: match lacks_older {
            true => shut_under,
            false => BTreeSet::new(),
        },
        secrets,
        owed: &here - &there,
    })
}

/// What decides whether this device can bring the keys of before: it has more to do only as this changes.
#[derive(Clone, Debug, PartialEq)]
pub struct Older {
    mailboxes: Vec<MailboxId>,
    kept_by: KeptBy,
}

pub async fn lacking<S: Holder, A: Asks>(
    host: &S::Host,
    slot: &Slot<S>,
    keys: &Keys<A>,
    me: u64,
) -> Result<Option<Older>, Error> {
    let mut lacking = Vec::new();
    for row in mailboxes(host, Some(me)).await? {
        let Some(last) = &row.key else {
            continue;
        };
        let (there, _) = brought_here(host, keys, row.id).await?;
        if !holds_all(&there, last) {
            lacking.push(row.id);
        }
    }
    if lacking.is_empty() {
        return Ok(None);
    }
    let held = ready(host, slot, me).await?;
    let kept_by = conversations_sealed::kept_by(host, &held).await?;
    Ok(kept_by.is_founded().then_some(Older {
        mailboxes: lacking,
        kept_by,
    }))
}

pub async fn bring_older<S: Holder, A: Asks>(
    host: &S::Host,
    slot: &Slot<S>,
    keys: &Keys<A>,
    (me, signer): (u64, &[u8]),
    older: &Older,
) -> Result<(), Error> {
    let held = ready(host, slot, me).await?;
    Room::<Mailboxes<S>>::keep_devices(host, &held, signer).await?;
    let brings = older.mailboxes.iter().map(|mailbox| async move {
        if let Err(why) = brings::<S, A>(host, slot, keys, me, *mailbox).await {
            host.log(&format!(
                "mailbox {mailbox}'s older keys were not brought: {why}"
            ));
        }
    });
    join_all(brings).await;
    Ok(())
}

async fn until_the_newest_opens<A: Asks>(
    keys: &Keys<A>,
    thing: &Resource,
) -> Result<(), device::Error> {
    let mut newest = keys.wait_for_next(thing, None).await?;
    loop {
        let opens = pin!(keys.wait_to_open(thing, newest));
        let next = pin!(keys.wait_for_next(thing, Some(newest)));
        newest = match select(opens, next).await {
            Either::Left((opened, _)) => return opened,
            Either::Right((next, _)) => next?,
        };
    }
}

async fn brings<S: Holder, A: Asks>(
    host: &S::Host,
    slot: &Slot<S>,
    keys: &Keys<A>,
    me: u64,
    mailbox: MailboxId,
) -> Result<(), device::Error> {
    let thing = thing(mailbox);
    loop {
        until_the_newest_opens(keys, &thing).await?;
        let owed = read::<S, A>(host, slot, keys, me, mailbox).await?.owed;
        match bring(keys, mailbox, &owed).await {
            Err(device::Error::NoKey | device::Error::KeyBehind) => {}
            ended => return ended,
        }
    }
}

async fn bring<A: Asks>(
    keys: &Keys<A>,
    mailbox: MailboxId,
    owed: &Secrets,
) -> Result<(), device::Error> {
    for (n, secret) in owed {
        let name = earlier_key(*n, *secret);
        keys.bring(&thing(mailbox), &name, *secret).await?;
    }
    Ok(())
}

fn content_key(plain: Vec<u8>) -> Result<[u8; KEY], device::Error> {
    plain.try_into().map_err(|_| device::Error::Damaged)
}

pub async fn contents<'a, A: Asks>(
    keys: &Keys<A>,
    mailbox: MailboxId,
    mails: impl IntoIterator<Item = &'a Sealed>,
) -> Contents {
    let thing = thing(mailbox);
    let under_a_key = mails
        .into_iter()
        .filter_map(|mail| Some((mail.id, mail.item(), mail.under_a_key()?)));
    let opened = under_a_key.map(|(id, item, sealed)| {
        let named = in_thing(&thing, &item);
        async move {
            let plain = keys.decrypt(&named, sealed).await;
            (id, plain.and_then(content_key))
        }
    });
    join_all(opened).await.into_iter().collect()
}

pub async fn decrypted<H: Device, A: Asks>(
    host: &H,
    keys: &Keys<A>,
    chain: &str,
    named: &Resource,
    sealed: encryption_contract::Sealed,
) -> Result<Vec<u8>, device::Error> {
    if sealed.version > 0 {
        return keys.decrypt(named, sealed).await;
    }
    let Named { thing, item } = Named::of(named);
    let (Ok(mailbox), Some(mail)) = (thing.id.parse(), item_id(&item)) else {
        return Err(device::Error::Damaged);
    };
    let read = abi::decode::<Earlier>(&sealed.bytes);
    let Earlier {
        key,
        address,
        wrapped,
    } = read.map_err(|_| device::Error::Damaged)?;
    let rows = brought_rows(host, mailbox).await?;
    let mut secrets = opened(keys, mailbox, &rows).await?;
    secrets.retain(|(n, _)| *n == key);
    if secrets.is_empty() {
        return Err(device::Error::NoKey);
    }
    let opens = Opens::of(chain, &address, Secrets::new());
    let (kept, what) = (opens.kept(mail), What::ToMailbox { key });
    let mut opened =
        (secrets.into_iter()).filter_map(|(_, secret)| kept.unwrap(secret, what, &wrapped).ok());
    (opened.next())
        .map(|content| content.to_vec())
        .ok_or(device::Error::Damaged)
}

#[cfg(test)]
#[path = "tests/keys.rs"]
mod tests;
