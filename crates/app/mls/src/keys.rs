//! The versions of an account's key: which one stands, by how many of the account's keys were gone as it
//! was made and how many are now, how the next is made, and where the secret of each is sealed.
use ::program::{
    AccountNumber, Error, ExecCtx, QueryCtx, invalid, not_found, unauthorized, wrong_state,
};
use store::PageRequest;

use crate::devices::{here, leaf_counts};
use crate::registry::{keys_gone, keys_gone_of, recovery_words};
use crate::state::{AT_EPOCH, Epoch, KEYS, KeyRow, NEWEST, UNDER_LATER, WORDS};
use crate::{AccountKey, Carried, MOST_ASKED, Newest, NextKey, Stand, Under, hearing};

const WORDS_PAGE: u64 = 20;

pub(crate) fn asks_at_most(many: usize) -> Result<(), Error> {
    match many <= MOST_ASKED {
        true => Ok(()),
        false => Err(invalid(format!(
            "this asks of {many}: ask of {MOST_ASKED} at most, and of the rest in another query"
        ))),
    }
}

pub(crate) fn row(ctx: &QueryCtx, account: AccountNumber, version: u32) -> Result<KeyRow, Error> {
    (KEYS.get(ctx, &(account, version))?)
        .ok_or_else(|| not_found(format!("account {account} has no key of version {version}")))
}

pub(crate) fn newest(ctx: &QueryCtx, account: AccountNumber) -> Result<Option<Newest>, Error> {
    let Some(version) = NEWEST.get(ctx, &account)? else {
        return Ok(None);
    };
    let is_live = row(ctx, account, version)?.gone == keys_gone_of(ctx, account)?;
    Ok(Some(Newest { version, is_live }))
}

pub(crate) fn answered(
    ctx: &QueryCtx,
    accounts: &[AccountNumber],
) -> Result<Vec<Option<AccountKey>>, Error> {
    asks_at_most(accounts.len())?;
    let gone = keys_gone(ctx, accounts)?;
    let live = |(account, gone): (&AccountNumber, u64)| {
        let Some(version) = NEWEST.get(ctx, account)? else {
            return Ok(None);
        };
        let kept = row(ctx, *account, version)?;
        Ok((kept.gone == gone).then_some(AccountKey {
            version,
            scheme: kept.scheme,
            public: kept.public,
        }))
    };
    accounts.iter().zip(gone).map(live).collect()
}

pub(crate) fn stand(ctx: &QueryCtx, keys: &[(AccountNumber, u32)]) -> Result<Vec<Stand>, Error> {
    asks_at_most(keys.len())?;
    let accounts: Vec<AccountNumber> = keys.iter().map(|(account, _)| *account).collect();
    let gone = keys_gone(ctx, &accounts)?;
    let stands = |((account, version), gone): (&(AccountNumber, u32), u64)| {
        let Some(kept) = KEYS.get(ctx, &(*account, *version))? else {
            return Ok(Stand::Left);
        };
        if kept.gone != gone {
            return Ok(Stand::Left);
        }
        match NEWEST.get(ctx, account)? == Some(*version) {
            true => Ok(Stand::Live),
            false => Ok(Stand::Replaced),
        }
    };
    keys.iter().zip(gone).map(stands).collect()
}

/// The highest version a key has left the account since: each is made with as many gone as the one before
/// it or more, so none above it has, and the newest one's row says the rest.
pub(crate) fn highest_left(ctx: &QueryCtx, account: AccountNumber) -> Result<Option<u32>, Error> {
    let Some(newest) = NEWEST.get(ctx, &account)? else {
        return Ok(None);
    };
    let kept = row(ctx, account, newest)?;
    Ok(match kept.gone == keys_gone_of(ctx, account)? {
        true => kept.left,
        false => Some(newest),
    })
}

/// Whether a commit brings the newest secret on or the next version, judged before the commit is taken.
pub(crate) fn fits(ctx: &QueryCtx, account: AccountNumber, carried: &Carried) -> Result<(), Error> {
    let Some(newest) = newest(ctx, account)? else {
        return Err(wrong_state(format!(
            "account {account} has no group yet: Found starts it"
        )));
    };
    match (carried, newest.is_live) {
        (Carried::Same { .. }, true) | (Carried::Next(_), false) => Ok(()),
        (Carried::Same { .. }, false) => Err(wrong_state(format!(
            "a key has left account {account} since version {} of its key was made: bring the next version in this commit, not the secret of that one",
            newest.version
        ))),
        (Carried::Next(_), true) => Err(wrong_state(format!(
            "no key has left account {account} since version {} of its key was made: bring its secret on in this commit, not another version",
            newest.version
        ))),
    }
}

pub(crate) fn carry(
    ctx: &ExecCtx,
    account: AccountNumber,
    at: Epoch,
    carried: Carried,
) -> Result<(), Error> {
    match carried {
        Carried::Next(next) => make(ctx, account, at, next),
        Carried::Same { sealed } => {
            let newest = NEWEST.get(ctx, &account)?.unwrap_or(0);
            let device = ctx.env().signer()?;
            AT_EPOCH.put(ctx, &(account, at, newest, device), &whole(sealed)?);
            Ok(())
        }
    }
}

