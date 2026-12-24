//! The read lists: who reads each name, as the ownership policy that admits its readers. The
//! validators' vote sets them; a node judges every read it answers by `Readable`.

use ::program::{AccountNumber, Error, ExecCtx, ProgramId, QueryCtx};
use identity_contract::ReadingAccount as _;
use store::{Map, PageRequest, PageResponse};

use crate::rules::NAMES;
use crate::{PolicyId, ReadList, Readable, Reader};

pub(crate) const READERS: Map<ProgramId, PolicyId> = Map::new("r/");

pub(crate) fn set_readers(
    ctx: &ExecCtx,
    program: ProgramId,
    policy: Option<PolicyId>,
) -> Result<(), Error> {
    ctx.env().authority()?;
    let kept_under = NAMES.stored(ctx, &program)?;
    match policy {
        Some(policy) => READERS.put(ctx, &kept_under, &policy),
        None => READERS.remove(ctx, &kept_under),
    }
    Ok(())
}

pub(crate) fn readable(ctx: &QueryCtx, reader: &Reader) -> Result<Readable, Error> {
    let listed = READERS.all(ctx)?;
    if listed.is_empty() {
        return Ok(Readable {
            account: None,
            unread: Vec::new(),
        });
    }
    let account = account_of(ctx, reader)?;
    let mut unread = Vec::new();
    for (program, policy) in listed {
        let reads = match account {
            Some(account) => admits(ctx, policy, account)?,
            None => false,
        };
        if !reads {
            unread.push(NAMES.now(ctx, &program)?);
        }
    }
    Ok(Readable { account, unread })
}

pub(crate) fn readers(ctx: &QueryCtx, page: &PageRequest) -> Result<PageResponse<ReadList>, Error> {
    READERS.range(ctx, page)?.try_map(|(program, policy)| {
        let program = NAMES.now(ctx, &program)?;
        Ok(ReadList { program, policy })
    })
}

pub(crate) fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
    let to = to.to_owned();
    if let Some(policy) = READERS.get(ctx, &to)? {
        READERS.remove(ctx, &to);
        READERS.put(ctx, &NAMES.stored(ctx, from)?, &policy);
    }
    NAMES.follow(ctx, from, &to)
}

fn account_of(ctx: &QueryCtx, reader: &Reader) -> Result<Option<AccountNumber>, Error> {
    match reader {
        Reader::Account(account) => Ok(Some(*account)),
        Reader::Key(key) => ctx.key_reads_as(key),
    }
}

fn admits(ctx: &QueryCtx, policy: PolicyId, account: AccountNumber) -> Result<bool, Error> {
    let ownership = ctx.env().role(abi::role::OWNERSHIP)?.clone();
    let asked = ownership_contract::Query::Admits { policy, account };
    match ctx.query::<ownership_contract::Query, ownership_contract::Reply>(&ownership, &asked)? {
        ownership_contract::Reply::Admits(admits) => Ok(admits),
        other => Err(::program::unexpected_reply(&ownership, "Admits", &other)),
    }
}
