//! How a program asks the role in the middle of its own work. What begins with `placed` is asked from code
//! on a computer.
use ::program::{Ctx, Error, ProgramId, QueryCtx, decoded, unexpected_reply};
use abi::kernel::validators::Limits;
use abi::open::Open;
use abi::role::halo::{QUERY, QueryAsk};
use borsh::BorshDeserialize;

use crate::protocol::Activation;
use crate::{Computer, PageRequest, Query, Reply, Settings, Voter, WhichComputers, ask};

/// What the network runs by, its protocol as of a block, none for now.
pub fn settings(ctx: &QueryCtx, at_height: Option<u64>) -> Result<Settings, Error> {
    let found = [ctx.ask_role(ask::Settings { at_height })?];
    let mut settings = read(&filler(ctx)?, "Settings", &found)?;
    Ok(settings.remove(0))
}

/// What a run may spend, none where nothing bounds it: a program whose op grows with what it is given
/// says no in words where the run would only end.
pub fn limits(ctx: &QueryCtx) -> Result<Option<Limits>, Error> {
    Ok(settings(ctx, None)?.limits)
}

/// The protocol version in force at a block.
pub fn in_force(ctx: &QueryCtx, height: u64) -> Result<Option<Activation>, Error> {
    Ok(settings(ctx, Some(height))?.protocol)
}

pub fn computers(ctx: &QueryCtx, of: WhichComputers) -> Result<Vec<Computer>, Error> {
    let page = PageRequest::every();
    let found = ctx.ask_role(ask::Computers { of, page })?;
    read(&filler(ctx)?, "Computers", &found.items)
}

fn one_computer(key: &[u8]) -> WhichComputers {
    WhichComputers::These(vec![key.to_vec()])
}

/// The computer whose node has this key, none for a key that is no computer's of the network.
pub fn computer(ctx: &QueryCtx, key: &[u8]) -> Result<Option<Computer>, Error> {
    Ok(computers(ctx, one_computer(key))?.pop())
}

pub async fn placed_computer(ctx: &Ctx, key: &[u8]) -> Result<Option<Computer>, Error> {
    let query = Query::Computers {
        of: one_computer(key),
        page: PageRequest::every(),
    };
    let validators = filler(ctx)?;
    match placed(ctx, &validators, &query).await? {
        Reply::Computers(found) => Ok(read(&validators, "Computers", &found.items)?.pop()),
        other => Err(unexpected_reply(&validators, "Computers", &other)),
    }
}

/// What the network runs by now.
pub async fn placed_settings(ctx: &Ctx) -> Result<Settings, Error> {
    let validators = filler(ctx)?;
    match placed(ctx, &validators, &Query::Settings { at_height: None }).await? {
        Reply::Settings(found) => Ok(read(&validators, "Settings", &[found])?.remove(0)),
        other => Err(unexpected_reply(&validators, "Settings", &other)),
    }
}

async fn placed(ctx: &Ctx, validators: &ProgramId, query: &Query) -> Result<Reply, Error> {
    let asked = QueryAsk {
        program: validators.clone(),
        query: abi::encode(query),
    };
    let answer = ctx.call_raw(QUERY, abi::encode(&asked)).await?;
    decoded(validators, "Reply", &answer)
}

pub fn validates(ctx: &QueryCtx, key: &[u8]) -> Result<bool, Error> {
    Ok(computer(ctx, key)?.is_some_and(|computer| computer.validates()))
}

/// The keys of the computers that vote now.
pub fn validators(ctx: &QueryCtx) -> Result<Vec<Vec<u8>>, Error> {
    let validators = computers(ctx, WhichComputers::Validators)?.into_iter();
    Ok(validators.map(|computer| computer.key).collect())
}

/// Who votes for each validator.
pub fn voters(ctx: &QueryCtx) -> Result<Vec<Voter>, Error> {
    let found = ctx.ask_role(ask::Voters)?;
    read(&filler(ctx)?, "Voters", &found)
}

fn filler(ctx: &QueryCtx) -> Result<ProgramId, Error> {
    ctx.env().role(abi::role::VALIDATORS).cloned()
}

fn read<T>(program: &str, asked: &str, found: &[Open<T>]) -> Result<Vec<T>, Error>
where
    T: BorshDeserialize + std::fmt::Debug,
{
    let read: Option<Vec<T>> = found.iter().map(Open::read).collect();
    read.ok_or_else(|| unexpected_reply(program, asked, &found))
}
