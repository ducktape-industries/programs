//! A sealed room's posts opened: by its group and the archive behind it, and what was posted before
//! MLS by the wraps each device was given.
use std::collections::BTreeMap;

use chat_contract::Principal;
use conversations_contract::{Block, SealedRow, WrapRow};
use conversations_sealed::{Client, Opened};
use error::Error;
use mls_keys::Store;
use mls_view::{Device, ready};

use crate::{Holder, Rooms, Shared, Slot};

pub type Shown = (u64, Option<Vec<Block>>);

pub(crate) fn mine(device: [u8; 32], wraps: &[WrapRow]) -> impl Iterator<Item = &WrapRow> {
    (wraps.iter()).filter(move |row| row.device == device && !row.unopenable)
}

pub(crate) fn open_row(
    keys: &BTreeMap<u64, [u8; 32]>,
    channel: &str,
    row: &SealedRow,
) -> Option<Vec<Block>> {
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

/// The posts this device opened before, by its own keys alone.
pub async fn kept<S: Holder>(
    host: &S::Host,
    slot: &Slot<S>,
    channel: &str,
    me: u64,
    seqs: &[u64],
) -> Result<BTreeMap<u64, Vec<Block>>, Error> {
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
    let (slot, channel, me, keys, reads_all) = {
        let seal = seal.borrow();
        let held = (seal.slot.clone(), seal.channel.clone(), seal.me);
        (
            held.0,
            held.1,
            held.2,
            seal.keys.clone(),
            seal.standing.joined && seal.standing.reads_all,
        )
    };
    let held = ready(host, &slot, me).await?;
    let opened = conversations_sealed::open_posts::<Rooms<S>>(host, &held, &channel, seqs).await?;
    let closed = |opened: &Opened| !matches!(opened, Opened::Blocks(_));
    let unopened: Vec<u64> = (opened.iter())
        .filter(|(_, opened)| closed(opened))
        .map(|(seq, _)| *seq)
        .collect();
    let old = match unopened.is_empty() {
        true => Vec::new(),
        false => {
            let asked = conversations_contract::ask::Sealed {
                resource: Rooms::<S>::resource(&channel),
                seqs: unopened,
            };
            host.query(asked).await.unwrap_or_else(|refusal| {
                host.log(&format!(
                    "sealed messages: {channel}'s from before MLS are not read: {refusal:?}"
                ));
                Vec::new()
            })
        }
    };
    let mut behind = false;
    let shown = opened.into_iter().map(|(seq, opened)| {
        let before_mls = old.iter().find(|row| row.seq == seq);
        match (opened, before_mls) {
            (Opened::Blocks(blocks), _) => (seq, Some(blocks)),
            (_, Some(row)) => (seq, open_row(&keys, &channel, row)),
            (Opened::Later, None) => {
                behind |= reads_all;
                (seq, None)
            }
            (Opened::Unopenable, None) => (seq, None),
        }
    });
    Ok((shown.collect(), behind))
}
