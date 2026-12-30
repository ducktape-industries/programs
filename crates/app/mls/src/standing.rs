//! What a device reads to share its account's key: the group and who waits to be in it, the commits and
//! welcomes it follows, and each secret as the others sealed it.
use ::program::{AccountNumber, Error, QueryCtx};
use mls_groups::Registry;
use store::KeyCodec;

use crate::devices::{PEOPLE, offers};
use crate::keys::{asks_at_most, newest};
use crate::registry::{Offered, recovery_words};
use crate::state::{AT_EPOCH, Epoch, KEYS, UNDER_LATER, WORDS};
use crate::{
    AccountKey, KeyGroup, KeyLeaf, Offering, PageRequest, PageResponse, SealedSecret, Seats,
    UnderLater, Version, WaitingWords, place,
};

pub(crate) fn epoch(ctx: &QueryCtx, account: AccountNumber) -> Result<Option<Epoch>, Error> {
    let place = place(account);
    let Some(group) = mls_groups::group(ctx, &place)? else {
        return Ok(None);
    };
    Ok(Some((mls_groups::generation(ctx, &place)?, group.epoch)))
}

fn seats(ctx: &QueryCtx, account: AccountNumber) -> Result<Option<Seats>, Error> {
    let place = place(account);
    let Some(group) = mls_groups::group(ctx, &place)? else {
        return Ok(None);
    };
    let seat = |leaf: Option<mls_groups::Leaf>| {
        let Some(leaf) = leaf else {
            return Ok(None);
        };
        let counts = offers(ctx, &leaf.device)? == Some((account, leaf.mls_signature_key));
        Ok(Some(KeyLeaf {
            device: leaf.device,
            mls_key: leaf.mls_signature_key,
            added: leaf.added,
            counts,
        }))
    };
    Ok(Some(Seats {
        generation: mls_groups::generation(ctx, &place)?,
        epoch: group.epoch,
        group_id: group.group_id,
        leaves: (group.leaves.into_iter().map(seat)).collect::<Result<_, Error>>()?,
    }))
}

pub(crate) fn group(ctx: &QueryCtx, account: AccountNumber) -> Result<KeyGroup, Error> {
    let mut devices = Vec::new();
    for device in Offered::devices_of(ctx, account)? {
        let offered = offers(ctx, &device)?.filter(|(to, _)| *to == account);
        if let Some((_, mls_key)) = offered {
            let program = &ctx.env().program;
            let has_one_time =
                mls_groups::has_one_time::<Offered>(ctx, program, &device, &mls_key)?;
            devices.push(Offering {
                device,
                mls_key,
                has_one_time,
            });
        }
    }
    Ok(KeyGroup {
        seats: seats(ctx, account)?,
        devices,
        newest: newest(ctx, account)?,
    })
}

pub(crate) fn packages(ctx: &QueryCtx, devices: &[Vec<u8>]) -> Result<Vec<Option<Vec<u8>>>, Error> {
    asks_at_most(devices.len())?;
    let program = &ctx.env().program;
    let offered = mls_groups::key_packages::<Offered>(ctx, program, devices, PEOPLE)?;
    Ok(offered.into_iter().map(|(_, package)| package).collect())
}

pub(crate) fn at_epoch(
    ctx: &QueryCtx,
    account: AccountNumber,
    at: Epoch,
) -> Result<Vec<SealedSecret>, Error> {
    let rows = AT_EPOCH.scan(ctx, AT_EPOCH.prefix_of(&(account, at)))?;
    let secrets = rows
        .into_iter()
        .map(|((_, _, version, device), sealed)| SealedSecret {
            version,
            device,
            sealed,
        });
    Ok(secrets.collect())
}

/// A page of a table's rows under `head`, the last first.
fn newest_first<K: KeyCodec, V: store::Row, H: KeyCodec>(
    ctx: &QueryCtx,
    table: &store::Map<K, V>,
    head: &H,
    page: &PageRequest,
) -> Result<PageResponse<(K, V::Value)>, Error> {
    let listing = page.listing(ctx, table.key(head))?;
    let mut rows = table.prefix_of(head).reverse();
    if let Some(after) = listing.after() {
        rows.end = Some(after.to_vec());
    }
    let rows = table.scan(ctx, rows.limit(listing.limit().saturating_add(1)))?;
    let keyed = rows
        .into_iter()
        .map(|(key, row)| (table.key(&key), (key, row)));
    Ok(listing.reply_descending(keyed))
}

pub(crate) fn versions(
    ctx: &QueryCtx,
    account: AccountNumber,
    page: &PageRequest,
) -> Result<PageResponse<Version>, Error> {
    let listed = newest_first(ctx, &KEYS, &account, page)?;
    listed.try_map(|((_, version), kept)| {
        let under = UNDER_LATER.scan(ctx, UNDER_LATER.prefix_of(&(account, version)))?;
        let under = under
            .into_iter()
            .map(|((_, _, later, device), sealed)| UnderLater {
                later,
                device,
                sealed,
            });
        Ok(Version {
            key: AccountKey {
                version,
                scheme: kept.scheme,
                public: kept.public,
            },
            under: under.collect(),
        })
    })
}

pub(crate) fn words(
    ctx: &QueryCtx,
    words: Vec<u8>,
    account: AccountNumber,
    page: &PageRequest,
) -> Result<PageResponse<SealedSecret>, Error> {
    let copies = newest_first(ctx, &WORDS, &(account, words), page)?;
    Ok(
        copies.map(|((_, _, version, device), sealed)| SealedSecret {
            version,
            device,
            sealed,
        }),
    )
}

pub(crate) fn words_to_seal(
    ctx: &QueryCtx,
    account: AccountNumber,
    device: Vec<u8>,
    page: PageRequest,
) -> Result<PageResponse<WaitingWords>, Error> {
    let kept = recovery_words(ctx, account, page)?;
    let live = newest(ctx, account)?.filter(|newest| newest.is_live);
    Ok(kept.filter_map(|kept| {
        let version = live?.version;
        let copy = (account, kept.key.clone(), version, device.clone());
        (!WORDS.has(ctx, &copy)).then_some(WaitingWords {
            words: kept.key,
            scheme: kept.scheme,
            sealing_key: kept.sealing_key,
        })
    }))
}
