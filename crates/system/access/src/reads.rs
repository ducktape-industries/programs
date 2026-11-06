//! The read lists: who reads each name, as the ownership policy that admits its readers. The
//! validators' vote sets them; a node judges every read it answers by `Readable`.

use ::program::{AccountNumber, Error, ExecCtx, ProgramId, QueryCtx};
use borsh::{BorshDeserialize, BorshSerialize};
use store::{Map, PageRequest, PageResponse};

use crate::{PolicyId, ReadList, Readable, Reader};

const READERS: Map<ProgramId, PolicyId> = Map::new("r/");

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum OwnershipAsk {
    Admits {
        policy: PolicyId,
        account: AccountNumber,
    } = 11,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum OwnershipAnswer {
    Admits(bool) = 10,
}

pub(crate) fn set_readers(
    ctx: &ExecCtx,
    program: ProgramId,
    policy: Option<PolicyId>,
) -> Result<(), Error> {
    ctx.env().authority()?;
    match policy {
        Some(policy) => READERS.put(ctx, &program, &policy),
        None => READERS.remove(ctx, &program),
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
            unread.push(program);
        }
    }
    Ok(Readable { account, unread })
}

pub(crate) fn readers(ctx: &QueryCtx, page: &PageRequest) -> Result<PageResponse<ReadList>, Error> {
    Ok(READERS
        .range(ctx, page)?
        .map(|(program, policy)| ReadList { program, policy }))
}

pub(crate) fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
    let (from, to) = (from.to_owned(), to.to_owned());
    let Some(policy) = READERS.get(ctx, &from)? else {
        return Ok(());
    };
    READERS.remove(ctx, &from);
    if !READERS.has(ctx, &to) {
        READERS.put(ctx, &to, &policy);
    }
    Ok(())
}

fn account_of(ctx: &QueryCtx, reader: &Reader) -> Result<Option<AccountNumber>, Error> {
    use abi::role::identity::{Query, Reply};
    let key = match reader {
        Reader::Account(account) => return Ok(Some(*account)),
        Reader::Key(key) => key,
    };
    if key.is_empty() {
        return Ok(None);
    }
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    let acting = ctx.query::<Query, Reply>(&identity, &Query::Account(key.clone()));
    match acting {
        Ok(Reply::Account(account)) => Ok(account),
        Ok(other) => Err(::program::unexpected_reply(&identity, "Account", &other)),
        Err(_) => Ok(None),
    }
}

fn admits(ctx: &QueryCtx, policy: PolicyId, account: AccountNumber) -> Result<bool, Error> {
    let ownership = ctx.env().role(abi::role::OWNERSHIP)?.clone();
    let asked = OwnershipAsk::Admits { policy, account };
    let OwnershipAnswer::Admits(admits) =
        ctx.query::<OwnershipAsk, OwnershipAnswer>(&ownership, &asked)?;
    Ok(admits)
}
