//! The key each account's copies are sealed to. Any device of the account sets it, the account's MLS
//! key signs it, and it is good for as long as identity says that MLS key is the live one of the
//! account's device group.
use std::collections::BTreeMap;

use ::program::{AccountNumber, Error, ExecCtx, ProgramId, QueryCtx, Scheme, invalid, wrong_state};
use identity_contract::{AccountMlsKey, Query as Identity, Reply as Identitys};

use crate::state::{KEYS, KeyRow, NAMES};
use crate::{KEY_NAMESPACE, SEALING_KEY, SealingKey, key_statement, waiting};

/// The name this program's device groups are kept under in identity.
pub(crate) fn kept_as(ctx: &QueryCtx) -> Result<ProgramId, Error> {
    NAMES.stored(ctx, &ctx.env().program)
}

fn live(ctx: &QueryCtx, account: AccountNumber) -> Result<Option<AccountMlsKey>, Error> {
    let asked = Identity::DeviceGroup {
        program: kept_as(ctx)?,
        account,
    };
    match ctx.query(identity_contract::PROGRAM, &asked)? {
        Identitys::DeviceGroup(group) => Ok(group
            .and_then(|group| group.account_key)
            .filter(|key| !key.retired)),
        _ => Err(invalid("identity answered DeviceGroup with another reply")),
    }
}

fn is_signed(ctx: &QueryCtx, account: AccountNumber, key: &SealingKey) -> Result<bool, Error> {
    let statement = key_statement(&ctx.env().chain_id, &kept_as(ctx)?, account, &key.public);
    ctx.verify(
        Scheme::Ed25519,
        key.account_key,
        KEY_NAMESPACE,
        statement,
        key.signature.clone(),
    )
}

pub(crate) fn set(ctx: &ExecCtx, key: SealingKey) -> Result<(), Error> {
    let account = ctx.sender_account()?;
    if key.public.len() != SEALING_KEY {
        return Err(invalid(format!(
            "a sealing key is an X-Wing public key of {SEALING_KEY} bytes"
        )));
    }
    let live = live(ctx, account)?.filter(|live| live.mls_signature_key == key.account_key);
    let Some(live) = live else {
        return Err(wrong_state(format!(
            "account_key is not the live MLS key of account {account}'s device group for this program: identity's DeviceGroup answers it under the name KeptAs gives"
        )));
    };
    if !is_signed(ctx, account, &key)? {
        return Err(invalid(
            "signature is not account_key's over key_statement of this network, KeptAs, this account and public",
        ));
    }
    let row = KeyRow {
        key,
        generation: live.generation,
    };
    if KEYS.get(ctx, &account)?.as_ref() == Some(&row) {
        return Ok(());
    }
    KEYS.put(ctx, &account, &row);
    waiting::tell_soon(ctx, account)
}

/// Whether devices of the account can come to share a key: a person's can, and an agent's once it
/// has a signing key of its own.
pub(crate) fn may_come(ctx: &QueryCtx, account: AccountNumber) -> Result<bool, Error> {
    let asked = Identity::Get { number: account };
    match ctx.query(identity_contract::PROGRAM, &asked)? {
        Identitys::Account(found) => Ok(found.is_some_and(|found| {
            let signs_itself = !found.keys().is_empty();
            let has_devices = found.being().is_some_and(|being| being.has_devices());
            signs_itself & has_devices
        })),
        _ => Err(invalid("identity answered Get with another reply")),
    }
}

/// The keys of those of `accounts` that a value may be sealed to now.
pub(crate) fn of_accounts(
    ctx: &QueryCtx,
    accounts: &[AccountNumber],
) -> Result<BTreeMap<AccountNumber, KeyRow>, Error> {
    let asked = Identity::AccountLeaves {
        program: kept_as(ctx)?,
        accounts: accounts.to_vec(),
        device: Vec::new(),
    };
    let leaves = match ctx.query(identity_contract::PROGRAM, &asked)? {
        Identitys::AccountLeaves(leaves) => leaves,
        _ => {
            return Err(invalid(
                "identity answered AccountLeaves with another reply",
            ));
        }
    };
    let mut keys = BTreeMap::new();
    for (account, leaf) in accounts.iter().zip(leaves) {
        let live = leaf.and_then(|leaf| leaf.mls_signature_key);
        let row = KEYS.get(ctx, account)?;
        let row = row.filter(|row| live == Some(row.key.account_key));
        keys.extend(row.map(|row| (*account, row)));
    }
    Ok(keys)
}

pub(crate) fn answered(
    ctx: &QueryCtx,
    accounts: &[AccountNumber],
) -> Result<Vec<Option<SealingKey>>, Error> {
    let keys = of_accounts(ctx, accounts)?;
    let key = |account| keys.get(account).map(|row| row.key.clone());
    Ok(accounts.iter().map(key).collect())
}
