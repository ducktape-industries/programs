//! Which of an account's devices share its key: each offers itself, one that is in the group adds and
//! takes out the others, and whatever changes the group carries the key into the epoch it makes.
use std::collections::BTreeSet;

use ::program::{AccountNumber, Error, ExecCtx, QueryCtx, unauthorized, wrong_state};
use mls_groups::{Admits, Registry};

use crate::registry::Offered;
use crate::state::{DEVICES, Device, SigningKey};
use crate::{Carried, NextKey, keys, place};

pub(crate) const PEOPLE: Admits = Admits::People;

/// The sender's account and the device whose own key signed this.
pub(crate) fn here(ctx: &ExecCtx) -> Result<(AccountNumber, SigningKey), Error> {
    Ok((ctx.sender_account()?, ctx.env().signer()?))
}

/// The MLS key a device offers now, while its signing key is on the account it offered itself to.
pub(crate) fn offers(
    ctx: &QueryCtx,
    device: &[u8],
) -> Result<Option<(AccountNumber, [u8; 32])>, Error> {
    mls_groups::entry::<Offered>(ctx, device, &ctx.env().program, PEOPLE)
}

pub(crate) fn leaf_counts(
    ctx: &QueryCtx,
    account: AccountNumber,
    device: &[u8],
) -> Result<bool, Error> {
    let Some(group) = mls_groups::group(ctx, &place(account))? else {
        return Ok(false);
    };
    let offered = offers(ctx, device)?;
    Ok((group.leaves.iter().flatten())
        .filter(|leaf| leaf.device == device)
        .any(|leaf| offered == Some((leaf.account, leaf.mls_signature_key))))
}

pub(crate) fn offer(
    ctx: &ExecCtx,
    last_resort: Vec<u8>,
    key_packages: Vec<Vec<u8>>,
) -> Result<(), Error> {
    let (account, device) = here(ctx)?;
    if !Offered::holds_keys(ctx, account)? {
        return Err(unauthorized(format!(
            "account {account} is no person's and no agent's, so it has no devices to share a key among"
        )));
    }
    let program = ctx.env().program.clone();
    let offered = Device {
        account,
        mls_key: mls_groups::mls_key_of(&last_resort)?,
    };
    let before = DEVICES.get(ctx, &device)?;
    if before.is_some_and(|before| before != offered) {
        mls_groups::clear_key_packages::<Offered>(ctx, &program, &device)?;
    }
    DEVICES.put(ctx, &device, &offered);
    let last_resort = Some(last_resort);
    mls_groups::publish_key_packages::<Offered>(ctx, &program, key_packages, last_resort, PEOPLE)
}

fn has_offered(ctx: &ExecCtx) -> Result<AccountNumber, Error> {
    let (account, device) = here(ctx)?;
    match offers(ctx, &device)? {
        Some((to, _)) if to == account => Ok(account),
        _ => Err(wrong_state(
            "this device has made no offer to its account's others: Offer it first",
        )),
    }
}

pub(crate) fn found(ctx: &ExecCtx, generation: u64, key: NextKey) -> Result<(), Error> {
    let account = has_offered(ctx)?;
    let place = place(account);
    let stands = mls_groups::group(ctx, &place)?.is_some();
    let next = match stands {
        true => mls_groups::generation(ctx, &place)? + 1,
        false => 0,
    };
    if generation != next {
        return Err(wrong_state(format!(
            "the next group of account {account} is generation {next}: another device may have started one, so read Group again"
        )));
    }
    let program = ctx.env().program.clone();
    let group_id = abi::encode(&(&ctx.env().chain_id, &place));
    let readers = || Ok(vec![account]);
    match stands {
        true => mls_groups::restart::<Offered>(ctx, &place, &program, group_id, readers)?,
        false => mls_groups::found::<Offered>(ctx, &place, &program, group_id, readers)?,
    };
    keys::make(ctx, account, (generation, 0), key)
}

pub(crate) fn commit(
    ctx: &ExecCtx,
    commit: Vec<u8>,
    welcome: Option<Vec<u8>>,
    carried: Carried,
) -> Result<(), Error> {
    let account = has_offered(ctx)?;
    keys::fits(ctx, account, &carried)?;
    let place = place(account);
    let program = ctx.env().program.clone();
    let readers = || Ok(BTreeSet::from([account]));
    mls_groups::commit::<Offered>(ctx, &place, &program, readers, PEOPLE, commit, welcome)?;
    let generation = mls_groups::generation(ctx, &place)?;
    let epoch = mls_groups::group_of(ctx, &place)?.epoch;
    keys::carry(ctx, account, (generation, epoch), carried)
}
