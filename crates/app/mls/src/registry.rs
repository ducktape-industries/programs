//! What the network's accounts program says of an account, asked each time an answer rests on it, and
//! what `mls-groups` reads of the devices that offered themselves here.
use ::program::{AccountNumber, Error, ProgramId, QueryCtx, code};
use identity_role::{RecoveryKey, Reference, ask};
use mls_groups::{AccountLeaf, Asked, DeviceKind, Entered, Offers, Registry};
use store::{PageRequest, PageResponse};

use crate::state::DEVICES;

pub(crate) struct Offered;

impl Registry for Offered {
    const OFFERS: Offers = Offers::OneProgram;

    fn entered(ctx: &QueryCtx, _: &ProgramId, key: &[u8]) -> Result<Option<Entered>, Error> {
        let device = DEVICES.get(ctx, &key.to_vec())?;
        Ok(device.map(|device| Entered {
            account: device.account,
            kind: DeviceKind::Person,
            mls_signature_key: device.mls_key,
        }))
    }

    fn acts_as(ctx: &QueryCtx, key: &[u8]) -> Result<Option<AccountNumber>, Error> {
        Asked::acts_as(ctx, key)
    }

    fn holds_keys(ctx: &QueryCtx, account: AccountNumber) -> Result<bool, Error> {
        let known = identity_role::known(ctx, account)?;
        Ok(known
            .and_then(|known| known.nature())
            .is_some_and(|nature| nature.has_devices()))
    }

    fn devices_of(ctx: &QueryCtx, account: AccountNumber) -> Result<Vec<Vec<u8>>, Error> {
        let found = ctx.ask_role(ask::Get { number: account })?;
        let keys = found.iter().flat_map(|account| account.keys());
        Ok(keys.map(|key| key.key.clone()).collect())
    }

    fn account_leaves(
        _: &QueryCtx,
        _: &ProgramId,
        accounts: &[AccountNumber],
        _: &[u8],
    ) -> Result<Vec<Option<AccountLeaf>>, Error> {
        Ok(vec![None; accounts.len()])
    }

    fn departures(ctx: &QueryCtx, accounts: &[AccountNumber]) -> Result<Vec<u64>, Error> {
        keys_gone(ctx, accounts)
    }
}

/// How many keys each account had and has no more, in their order.
pub(crate) fn keys_gone(ctx: &QueryCtx, accounts: &[AccountNumber]) -> Result<Vec<u64>, Error> {
    let are = accounts.iter().copied().map(Reference::Account).collect();
    let known = ctx.ask_role(ask::Who { are })?;
    let read = known.into_iter().map(|one| one.and_then(|one| one.read()));
    Ok(read
        .map(|one| one.map_or(0, |one| one.departures))
        .collect())
}

pub(crate) fn keys_gone_of(ctx: &QueryCtx, account: AccountNumber) -> Result<u64, Error> {
    Ok(keys_gone(ctx, &[account])?.into_iter().sum())
}

/// The account's recovery words that may open its key; none where the network's accounts have no words.
pub(crate) fn recovery_words(
    ctx: &QueryCtx,
    account: AccountNumber,
    page: PageRequest,
) -> Result<PageResponse<RecoveryKey>, Error> {
    match ctx.ask_role(ask::RecoveryKeys { account, page }) {
        Err(refused) if refused.code == code::UNSUPPORTED => Ok(PageResponse {
            height: ctx.env().height,
            items: Vec::new(),
            next: None,
        }),
        answered => answered,
    }
}
