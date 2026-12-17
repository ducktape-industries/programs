//! The device groups and account keys conversations kept before identity owned them: what an
//! account's leaves stand on until one of its devices founds its group in identity, and only while
//! identity counts no departure for it. Frozen rows, read here and never written again.
use std::collections::BTreeMap;

use ::program::{Error, ProgramId, QueryCtx, wrong_state};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use mls_groups::{Asked, Group, Offers, Registry};
use serde::{Deserialize, Serialize};
use store::{Item, Map};

use crate::AccountNumber;
use crate::state::{ARCHIVE_CHAINS, DEVICE_GENERATIONS};

pub const ACCOUNT_KEYS: Map<(String, AccountNumber), AccountKey> = Map::new("mls-account-key/");
pub const ACCOUNT_UPLOADS: Map<(String, AccountNumber, u64), (u64, Vec<u8>)> =
    Map::new("mls-account-upload/");
pub const SWEPT: Item<Swept> = Item::new("mls-swept");

#[derive(BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Swept {
    pub seq: u64,
    pub after_room: Option<String>,
}

#[derive(
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    Serialize,
    Deserialize,
    Debug,
    Clone,
    PartialEq,
    Eq,
)]
pub struct AccountKey {
    pub devices: String,
    pub epoch: u64,
    pub mls_signature_key: [u8; 32],
    pub sealed: Vec<u8>,
    pub uploads: u64,
    pub retired: bool,
}

pub(crate) struct Legacy;

impl Registry for Legacy {
    const OFFERS: Offers = Offers::OneProgram;

    fn device(ctx: &QueryCtx, key: &[u8]) -> Result<Option<::identity::Device>, Error> {
        Asked::device(ctx, key)
    }

    fn acts_as(ctx: &QueryCtx, key: &[u8]) -> Result<Option<AccountNumber>, Error> {
        Asked::acts_as(ctx, key)
    }

    fn is_person(ctx: &QueryCtx, account: AccountNumber) -> Result<bool, Error> {
        Asked::is_person(ctx, account)
    }

    fn devices_of(ctx: &QueryCtx, account: AccountNumber) -> Result<Vec<Vec<u8>>, Error> {
        Asked::devices_of(ctx, account)
    }

    fn account_leaves(
        ctx: &QueryCtx,
        program: &ProgramId,
        accounts: &[AccountNumber],
        device: &[u8],
    ) -> Result<Vec<Option<::identity::AccountLeaf>>, Error> {
        let answered = Asked::account_leaves(ctx, program, accounts, device)?;
        let unmoved: Vec<AccountNumber> = (accounts.iter().zip(&answered))
            .filter(|(_, moved)| moved.is_none())
            .map(|(account, _)| *account)
            .collect();
        let departed: BTreeMap<AccountNumber, u64> =
            mls_groups::departures::<Asked>(ctx, &unmoved)?
                .into_iter()
                .collect();
        let mut leaves = Vec::with_capacity(answered.len());
        for (account, moved) in accounts.iter().zip(answered) {
            leaves.push(match moved {
                Some(leaf) => Some(leaf),
                None => {
                    let departed = departed.get(account).copied().unwrap_or(0);
                    leaf(ctx, program, *account, device, departed)?
                }
            });
        }
        Ok(leaves)
    }

    fn departures(ctx: &QueryCtx, accounts: &[AccountNumber]) -> Result<Vec<u64>, Error> {
        Asked::departures(ctx, accounts)
    }
}

fn leaf(
    ctx: &QueryCtx,
    program: &ProgramId,
    account: AccountNumber,
    device: &[u8],
    departed: u64,
) -> Result<Option<::identity::AccountLeaf>, Error> {
    let Some((generation, kept)) = device_group(ctx, program, account)? else {
        return Ok(None);
    };
    let devices = devices_key(program, account, generation);
    let row = ACCOUNT_KEYS.get(ctx, &(program.clone(), account))?;
    let kept_live = row.filter(|row| row.devices == devices && !row.retired);
    let live = kept_live.filter(|_| departed == 0);
    let acts = (kept.leaves.iter().flatten())
        .any(|leaf| leaf.device == device && leaf.account == account && !leaf.rejoining);
    Ok(Some(::identity::AccountLeaf {
        generation,
        epoch: kept.epoch,
        behind: kept.behind,
        mls_signature_key: live.map(|row| row.mls_signature_key),
        acts,
    }))
}

pub(crate) fn moved(now: &str) -> Error {
    wrong_state(format!(
        "an account's device group and its account key are identity's: send identity {now}"
    ))
}

fn devices_base(program: &str, account: AccountNumber) -> String {
    format!("devices/{program}/{account}")
}

pub(crate) fn devices_key(program: &str, account: AccountNumber, generation: u64) -> String {
    format!("devices/{program}/{account}/{generation}")
}

pub(crate) fn device_group(
    ctx: &QueryCtx,
    program: &str,
    account: AccountNumber,
) -> Result<Option<(u64, Group)>, Error> {
    let Some(generation) = DEVICE_GENERATIONS.get(ctx, &devices_base(program, account))? else {
        return Ok(None);
    };
    let key = devices_key(program, account, generation);
    Ok(mls_groups::group(ctx, &key)?.map(|group| (generation, group)))
}

pub(crate) fn archive_chain(
    ctx: &QueryCtx,
    key: String,
    from: u64,
    limit: u32,
) -> Result<Vec<(u64, Vec<u8>)>, Error> {
    let mut range = ARCHIVE_CHAINS.prefix_of(&key);
    range.start = ARCHIVE_CHAINS.key(&(key, from));
    let range = range.limit(u64::from(limit.max(1)));
    Ok(ARCHIVE_CHAINS
        .scan(ctx, range)?
        .into_iter()
        .map(|((_, epoch), sealed)| (epoch, sealed))
        .collect())
}

pub(crate) fn account_key(
    ctx: &QueryCtx,
    program: &str,
    account: AccountNumber,
) -> Result<Option<AccountKey>, Error> {
    ACCOUNT_KEYS.get(ctx, &(program.to_owned(), account))
}

pub(crate) fn account_uploads(
    ctx: &QueryCtx,
    program: &str,
    account: AccountNumber,
    from: u64,
    limit: u32,
) -> Result<Vec<(u64, u64, Vec<u8>)>, Error> {
    let mut range = ACCOUNT_UPLOADS.prefix_of(&(program.to_owned(), account));
    range.start = ACCOUNT_UPLOADS.key(&(program.to_owned(), account, from));
    let range = range.limit(u64::from(limit.max(1)));
    let rows = ACCOUNT_UPLOADS.scan(ctx, range)?.into_iter();
    Ok(rows
        .map(|((_, _, n), (epoch, upload))| (n, epoch, upload))
        .collect())
}
