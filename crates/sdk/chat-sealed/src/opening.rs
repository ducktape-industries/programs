//! A sealed room's posts opened: by its group and the archive behind it, and what was posted before
//! MLS by the wraps each device was given.
use std::collections::{BTreeMap, BTreeSet};

use chat_contract::Principal;
use conversations_contract::{SealedRow, Unsealed, WrapRow};
use conversations_sealed::{Client, Held, Opened};
use error::Error;
use futures::future::try_join;
use mls_keys::{Keys, Store};
use mls_view::{Device, ready};

use crate::{Holder, Rooms, Shared, Slot};

pub type Shown = (u64, Option<Unsealed>);

pub(crate) fn mine(device: [u8; 32], wraps: &[WrapRow]) -> impl Iterator<Item = &WrapRow> {
    (wraps.iter()).filter(move |row| row.device == device && !row.unopenable)
}

pub(crate) fn open_row(
    keys: &BTreeMap<u64, [u8; 32]>,
    channel: &str,
    row: &SealedRow,
) -> Option<Unsealed> {
    let Principal::Account(author) = &row.author else {
        return None;
    };
    let key = keys.get(&row.epoch)?;
    let at = seal::BodyContext {
        channel_id: channel,
        message_id: &row.message_id,
        epoch: row.epoch,
        author: *author,
    };
    let plain = seal::open_body(key, &row.nonce, &at, &row.ct).ok()?;
    borsh::from_slice(&plain).ok()
}

/// The posts at `seqs` from before MLS, each beside what it says where a wrap given to this device
/// opens it.
async fn before_mls<S: Holder>(
    host: &S::Host,
    held: &Held<Rooms<S>>,
    channel: &str,
    seqs: Vec<u64>,
) -> Result<BTreeMap<u64, Option<Unsealed>>, Error> {
    let keys = held.keys(host);
    let device = keys.agreement().await?;
    let resource = Rooms::<S>::resource(channel);
    let rows = host.query(conversations_contract::ask::Sealed {
        resource: resource.clone(),
        seqs,
    });
    let wraps = host.query(conversations_contract::ask::Wraps {
        resource,
        devices: vec![device],
    });
    let (rows, wraps) = try_join(rows, wraps).await?;
    let epochs: BTreeSet<u64> = rows.iter().map(|row| row.epoch).collect();
    let mut opened = BTreeMap::new();
    for row in mine(device, &wraps).filter(|row| epochs.contains(&row.epoch)) {
        let (wrapped, at) = (row.wrapped.clone(), channel.to_owned());
        if let Some(key) = keys.unwrap(wrapped, at, row.epoch).await? {
            opened.insert(row.epoch, key);
        }
    }
    let said = |row: &SealedRow| (row.seq, open_row(&opened, channel, row));
    Ok(rows.iter().map(said).collect())
}

/// The posts this device opened before, by its own keys alone.
pub async fn kept<S: Holder>(
    host: &S::Host,
    slot: &Slot<S>,
    channel: &str,
    me: u64,
    seqs: &[u64],
) -> Result<BTreeMap<u64, Unsealed>, Error> {
    let held = ready(host, slot, me).await?;
    conversations_sealed::kept_posts::<Rooms<S>>(host, &held, channel, seqs).await
}

/// The posts at `seqs`, None for one this device cannot open, and whether the room's group moved past
/// what `seal` read: read the room again and ask those once more.
pub async fn shown<S: Holder>(
    host: &S::Host,
    seal: &Shared<S>,
    seqs: &[u64],
) -> Result<(Vec<Shown>, bool), Error> {
    let (slot, channel, me, reads_all) = {
        let seal = seal.borrow();
        let reads_all = seal.standing.joined && seal.standing.reads_all;
        (seal.slot.clone(), seal.channel.clone(), seal.me, reads_all)
    };
    let held = ready(host, &slot, me).await?;
    let opened = conversations_sealed::open_posts::<Rooms<S>>(host, &held, &channel, seqs).await?;
    let closed = |opened: &Opened| !matches!(opened, Opened::Said(_));
    let unopened: Vec<u64> = (opened.iter())
        .filter(|(_, opened)| closed(opened))
        .map(|(seq, _)| *seq)
        .collect();
    let mut old = match unopened.is_empty() {
        true => BTreeMap::new(),
        false => {
            let old = before_mls::<S>(host, &held, &channel, unopened).await;
            old.unwrap_or_else(|refusal| {
                host.log(&format!(
                    "sealed messages: {channel}'s from before MLS are not read: {refusal:?}"
                ));
                BTreeMap::new()
            })
        }
    };
    let mut behind = false;
    let shown = opened
        .into_iter()
        .map(|(seq, opened)| match (opened, old.remove(&seq)) {
            (Opened::Said(said), _) => (seq, Some(said)),
            (_, Some(said)) => (seq, said),
            (Opened::Later, None) => {
                behind |= reads_all;
                (seq, None)
            }
            (Opened::Unopenable, None) => (seq, None),
        });
    Ok((shown.collect(), behind))
}
