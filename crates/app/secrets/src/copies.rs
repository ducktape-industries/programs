//! The copies of a secret's value, one a reader, each sealed on the device that put it to that
//! reader's key and kept as a blob nobody else opens. A new value takes the place of every copy at
//! once: only copies of the value VALUES names are answered, and the others go a page a block.
use std::collections::BTreeSet;

use ::program::{
    AccountNumber, BlobId, Error, ExecCtx, HashKind, QueryCtx, invalid, not_found, unauthorized,
    wrong_state,
};

use crate::following::PAGE;
use crate::noticed;
use crate::readers::may_read;
use crate::rules::stored;
use crate::state::{COPIES, CopyRow, KeyRow, NEXT_VALUE, Name, Reader, Sealed, Since, VALUES};
use crate::{
    COPY_KIND, CurrentValue, KeptCopy, MovedCopy, SealedCopy, UNNUMBERED, following, keys,
    standing, vault,
};

pub(crate) fn of(name: &Name, reader: AccountNumber) -> Reader {
    (name.0, name.1.clone(), reader)
}

/// The value a secret has, one a vault still keeps too.
pub(crate) fn current(ctx: &QueryCtx, name: &Name) -> Result<Option<CurrentValue>, Error> {
    let put = VALUES.get(ctx, name)?;
    let in_a_vault = || {
        let left = vault::value_left(ctx, name)?;
        Ok(left.map(|number| CurrentValue {
            number,
            put: None,
            was_in_vault: true,
        }))
    };
    match put {
        Some(value) => Ok(Some(value)),
        None => in_a_vault(),
    }
}

/// A reader's row of the value the secret has.
pub(crate) fn row(
    ctx: &QueryCtx,
    name: &Name,
    reader: AccountNumber,
    value: u64,
) -> Result<Option<CopyRow>, Error> {
    let row = COPIES.get(ctx, &of(name, reader))?;
    Ok(row.filter(|row| row.value == value))
}

pub(crate) fn copy(
    ctx: &QueryCtx,
    name: &Name,
    reader: AccountNumber,
) -> Result<Option<KeptCopy>, Error> {
    let Some(value) = VALUES.get(ctx, name)? else {
        return Ok(None);
    };
    let row = row(ctx, name, reader, value.number)?;
    Ok(row.and_then(|row| row.sealed).map(|sealed| KeptCopy {
        value: value.number,
        account_key: sealed.account_key,
        blob: sealed.blob,
        len: sealed.len,
    }))
}

fn blob_len(ctx: &QueryCtx, blob: BlobId) -> Result<u64, Error> {
    let named = abi::hex(blob.digest());
    match ctx.blob_stat(blob) {
        Some(held) if held.kind == COPY_KIND => Ok(held.len),
        Some(held) => Err(invalid(format!(
            "blob {named} is of kind {}, not {COPY_KIND}",
            held.kind
        ))),
        None => Err(not_found(format!(
            "the network holds no blob {named}: put a copy's bytes as a blob of kind {COPY_KIND} first"
        ))),
    }
}

/// The key each named reader's copy is sealed to, or why one of them cannot be brought.
fn checked(
    ctx: &QueryCtx,
    name: &Name,
    copies: &[(AccountNumber, [u8; 32])],
) -> Result<Vec<KeyRow>, Error> {
    let readers: Vec<AccountNumber> = copies.iter().map(|(reader, _)| *reader).collect();
    let named_once: BTreeSet<&AccountNumber> = readers.iter().collect();
    if named_once.len() != readers.len() {
        return Err(invalid("a reader has one copy: one is named twice"));
    }
    let mut keys = keys::of_accounts(ctx, &readers)?;
    let mut sealed_to = Vec::new();
    for (reader, account_key) in copies {
        if !may_read(ctx, name, *reader)? {
            return Err(wrong_state(format!(
                "account {reader} may not read this secret: Offer it to them first"
            )));
        }
        let key = keys.remove(reader);
        let key = key.filter(|row| row.key.account_key == *account_key);
        sealed_to.push(key.ok_or_else(|| {
            wrong_state(format!(
                "account {reader}'s copy is not sealed to the key it has now: ask Keys and seal it again"
            ))
        })?);
    }
    Ok(sealed_to)
}

