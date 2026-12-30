//! Which key let a key in, kept where nobody could press for that one: recovery words and a passkey let
//! a device in and act through none. So they agree with whatever that device takes off, for as long as
//! both are on the account.
use ::program::{Error, ExecCtx, QueryCtx, Scheme};
use store::Map;

use crate::{AccountNumber, Key};

pub(crate) const LET_IN: Map<(AccountNumber, Vec<u8>), Vec<u8>> = Map::new("let-in-by/");

fn acts_through_no_device(ctx: &QueryCtx, account: AccountNumber, held: &Key) -> bool {
    let is_a_passkey = held.scheme == Scheme::Secp256r1;
    is_a_passkey || crate::recovery::KEYS.has(ctx, &(account, held.key.clone()))
}

pub(crate) fn note(ctx: &ExecCtx, account: AccountNumber, key: &[u8], consenting: &Key) {
    if acts_through_no_device(ctx, account, consenting) {
        LET_IN.put(ctx, &(account, key.to_vec()), &consenting.key);
    }
}

pub(crate) fn agrees_with(
    ctx: &QueryCtx,
    account: AccountNumber,
    key: &[u8],
) -> Result<Option<Vec<u8>>, Error> {
    LET_IN.get(ctx, &(account, key.to_vec()))
}

pub(crate) fn forget(ctx: &ExecCtx, account: AccountNumber, gone: &[u8]) -> Result<(), Error> {
    for (at, by) in LET_IN.scan(ctx, LET_IN.prefix_of(&account))? {
        let is_over = at.1 == gone || by == gone;
        if is_over {
            LET_IN.remove(ctx, &at);
        }
    }
    Ok(())
}
