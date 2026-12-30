//! Recovery keys: a key whose secret is words on paper publishes a sealing key, and each program's
//! devices leave it the archive key of their device group. What is sealed to one counts as opened:
//! once a seal is dropped, or any key leaves the account, those groups move to an epoch nobody gone knows.
use std::collections::BTreeSet;

use ::program::{Error, ExecCtx, ProgramId, QueryCtx, invalid, not_found};
use store::{Map, PageRequest, PageResponse};

use crate::devices::{key_gone, signing};
use crate::{AccountNumber, RecoveryKey, RecoverySeal, groups};

pub(crate) const KEYS: Map<(AccountNumber, Vec<u8>), RecoveryKey> = Map::new("recovery-key/");
pub(crate) const SEALS: Map<(Vec<u8>, ProgramId, u64), RecoverySeal> = Map::new("recovery-seal/");

pub(crate) fn publish(ctx: &ExecCtx, scheme: String, sealing_key: Vec<u8>) -> Result<(), Error> {
    if scheme.is_empty() || sealing_key.is_empty() {
        return Err(invalid(
            "a recovery key publishes its sealing key and names the scheme that seals to it",
        ));
    }
    let (key, account) = signing(ctx)?;
    let at = (account, key.clone());
    let published = KEYS.get(ctx, &at)?;
    let is_the_same_key = (published.as_ref())
        .is_some_and(|kept| kept.scheme == scheme && kept.sealing_key == sealing_key);
    if is_the_same_key {
        return Ok(());
    }
    let replaces_another = published.is_some();
    drop_seals(ctx, account, &key)?;
    let row = RecoveryKey {
        key,
        scheme,
        sealing_key,
        published_at: ctx.env().time,
    };
    KEYS.put(ctx, &at, &row);
    match replaces_another {
        true => key_gone(ctx, account),
        false => Ok(()),
    }
}

pub(crate) fn seal(
    ctx: &ExecCtx,
    key: Vec<u8>,
    program: ProgramId,
    generation: u64,
    epoch: u64,
    sealed: Vec<u8>,
) -> Result<(), Error> {
    if sealed.is_empty() {
        return Err(invalid(
            "what a recovery key opens is an archive key sealed to it",
        ));
    }
    let account = groups::seals(ctx, &program, generation, epoch, "the recovery key's share")?;
    if !KEYS.has(ctx, &(account, key.clone())) {
        return Err(not_found(
            "your account has no such recovery key: a key publishes itself as one with PublishRecoveryKey",
        ));
    }
    let row = RecoverySeal {
        program: program.clone(),
        generation,
        epoch,
        sealed,
    };
    SEALS.put(ctx, &(key, program, generation), &row);
    Ok(())
}

fn drop_seals(ctx: &ExecCtx, account: AccountNumber, key: &[u8]) -> Result<(), Error> {
    for (at, seal) in SEALS.scan(ctx, SEALS.prefix_of(&key.to_vec()))? {
        SEALS.remove(ctx, &at);
        groups::lost(ctx, &(seal.program, account), seal.generation)?;
    }
    Ok(())
}

/// Lets go of what a key that leaves was kept as, and answers what was sealed to it.
pub(crate) fn forget(
    ctx: &ExecCtx,
    account: AccountNumber,
    key: &[u8],
) -> Result<Vec<(ProgramId, u64)>, Error> {
    let sealed = sealed_to(ctx, key)?;
    KEYS.remove(ctx, &(account, key.to_vec()));
    drop_seals(ctx, account, key)?;
    Ok(sealed)
}

pub(crate) fn sealed_to(ctx: &QueryCtx, key: &[u8]) -> Result<Vec<(ProgramId, u64)>, Error> {
    let kept = SEALS.scan(ctx, SEALS.prefix_of(&key.to_vec()))?.into_iter();
    Ok(kept
        .map(|(_, seal)| (seal.program, seal.generation))
        .collect())
}

pub(crate) fn opened(
    ctx: &QueryCtx,
    account: AccountNumber,
) -> Result<BTreeSet<(ProgramId, u64)>, Error> {
    let mut opened = BTreeSet::new();
    for ((_, key), _) in KEYS.scan(ctx, KEYS.prefix_of(&account))? {
        opened.extend(sealed_to(ctx, &key)?);
    }
    Ok(opened)
}

pub(crate) fn keys(
    ctx: &QueryCtx,
    account: AccountNumber,
    page: &PageRequest,
) -> Result<PageResponse<RecoveryKey>, Error> {
    Ok(KEYS.range_of(ctx, &account, page)?.map(|(_, row)| row))
}

pub(crate) fn to_seal(
    ctx: &QueryCtx,
    program: ProgramId,
    account: AccountNumber,
    page: &PageRequest,
) -> Result<PageResponse<RecoveryKey>, Error> {
    let mut listed = keys(ctx, account, page)?;
    let standing = groups::standing(ctx, &program, account)?;
    let mut waiting = Vec::new();
    for row in listed.items {
        let Some((generation, epoch)) = standing else {
            break;
        };
        let kept = SEALS.get(ctx, &(row.key.clone(), program.clone(), generation))?;
        if kept.is_none_or(|seal| seal.epoch != epoch) {
            waiting.push(row);
        }
    }
    listed.items = waiting;
    Ok(listed)
}

pub(crate) fn seals(
    ctx: &QueryCtx,
    key: Vec<u8>,
    page: &PageRequest,
) -> Result<PageResponse<RecoverySeal>, Error> {
    Ok(SEALS.range_of(ctx, &key, page)?.map(|(_, seal)| seal))
}
