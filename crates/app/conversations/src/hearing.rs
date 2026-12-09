//! Who hears a resource's conversation: an account's own choice there first, else the default its
//! resource's program states through its hearing hook (its owner hears at the level it names,
//! everyone else by mentions).
use std::collections::BTreeSet;

use ::program::{AccountNumber, Error, ExecCtx, QueryCtx, unauthorized};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use serde::{Deserialize, Serialize};

use crate::state::{HEARING, HEARING_TOP_LEVEL, LISTENERS, LISTENING, NOTICES};
use crate::turn::Hears;
use crate::{Notices, Resource, Tags};

#[derive(
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    Serialize,
    Deserialize,
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
)]
pub enum Level {
    All,
    Mentions,
    Off,
}

#[derive(
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    Serialize,
    Deserialize,
    Debug,
    Clone,
    PartialEq,
    Eq,
)]
pub struct Hearing {
    pub owner: Option<AccountNumber>,
    pub level: Level,
}

#[derive(
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    Serialize,
    Deserialize,
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum TopLevel {
    /// A person's untagged message goes first to an agent that listens there, as in a room.
    Listeners = 0,
    /// It goes on as a thread does: to the agent that answered last there, else the owner.
    AsThread = 1,
}

pub(crate) fn register(ctx: &ExecCtx, hearing: Tags, top_level: TopLevel) -> Result<(), Error> {
    let Some(program) = crate::opened::program_of(ctx)? else {
        return Err(unauthorized(
            "RegisterHearing comes from a program, as itself",
        ));
    };
    let program = program.to_string();
    HEARING.put(ctx, &program, &hearing);
    match top_level {
        TopLevel::Listeners => {
            HEARING_TOP_LEVEL.remove(ctx, &program);
        }
        TopLevel::AsThread => {
            HEARING_TOP_LEVEL.put(ctx, &program, &top_level);
        }
    }
    Ok(())
}

pub(crate) fn top_level(ctx: &QueryCtx, root_key: &str) -> Result<TopLevel, Error> {
    let resource_key = crate::address::resource_key(root_key);
    let Some(resource) = Resource::of_key(resource_key) else {
        return Ok(TopLevel::Listeners);
    };
    Ok(HEARING_TOP_LEVEL
        .get(ctx, &resource.program)?
        .unwrap_or(TopLevel::Listeners))
}

pub(crate) fn stated(ctx: &QueryCtx, root_key: &str) -> Result<Option<Hearing>, Error> {
    let resource_key = crate::address::resource_key(root_key);
    let Some(resource) = Resource::of_key(resource_key) else {
        return Ok(None);
    };
    let Some(tags) = HEARING.get(ctx, &resource.program)? else {
        return Ok(None);
    };
    let fields = abi::encode(&(resource.kind.clone(), resource.id.clone()));
    crate::opened::ask(ctx, &resource.program, &tags, fields, "hearing")
}

fn chosen(
    ctx: &QueryCtx,
    account: AccountNumber,
    resource_key: &str,
) -> Result<Option<Level>, Error> {
    let by_account = (account, resource_key.to_owned());
    if LISTENING.has(ctx, &by_account) {
        return Ok(Some(Level::All));
    }
    Ok(NOTICES.get(ctx, &by_account)?.map(|notices| match notices {
        Notices::Mentions => Level::Mentions,
        Notices::Off => Level::Off,
    }))
}

pub(crate) fn level(
    ctx: &QueryCtx,
    account: AccountNumber,
    root_key: &str,
) -> Result<Level, Error> {
    let resource_key = crate::address::resource_key(root_key);
    if let Some(level) = chosen(ctx, account, resource_key)? {
        return Ok(level);
    }
    let stated = stated(ctx, resource_key)?;
    Ok(by_default(account, stated.as_ref()))
}

pub(crate) fn hears(
    ctx: &QueryCtx,
    account: AccountNumber,
    root_key: &str,
    stated: Option<&Hearing>,
) -> Result<Hears, Error> {
    let resource_key = crate::address::resource_key(root_key);
    let chosen = chosen(ctx, account, resource_key)?;
    Ok(match (chosen, by_default(account, stated)) {
        (None | Some(Level::All), Level::All) => Hears::Whole,
        (Some(Level::All), _) => Hears::Listens,
        (Some(Level::Mentions), _) => Hears::Mentions,
        (Some(Level::Off), _) | (None, Level::Off) => Hears::Off,
        (None, Level::Mentions) => Hears::Unchosen,
    })
}

pub(crate) fn muted(
    ctx: &QueryCtx,
    root_key: &str,
    accounts: &BTreeSet<AccountNumber>,
) -> Result<BTreeSet<AccountNumber>, Error> {
    let resource_key = crate::address::resource_key(root_key);
    let mut said: Option<Option<Hearing>> = None;
    let mut muted = BTreeSet::new();
    for &account in accounts {
        let level = match chosen(ctx, account, resource_key)? {
            Some(level) => level,
            None => {
                let stated = match &said {
                    Some(stated) => stated,
                    None => said.insert(stated(ctx, resource_key)?),
                };
                by_default(account, stated.as_ref())
            }
        };
        if level == Level::Off {
            muted.insert(account);
        }
    }
    Ok(muted)
}

fn by_default(account: AccountNumber, stated: Option<&Hearing>) -> Level {
    let Some(stated) = stated else {
        return Level::Mentions;
    };
    match stated.owner == Some(account) {
        true => stated.level,
        false => Level::Mentions,
    }
}

pub(crate) fn hearing_all(
    ctx: &QueryCtx,
    root_key: &str,
    height: u64,
) -> Result<BTreeSet<AccountNumber>, Error> {
    let stated = stated(ctx, root_key)?;
    Ok(listening(ctx, root_key, height, stated.as_ref())?
        .into_iter()
        .collect())
}

pub(crate) fn listening(
    ctx: &QueryCtx,
    root_key: &str,
    height: u64,
    stated: Option<&Hearing>,
) -> Result<Vec<AccountNumber>, Error> {
    let resource_key = crate::address::resource_key(root_key).to_owned();
    let mut chose: Vec<(u64, AccountNumber)> = LISTENERS
        .scan(ctx, LISTENERS.prefix_of(&resource_key))?
        .into_iter()
        .filter(|(_, since)| *since <= height)
        .map(|((_, account), since)| (since, account))
        .collect();
    chose.sort();
    let owner_hears_all = stated.filter(|stated| stated.level == Level::All);
    let mut listening = Vec::new();
    if let Some(owner) = owner_hears_all.and_then(|stated| stated.owner) {
        let owner_chose = chosen(ctx, owner, &resource_key)?.is_some();
        if !owner_chose {
            listening.push(owner);
        }
    }
    listening.extend(chose.into_iter().map(|(_, account)| account));
    Ok(listening)
}