/// The line a copy's blob is held on.
fn line(at: &Reader, value: u64, account_key: &[u8; 32]) -> Vec<u8> {
    let mut line = COPIES.key(at);
    line.extend(value.to_le_bytes());
    line.extend(account_key);
    line
}

fn release(ctx: &ExecCtx, at: &Reader, row: &CopyRow) {
    if let Some(sealed) = &row.sealed {
        ctx.blob_release_lines(line(at, row.value, &sealed.account_key));
    }
}

fn keep(
    ctx: &ExecCtx,
    at: Reader,
    value: u64,
    key: &KeyRow,
    (blob, len): (BlobId, u64),
) -> Result<(), Error> {
    let before = COPIES.get(ctx, &at)?;
    if let Some(before) = &before {
        release(ctx, &at, before);
    }
    let of_this_value = before.filter(|row| row.value == value);
    let now = Since {
        generation: key.generation,
        height: ctx.env().height,
    };
    let row = CopyRow {
        value,
        sealed: Some(Sealed {
            account_key: key.key.account_key,
            blob,
            len,
        }),
        since: of_this_value.map_or(now, |row| row.since),
    };
    COPIES.put(ctx, &at, &row);
    noticed::copy_came(ctx, &at)
}

fn bring(
    ctx: &ExecCtx,
    name: &Name,
    value: u64,
    copy: &SealedCopy,
    key: &KeyRow,
) -> Result<(), Error> {
    let at = of(name, copy.reader);
    let len = blob_len(ctx, copy.blob)?;
    ctx.blob_hold_on(copy.blob, line(&at, value, &copy.account_key))?;
    keep(ctx, at, value, key, (copy.blob, len))
}

fn named(copies: &[SealedCopy]) -> Vec<(AccountNumber, [u8; 32])> {
    let named = copies.iter().map(|copy| (copy.reader, copy.account_key));
    named.collect()
}

/// Every later copy is sealed from the owner's, so a value comes with one for an owner who could open
/// it. An agent on no signing key never can, and makes a value for others alone.
fn owner_opens_it(
    ctx: &QueryCtx,
    owner: AccountNumber,
    copies: &[SealedCopy],
) -> Result<(), Error> {
    if copies.iter().any(|copy| copy.reader == owner) {
        return Ok(());
    }
    match keys::may_come(ctx, owner)? {
        true => Err(wrong_state(format!(
            "the copies leave out account {owner}, whose secret it is: every later copy is sealed from the owner's. Where Keys answers null for it, a device of its opens Secrets first, or runs `ducktape-sealed secret start-again`"
        ))),
        false => Ok(()),
    }
}

pub(crate) fn put(
    ctx: &ExecCtx,
    name: Name,
    over: Option<u64>,
    copies: Vec<SealedCopy>,
) -> Result<(), Error> {
    stored(ctx, &name)?;
    let now = current(ctx, &name)?.map(|value| value.number);
    if now != over {
        return Err(wrong_state(format!(
            "the value of {} is number {now:?} and not {over:?}, the one this would take the place of: look at it again before you put another",
            name.1
        )));
    }
    if copies.is_empty() {
        return Err(invalid(
            "a value that nobody has a copy of is lost: bring at least one",
        ));
    }
    let sealed_to = checked(ctx, &name, &named(&copies))?;
    owner_opens_it(ctx, name.0, &copies)?;
    let number = NEXT_VALUE.get(ctx)?.unwrap_or(UNNUMBERED + 1);
    NEXT_VALUE.put(ctx, &(number + 1));
    let value = CurrentValue {
        number,
        put: Some(ctx.env().time),
        was_in_vault: false,
    };
    VALUES.put(ctx, &name, &value);
    vault::replaced(ctx, &name)?;
    for (copy, key) in copies.iter().zip(&sealed_to) {
        bring(ctx, &name, number, copy, key)?;
    }
    standing::owes_now(ctx, name.0);
    noticed::value_settled(ctx, &name)?;
    following::replaced(ctx, &name)
}

