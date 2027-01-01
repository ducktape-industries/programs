//! A passkey or published recovery key agrees with whatever its device takes off. Older readers count every
//! entry of LET_IN as that agreement. An ordinary consent stays separate: only if the consenting key publishes
//! later does it agree, and only for the same stay of both keys on the account.
use ::program::{Error, ExecCtx, QueryCtx};
use store::Map;

use crate::rules::generation;
use crate::{AccountNumber, Key};

type Admission = (AccountNumber, Vec<u8>);
type Consent = (Vec<u8>, u64, u64);

pub(crate) const LET_IN: Map<Admission, Vec<u8>> = Map::new("let-in-by/");
pub(crate) const CONSENTED_BY: Map<Admission, Consent> = Map::new("consented-by/");

pub(crate) fn note(
    ctx: &ExecCtx,
    account: AccountNumber,
    key: &Vec<u8>,
    consenting: &Key,
) -> Result<(), Error> {
    let at = (account, key.clone());
    let by = &consenting.key;
    let passkey = crate::is_a_passkey(consenting.scheme, consenting.label.as_deref());
    let published = crate::recovery::KEYS.has(ctx, &(account, by.clone()));
    let agrees = passkey || published;
    if agrees {
        LET_IN.put(ctx, &at, by);
    } else {
        let consent = (by.clone(), generation(ctx, by)?, generation(ctx, key)?);
        CONSENTED_BY.put(ctx, &at, &consent);
    }
    Ok(())
}

pub(crate) fn agrees_with(
    ctx: &QueryCtx,
    account: AccountNumber,
    key: &[u8],
) -> Result<Option<Vec<u8>>, Error> {
    let at = (account, key.to_vec());
    if let Some(by) = LET_IN.get(ctx, &at)? {
        return Ok(Some(by));
    }
    let Some((by, consenting, admitted)) = CONSENTED_BY.get(ctx, &at)? else {
        return Ok(None);
    };
    if !crate::recovery::KEYS.has(ctx, &(account, by.clone())) {
        return Ok(None);
    }
    let same_stay = generation(ctx, &by)? == consenting && generation(ctx, &at.1)? == admitted;
    Ok(same_stay.then_some(by))
}

pub(crate) fn forget(ctx: &ExecCtx, account: AccountNumber, gone: &[u8]) -> Result<(), Error> {
    for (at, by) in LET_IN.scan(ctx, LET_IN.prefix_of(&account))? {
        let is_over = at.1 == gone || by == gone;
        if is_over {
            LET_IN.remove(ctx, &at);
        }
    }
    for (at, (by, _, _)) in CONSENTED_BY.scan(ctx, CONSENTED_BY.prefix_of(&account))? {
        let is_over = at.1 == gone || by == gone;
        if is_over {
            CONSENTED_BY.remove(ctx, &at);
        }
    }
    Ok(())
}
