//! How a secret's value stands to each of its readers, and which copies an account's devices are to
//! seal: worked out as it is asked, from the copies, the sealing keys and identity's word on which
//! keys left, so nothing kept here can fall behind them.
use std::collections::BTreeSet;

use ::program::{AccountNumber, Error, ExecCtx, QueryCtx, invalid};
use identity_contract::{Query as Identity, Reply as Identitys};

use crate::copies::{current, row};
use crate::keys::{kept_as, of_accounts};
use crate::readers::{is_picked, reads_of};
use crate::state::{COPIES, CopyRow, Name, OWED_AT, READERS, SECRETS, Since, VALUES};
use crate::{
    CopyState, CurrentValue, OwedCopy, PageRequest, PageResponse, ReaderStanding, Standing, vault,
};

enum Among {
    Readers,
    TakenOff,
}

enum Whose {
    Own,
    Others,
}

fn accounts(
    ctx: &QueryCtx,
    name: &Name,
    value: Option<&CurrentValue>,
    page: &PageRequest,
) -> Result<PageResponse<AccountNumber>, Error> {
    let listing = page.listing(ctx, PageRequest::scope_of(&("standing", name)))?;
    let number = value.map(|value| value.number);
    let parts = [(0u8, Among::Readers), (1, Among::TakenOff)];
    listing.each(parts, |_, among, page| match among {
        Among::Readers => Ok(READERS
            .range_of(ctx, name, page)?
            .map(|(_, _, account)| account)),
        Among::TakenOff => {
            Ok(COPIES
                .range_of(ctx, name, page)?
                .filter_map(|((owner, _, account), row)| {
                    let reads = (account == owner) | is_picked(ctx, name, account);
                    let had_this = number == Some(row.value);
                    (had_this & !reads).then_some(account)
                }))
        }
    })
}

fn last_left(ctx: &QueryCtx, keys: Vec<(AccountNumber, u64)>) -> Result<Vec<Option<u64>>, Error> {
    let asked = Identity::LastLeft {
        program: kept_as(ctx)?,
        keys,
    };
    match ctx.query(identity_contract::PROGRAM, &asked)? {
        Identitys::LastLeft(heights) => Ok(heights),
        _ => Err(invalid("identity answered LastLeft with another reply")),
    }
}

/// Of each account, whether a key that could open what was sealed to it then has left it since.
pub(crate) fn keys_left(
    ctx: &QueryCtx,
    sealed: &[(AccountNumber, Since)],
) -> Result<BTreeSet<AccountNumber>, Error> {
    let asked = (sealed.iter())
        .map(|(account, since)| (*account, since.generation))
        .collect();
    let heights = last_left(ctx, asked)?;
    let left = sealed
        .iter()
        .zip(heights)
        .filter(|((_, since), height)| height.is_some_and(|height| height >= since.height));
    Ok(left.map(|((account, _), _)| *account).collect())
}

fn state(row: Option<&CopyRow>, live: Option<[u8; 32]>, reads: bool) -> CopyState {
    let sealed_under = row.and_then(|row| row.sealed.as_ref());
    match (sealed_under, live) {
        (Some(sealed), Some(live)) if sealed.account_key == live => CopyState::Opens,
        (Some(_), _) => CopyState::UnderEarlierKey,
        (None, _) if !reads => CopyState::TakenOff,
        (None, Some(_)) => CopyState::NoCopy,
        (None, None) => CopyState::NoKey,
    }
}

fn standings(
    ctx: &QueryCtx,
    name: &Name,
    value: &CurrentValue,
    accounts: Vec<AccountNumber>,
) -> Result<Vec<ReaderStanding>, Error> {
    let keys = of_accounts(ctx, &accounts)?;
    let mut rows = Vec::new();
    for account in accounts {
        rows.push((account, row(ctx, name, account, value.number)?));
    }
    let sealed: Vec<(AccountNumber, Since)> = (rows.iter())
        .filter_map(|(account, row)| row.as_ref().map(|row| (*account, row.since)))
        .collect();
    let left = keys_left(ctx, &sealed)?;
    let standing = |(account, row): (AccountNumber, Option<CopyRow>)| {
        let live = keys.get(&account).map(|row| row.key.account_key);
        let reads = (account == name.0) | is_picked(ctx, name, account);
        ReaderStanding {
            account,
            state: state(row.as_ref(), live, reads),
            key_left: left.contains(&account),
        }
    };
    Ok(rows.into_iter().map(standing).collect())
}

