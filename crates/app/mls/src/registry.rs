//! What identity says of an account, asked each time an answer rests on it, and what `mls-groups` reads
//! of the devices that offered themselves here.
use ::program::{AccountNumber, Error, ProgramId, QueryCtx, unexpected_reply};
use identity_contract::{AccountLeaf, DeviceKind, Query, RecoveryKey, Reply};
use mls_groups::{Asked, Entered, Offers, Registry};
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
        let asked = Query::Being { number: account };
        ask(ctx, &asked, |identity, reply| match reply {
            Reply::Being(being) => Ok(being.is_some_and(|being| being.has_devices())),
            other => Err(unexpected_reply(identity, "Being", &other)),
        })
    }

    fn devices_of(ctx: &QueryCtx, account: AccountNumber) -> Result<Vec<Vec<u8>>, Error> {
        let asked = Query::Get { number: account };
        ask(ctx, &asked, |identity, reply| match reply {
            Reply::Account(found) => {
                let keys = found.iter().flat_map(|account| account.keys());
                Ok(keys.map(|key| key.key.clone()).collect())
            }
            other => Err(unexpected_reply(identity, "Account", &other)),
        })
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

fn ask<T>(
    ctx: &QueryCtx,
    asked: &Query,
    read: impl FnOnce(&ProgramId, Reply) -> Result<T, Error>,
) -> Result<T, Error> {
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    let reply = ctx.query::<Query, Reply>(&identity, asked)?;
    read(&identity, reply)
}

/// How many keys each account had and has no more, in their order.
pub(crate) fn keys_gone(ctx: &QueryCtx, accounts: &[AccountNumber]) -> Result<Vec<u64>, Error> {
    let asked = Query::KeysGone {
        accounts: accounts.to_vec(),
    };
    ask(ctx, &asked, |identity, reply| match reply {
        Reply::KeysGone(gone) if gone.len() == accounts.len() => Ok(gone),
        other => Err(unexpected_reply(identity, "KeysGone", &other)),
    })
}

pub(crate) fn keys_gone_of(ctx: &QueryCtx, account: AccountNumber) -> Result<u64, Error> {
    Ok(keys_gone(ctx, &[account])?.into_iter().sum())
}

pub(crate) fn recovery_words(
    ctx: &QueryCtx,
    account: AccountNumber,
    page: PageRequest,
) -> Result<PageResponse<RecoveryKey>, Error> {
    let asked = Query::RecoveryKeys { account, page };
    ask(ctx, &asked, |identity, reply| match reply {
        Reply::RecoveryKeys(keys) => Ok(keys),
        other => Err(unexpected_reply(identity, "RecoveryKeys", &other)),
    })
}