pub(crate) fn hand(
    ctx: &ExecCtx,
    name: Name,
    value: u64,
    copies: Vec<SealedCopy>,
) -> Result<(), Error> {
    let sender = ctx.sender_account()?;
    let is_for_itself = copies.iter().all(|copy| copy.reader == sender);
    let may_bring = is_for_itself | (sender == name.0);
    if !may_bring {
        return Err(unauthorized(format!(
            "account {sender} brings a copy of account {}'s secret for itself alone. {}",
            name.0,
            ctx.env().ask_to_sign("its owner", "this op")
        )));
    }
    let now = VALUES.get(ctx, &name)?.map(|value| value.number);
    if now != Some(value) {
        return Err(wrong_state(format!(
            "value {value} is not the one account {}'s secret {} has now: open that one and seal it instead",
            name.0, name.1
        )));
    }
    let sealed_to = checked(ctx, &name, &named(&copies))?;
    for (copy, key) in copies.iter().zip(&sealed_to) {
        let kept = row(ctx, &name, copy.reader, value)?.and_then(|row| row.sealed);
        let is_there = kept.is_some_and(|kept| kept.account_key == copy.account_key);
        if !is_there {
            bring(ctx, &name, value, copy, key)?;
        }
    }
    Ok(())
}

/// Whether the reader has a copy of this value, under whichever of its keys.
pub(crate) fn has_one(
    ctx: &QueryCtx,
    name: &Name,
    reader: AccountNumber,
    value: u64,
) -> Result<bool, Error> {
    let row = row(ctx, name, reader, value)?;
    Ok(row.is_some_and(|row| row.sealed.is_some()))
}

/// Takes in copies of a value a vault kept, which its node sealed to some of its readers.
pub(crate) fn moved_in(
    ctx: &ExecCtx,
    name: &Name,
    value: u64,
    copies: Vec<MovedCopy>,
) -> Result<(), Error> {
    if copies.is_empty() {
        return Err(invalid(
            "a value moves out of a vault with a copy for one of its readers at least",
        ));
    }
    let named: Vec<_> = (copies.iter())
        .map(|copy| (copy.reader, copy.account_key))
        .collect();
    let sealed_to = checked(ctx, name, &named)?;
    let moved = CurrentValue {
        number: value,
        put: None,
        was_in_vault: true,
    };
    VALUES.put(ctx, name, &moved);
    for (copy, key) in copies.into_iter().zip(&sealed_to) {
        if has_one(ctx, name, copy.reader, value)? {
            continue;
        }
        let at = of(name, copy.reader);
        let len = copy.sealed.len() as u64;
        let line = line(&at, value, &copy.account_key);
        let blob = ctx.blob_put_on(HashKind::Sha256, COPY_KIND, copy.sealed, line)?;
        keep(ctx, at, value, key, (blob, len))?;
    }
    standing::owes_now(ctx, name.0);
    Ok(())
}

/// Lets go of a reader's copy. That it had one of the value the secret has stays known.
pub(crate) fn taken_off(ctx: &ExecCtx, name: &Name, reader: AccountNumber) -> Result<(), Error> {
    let at = of(name, reader);
    let Some(row) = COPIES.get(ctx, &at)? else {
        return Ok(());
    };
    release(ctx, &at, &row);
    let value = VALUES.get(ctx, name)?.map(|value| value.number);
    match value == Some(row.value) {
        true => COPIES.put(
            ctx,
            &at,
            &CopyRow {
                sealed: None,
                ..row
            },
        ),
        false => COPIES.remove(ctx, &at),
    }
    Ok(())
}

/// How far a secret's copies have followed what became of it.
pub(crate) enum Went {
    Through(AccountNumber),
    All,
}

/// Lets the next page of copies go, save those of the value the secret has.
pub(crate) fn let_go_page(
    ctx: &ExecCtx,
    name: &Name,
    through: Option<AccountNumber>,
) -> Result<Went, Error> {
    let kept = VALUES.get(ctx, name)?.map(|value| value.number);
    let mut page = COPIES.prefix_of(name).limit(PAGE);
    if let Some(reader) = through {
        page = page.after(COPIES.key(&of(name, reader)));
    }
    let rows = COPIES.scan(ctx, page)?;
    let went = match rows.last() {
        Some(((_, _, last), _)) if rows.len() as u64 == PAGE => Went::Through(*last),
        _ => Went::All,
    };
    for (at, row) in rows {
        if kept != Some(row.value) {
            release(ctx, &at, &row);
            COPIES.remove(ctx, &at);
        }
    }
    Ok(went)
}