fn valueless(account: AccountNumber) -> ReaderStanding {
    ReaderStanding {
        account,
        state: CopyState::NoValue,
        key_left: false,
    }
}

pub(crate) fn standing(
    ctx: &QueryCtx,
    name: &Name,
    page: &PageRequest,
) -> Result<Option<Standing>, Error> {
    if !SECRETS.has(ctx, name) {
        return Ok(None);
    }
    let value = current(ctx, name)?;
    let mut read = accounts(ctx, name, value.as_ref(), page)?;
    let mut asked = vec![name.0];
    asked.append(&mut read.items);
    let mut each = match &value {
        Some(value) => standings(ctx, name, value, asked)?,
        None => asked.into_iter().map(valueless).collect(),
    };
    let owner = each.remove(0);
    Ok(Some(Standing {
        value,
        plain_on: vault::plain_on(ctx, name)?,
        owner,
        readers: PageResponse {
            height: read.height,
            items: each,
            next: read.next,
        },
    }))
}

/// Whether a copy that `reader` lacks under its live key could be sealed by a device that opens
/// `by`'s, and of which value.
fn owed(
    ctx: &QueryCtx,
    (name, reader): (Name, AccountNumber),
    by: AccountNumber,
    live: Option<[u8; 32]>,
) -> Result<Option<OwedCopy>, Error> {
    let (Some(value), Some(live)) = (VALUES.get(ctx, &name)?, live) else {
        return Ok(None);
    };
    let sealed = |account| {
        let row = row(ctx, &name, account, value.number)?;
        Ok::<_, Error>(row.and_then(|row| row.sealed))
    };
    let opens = sealed(by)?;
    let has = sealed(reader)?;
    let lacks_it = has.is_none_or(|has| has.account_key != live);
    let is_owed = opens.is_some() & lacks_it;
    Ok(is_owed.then_some(OwedCopy {
        owner: name.0,
        name: name.1,
        value: value.number,
        reader,
    }))
}

/// Something came to be owed to a reader of the account's secrets: whoever has paid all that `owed_by`
/// answered looks again.
pub(crate) fn owes_now(ctx: &ExecCtx, account: AccountNumber) {
    OWED_AT.put(ctx, &account, &ctx.env().height);
}

pub(crate) fn owed_by(
    ctx: &QueryCtx,
    account: AccountNumber,
    page: &PageRequest,
) -> Result<PageResponse<OwedCopy>, Error> {
    let listing = page.listing(ctx, PageRequest::scope_of(&("owed", account)))?;
    let parts = [(0u8, Whose::Own), (1, Whose::Others)];
    let read = |whose, page: &PageRequest| match whose {
        Whose::Own => Ok(reads_of(ctx, account, page)?.map(|name| (name, account))),
        Whose::Others => Ok::<_, Error>(
            (READERS.range_of(ctx, &account, page)?)
                .map(|(owner, name, reader)| ((owner, name), reader)),
        ),
    };
    listing.each(parts, |_, whose, page| {
        let read = read(whose, page)?;
        let readers: BTreeSet<AccountNumber> =
            read.items.iter().map(|(_, reader)| *reader).collect();
        let readers: Vec<AccountNumber> = readers.into_iter().collect();
        let keys = of_accounts(ctx, &readers)?;
        let owed = read.try_map(|(name, reader)| {
            let live = keys.get(&reader).map(|row| row.key.account_key);
            owed(ctx, (name, reader), account, live)
        })?;
        Ok(owed.filter_map(|owed| owed))
    })
}
