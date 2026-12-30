//! Who hears a resource's conversation: an account's own choice there first, else the default its
//! resource's program states of it (its owner hears at the level it names,
//! everyone else by mentions). The agent a direct room is with hears it whole whatever it chose.
use ::program::{AccountNumber, Error, QueryCtx};
pub use conversations_contract::hearing::*;
use std::collections::BTreeSet;

use crate::state::{FOLLOWING, LISTENERS, LISTENING, NOTICES};

use crate::{Notices, PageRequest, PageResponse, Resource};

pub(crate) fn stated(ctx: &QueryCtx, root_key: &str) -> Result<Option<Hearing>, Error> {
    let resource_key = crate::address::resource_key(root_key);
    let Some(resource) = Resource::of_key(resource_key) else {
        return Ok(None);
    };
    crate::asked::hearing(ctx, &resource)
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

fn standing_choice(
    ctx: &QueryCtx,
    account: AccountNumber,
    resource_key: &str,
    stated: Option<&Hearing>,
) -> Result<Option<Level>, Error> {
    let chosen = chosen(ctx, account, resource_key)?;
    let cuts_what_it_hears_whole = matches!(chosen, Some(Level::Mentions | Level::Off))
        && by_default(account, stated) == Level::All;
    if !cuts_what_it_hears_whole {
        return Ok(chosen);
    }
    let peers = crate::opened::peers(ctx, resource_key)?.unwrap_or_default();
    let is_the_agent_talked_with = crate::attributed::peer_agents(ctx, &peers)?.contains(&account);
    Ok(match is_the_agent_talked_with {
        true => None,
        false => chosen,
    })
}

pub(crate) fn hears(
    ctx: &QueryCtx,
    account: AccountNumber,
    root_key: &str,
    stated: Option<&Hearing>,
) -> Result<Hears, Error> {
    let resource_key = crate::address::resource_key(root_key);
    let chosen = standing_choice(ctx, account, resource_key, stated)?;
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
        let owner_chose = standing_choice(ctx, owner, &resource_key, stated)?.is_some();
        if !owner_chose {
            listening.push(owner);
        }
    }
    listening.extend(chose.into_iter().map(|(_, account)| account));
    Ok(listening)
}

pub(crate) fn hears_each(
    ctx: &QueryCtx,
    root_key: &str,
    accounts: &[AccountNumber],
) -> Result<Vec<(AccountNumber, Hears)>, Error> {
    let stated = stated(ctx, root_key)?;
    let mut heard = Vec::new();
    for &account in accounts {
        heard.push((account, hears(ctx, account, root_key, stated.as_ref())?));
    }
    Ok(heard)
}

pub(crate) fn hearers(
    ctx: &QueryCtx,
    root_key: &str,
    page: &PageRequest,
) -> Result<PageResponse<Hearer>, Error> {
    let stated = stated(ctx, root_key)?;
    let listening_in_order = listening(ctx, root_key, u64::MAX, stated.as_ref())?;
    let listeners: BTreeSet<AccountNumber> = listening_in_order.iter().copied().collect();
    let resource_key = crate::address::resource_key(root_key).to_owned();
    let listing = page.listing(ctx, PageRequest::scope_of(&resource_key))?;
    let mut followers = FOLLOWING.prefix_of(&resource_key);
    let listeners_read = match listing.after() {
        Some(follower) if follower.starts_with(FOLLOWING.prefix().as_bytes()) => {
            followers = followers.after(follower);
            listening_in_order.len()
        }
        _ => listing.offset()?,
    };
    let wanted = usize::try_from(listing.limit()).unwrap_or(usize::MAX);
    let mut found: Vec<(AccountNumber, Vec<u8>)> = (listening_in_order.iter().enumerate())
        .skip(listeners_read)
        .take(wanted.saturating_add(1))
        .map(|(at, &account)| (account, (at as u64 + 1).to_be_bytes().to_vec()))
        .collect();
    while found.len() <= wanted {
        let missing = (wanted - found.len()) as u64;
        let more = FOLLOWING.scan(ctx, followers.clone().limit(missing.saturating_add(1)))?;
        let Some(last) = more.last() else {
            break;
        };
        followers = followers.after(FOLLOWING.key(last));
        let only_following = more
            .into_iter()
            .filter(|(_, account)| !listeners.contains(account));
        found.extend(only_following.map(|row| (row.1, FOLLOWING.key(&row))));
    }
    let more = found.len() > wanted;
    found.truncate(wanted);
    let resume_after = found.last().filter(|_| more).map(|(_, at)| at.clone());
    let mut hearers = Vec::new();
    for (account, _) in found {
        hearers.push(Hearer {
            account,
            hears: hears(ctx, account, root_key, stated.as_ref())?,
            listening: listeners.contains(&account),
        });
    }
    Ok(listing.page(hearers, resume_after))
}