pub(crate) fn make(
    ctx: &ExecCtx,
    account: AccountNumber,
    at: Epoch,
    next: NextKey,
) -> Result<(), Error> {
    let last = NEWEST.get(ctx, &account)?;
    let version = (last.unwrap_or(0).checked_add(1))
        .ok_or_else(|| wrong_state("this account's key has no version left"))?;
    if next.version != version {
        return Err(wrong_state(format!(
            "this is version {} of the key of account {account}, and the next is {version}: read Group again and bind the secret to that one",
            next.version
        )));
    }
    let device = ctx.env().signer()?;
    match (last, next.before) {
        (_, None) => {}
        (Some(last), Some(before)) => {
            let below = (account, last, version, device.clone());
            UNDER_LATER.put(ctx, &below, &whole(before)?);
        }
        (None, Some(_)) => {
            return Err(invalid(
                "the first version of an account's key has none before it: leave before null",
            ));
        }
    }
    if next.scheme.is_empty() {
        return Err(invalid(
            "a key says by which scheme something is sealed to it",
        ));
    }
    let kept = KeyRow {
        scheme: next.scheme,
        public: whole(next.public)?,
        gone: keys_gone_of(ctx, account)?,
        left: highest_left(ctx, account)?,
    };
    KEYS.put(ctx, &(account, version), &kept);
    NEWEST.put(ctx, &account, &version);
    AT_EPOCH.put(ctx, &(account, at, version, device), &whole(next.sealed)?);
    hearing::account_key_moved(ctx, account)
}

fn whole(bytes: Vec<u8>) -> Result<Vec<u8>, Error> {
    match bytes.is_empty() {
        true => Err(invalid(
            "a key and what is sealed carry their bytes, and one is empty",
        )),
        false => Ok(bytes),
    }
}

/// The sender's account and its newest version, where a device whose leaf counts may bring its secrets.
fn may_seal(ctx: &ExecCtx) -> Result<(AccountNumber, u32), Error> {
    let (account, device) = here(ctx)?;
    if !leaf_counts(ctx, account, &device)? {
        return Err(unauthorized(
            "this device is not in its account's group, so it seals nothing for the others: Offer it, and another device adds it",
        ));
    }
    match newest(ctx, account)? {
        Some(Newest {
            version,
            is_live: true,
        }) => Ok((account, version)),
        _ => Err(wrong_state(format!(
            "a key has left account {account} since the newest version of its key was made: Commit the next version first, so that nobody who left opens what is sealed now"
        ))),
    }
}

pub(crate) fn seal(
    ctx: &ExecCtx,
    version: u32,
    under: Under,
    sealed: Vec<u8>,
) -> Result<(), Error> {
    let (account, newest) = may_seal(ctx)?;
    let device = ctx.env().signer()?;
    let sealed = whole(sealed)?;
    match under {
        Under::Epoch { generation, epoch } => {
            let at = (generation, epoch);
            let stands = crate::standing::epoch(ctx, account)?;
            let is_now = (version, Some(at)) == (newest, stands);
            if !is_now {
                return Err(wrong_state(format!(
                    "only version {newest} is sealed under an epoch, and only under the one that stands: read Group again"
                )));
            }
            let to = (account, at, version, device);
            if !AT_EPOCH.has(ctx, &to) {
                AT_EPOCH.put(ctx, &to, &sealed);
            }
        }
        Under::Version(later) => {
            let is_below_the_newest = later == newest && version < newest;
            if !is_below_the_newest {
                return Err(wrong_state(format!(
                    "a secret is sealed under version {newest}, the newest, and is of an older one: read Versions again"
                )));
            }
            row(ctx, account, version)?;
            let to = (account, version, later, device);
            if !UNDER_LATER.has(ctx, &to) {
                UNDER_LATER.put(ctx, &to, &sealed);
            }
        }
    }
    Ok(())
}

pub(crate) fn seal_to_words(
    ctx: &ExecCtx,
    words: Vec<u8>,
    version: u32,
    sealed: Vec<u8>,
) -> Result<(), Error> {
    let (account, newest) = may_seal(ctx)?;
    if version != newest {
        return Err(wrong_state(format!(
            "recovery words are left the newest version, which is {newest}: open it and seal that one"
        )));
    }
    if !has_words(ctx, account, &words)? {
        return Err(not_found(format!(
            "account {account} has no recovery words with this signing key and a sealing key published: WordsToSeal lists those that wait"
        )));
    }
    let to = (account, words, version, ctx.env().signer()?);
    let sealed = whole(sealed)?;
    if !WORDS.has(ctx, &to) {
        WORDS.put(ctx, &to, &sealed);
    }
    Ok(())
}

fn has_words(ctx: &QueryCtx, account: AccountNumber, words: &[u8]) -> Result<bool, Error> {
    let mut page = PageRequest::first(WORDS_PAGE);
    loop {
        let listed = recovery_words(ctx, account, page)?;
        if listed.items.iter().any(|kept| kept.key == words) {
            return Ok(true);
        }
        if listed.next.is_none() {
            return Ok(false);
        }
        page = PageRequest::resume(listed.next, WORDS_PAGE);
    }
}
