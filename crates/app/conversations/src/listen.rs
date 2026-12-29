//! Who hears each conversation: each account's notify level there, All (`Listen`), Mentions (the
//! default) or Off (`SetNotices`), one choice; and where it is ([`followed`]): in the conversation
//! once it follows it, in a thread once it wrote the root, replied or was mentioned there.
use std::collections::BTreeSet;

use ::program::{Error, ExecCtx, QueryCtx, invalid, unauthorized, unexpected_reply};
use identity_contract as role;

use crate::state::{
    FOLLOWED, FOLLOWING, LISTENERS, LISTENING, NOTICES, TAKING_PART, WATCHERS, WATCHING,
};
use crate::{
    AccountChoice, AccountNumber, Followed, MsgRow, Notices, PageRequest, PageResponse, Principal,
    Resource,
};

pub(crate) fn resources<T>(
    page: PageResponse<T>,
    key: impl Fn(&T) -> &str,
) -> PageResponse<(Resource, T)> {
    PageResponse {
        height: page.height,
        items: page
            .items
            .into_iter()
            .filter_map(|item| Resource::of_key(key(&item)).map(|resource| (resource, item)))
            .collect(),
        next: page.next,
    }
}

pub(crate) fn listen(
    ctx: &ExecCtx,
    account: AccountNumber,
    root_key: &str,
    listening: bool,
) -> Result<(), Error> {
    let access = crate::opened::opened(ctx, root_key)?;
    let by_channel = (root_key.to_owned(), account);
    let by_account = (account, root_key.to_owned());
    if !listening {
        unlisten(ctx, &by_channel, &by_account);
        NOTICES.put(ctx, &by_account, &Notices::Mentions);
        return Ok(());
    }
    NOTICES.remove(ctx, &by_account);
    if access.posting == crate::Posting::Anyone {
        crate::opened::followed_by(ctx, root_key, account);
    }
    if LISTENERS.has(ctx, &by_channel) {
        return Ok(());
    }
    LISTENERS.put(ctx, &by_channel, &ctx.env().height);
    LISTENING.insert(ctx, &by_account);
    Ok(())
}

fn unlisten(
    ctx: &ExecCtx,
    by_channel: &(String, AccountNumber),
    by_account: &(AccountNumber, String),
) {
    LISTENERS.remove(ctx, by_channel);
    LISTENING.remove(ctx, by_account);
}

pub(crate) fn listened(
    ctx: &QueryCtx,
    account: AccountNumber,
    page: &PageRequest,
) -> Result<PageResponse<Resource>, Error> {
    let page = LISTENING
        .range_of(ctx, &account, page)?
        .map(|(_, root_key)| root_key);
    Ok(resources(page, |key| key.as_str()).map(|(resource, _)| resource))
}

pub(crate) fn set_notices(
    ctx: &ExecCtx,
    account: AccountNumber,
    root_key: &str,
    notices: Option<Notices>,
) -> Result<(), Error> {
    crate::opened::opened(ctx, root_key)?;
    let by_channel = (root_key.to_owned(), account);
    let by_account = (account, root_key.to_owned());
    unlisten(ctx, &by_channel, &by_account);
    match notices {
        Some(notices) => NOTICES.put(ctx, &by_account, &notices),
        None => NOTICES.remove(ctx, &by_account),
    }
    Ok(())
}

pub(crate) fn choose_for_many(
    ctx: &ExecCtx,
    accounts: &[AccountNumber],
    root_key: &str,
    listening: bool,
    notices: Option<Notices>,
) -> Result<(), Error> {
    if listening && notices.is_some() {
        return Err(invalid(
            "a room is heard whole or cut, never both: listening true with notices null, or listening false with notices",
        ));
    }
    for &account in accounts {
        chooser(ctx, account)?;
        match listening {
            true => listen(ctx, account, root_key, true)?,
            false => set_notices(ctx, account, root_key, notices)?,
        }
    }
    Ok(())
}

pub(crate) fn chooser(ctx: &ExecCtx, account: AccountNumber) -> Result<(), Error> {
    let sender = ctx.sender_account()?;
    let manager = manager(ctx, account)?;
    if sender == account || manager == Some(sender) {
        return Ok(());
    }
    let chooses = format!("account {}", manager.unwrap_or(account));
    Err(unauthorized(format!(
        "what account {account} hears is its own choice or its manager's. {}",
        ctx.env().ask_to_sign(&chooses, "this op")
    )))
}

pub(crate) fn kind(ctx: &QueryCtx, account: AccountNumber) -> Result<Option<role::Kind>, Error> {
    let identity = &ctx.env().role(abi::role::IDENTITY)?.clone();
    let asked = role::Query::Profile { number: account };
    match ctx.query::<role::Query, role::Reply>(identity, &asked)? {
        role::Reply::Profile(profile) => Ok(profile.map(|profile| profile.kind)),
        other => Err(unexpected_reply(identity, "Profile", &other)),
    }
}

pub(crate) fn manager(
    ctx: &QueryCtx,
    account: AccountNumber,
) -> Result<Option<AccountNumber>, Error> {
    Ok(match kind(ctx, account)? {
        Some(role::Kind::Program { manager, .. }) => Some(manager),
        Some(role::Kind::User | role::Kind::System(_) | role::Kind::Foreign { .. }) | None => None,
    })
}

pub(crate) fn watch(ctx: &ExecCtx, root_key: &str, watching: bool) -> Result<(), Error> {
    let account = ctx.sender_account()?;
    crate::opened::opened(ctx, root_key)?;
    let by_channel = (root_key.to_owned(), account);
    let by_account = (account, root_key.to_owned());
    if !watching {
        WATCHERS.remove(ctx, &by_channel);
        WATCHING.remove(ctx, &by_account);
        return Ok(());
    }
    if WATCHERS.has(ctx, &by_channel) {
        return Ok(());
    }
    WATCHERS.put(ctx, &by_channel, &ctx.env().height);
    WATCHING.insert(ctx, &by_account);
    Ok(())
}

pub(crate) fn watched(
    ctx: &QueryCtx,
    account: AccountNumber,
    page: &PageRequest,
) -> Result<PageResponse<Resource>, Error> {
    let page = WATCHING
        .range_of(ctx, &account, page)?
        .map(|(_, root_key)| root_key);
    Ok(resources(page, |key| key.as_str()).map(|(resource, _)| resource))
}

pub(crate) fn following(
    ctx: &QueryCtx,
    account: AccountNumber,
    page: &PageRequest,
) -> Result<PageResponse<Resource>, Error> {
    let page = FOLLOWED
        .range_of(ctx, &account, page)?
        .map(|(_, root_key)| root_key);
    Ok(resources(page, |key| key.as_str()).map(|(resource, _)| resource))
}

pub(crate) fn chosen(
    ctx: &QueryCtx,
    account: AccountNumber,
    root_key: &str,
) -> Result<crate::Reply, Error> {
    let by_account = (account, root_key.to_owned());
    Ok(crate::Reply::Chosen {
        listening: LISTENING.has(ctx, &by_account),
        notices: NOTICES.get(ctx, &by_account)?,
    })
}

pub(crate) fn chosen_by(
    ctx: &QueryCtx,
    root_key: &str,
    accounts: &[AccountNumber],
) -> Result<crate::Reply, Error> {
    let mut chosen = Vec::new();
    for &account in accounts {
        let by_account = (account, root_key.to_owned());
        chosen.push(AccountChoice {
            account,
            listening: LISTENING.has(ctx, &by_account),
            notices: NOTICES.get(ctx, &by_account)?,
        });
    }
    Ok(crate::Reply::ChosenBy(chosen))
}

pub(crate) fn notices_cut(
    ctx: &QueryCtx,
    account: AccountNumber,
    page: &PageRequest,
) -> Result<PageResponse<(Resource, Notices)>, Error> {
    let page = NOTICES.range_of(ctx, &account, page)?;
    Ok(resources(page, |((_, key), _)| key.as_str())
        .map(|(resource, (_, notices))| (resource, notices)))
}

pub(crate) fn note(ctx: &ExecCtx, row: &MsgRow) -> Result<(), Error> {
    let wrote_in_the_timeline = match (row.thread, &row.author, row.notice()) {
        (None, Principal::Account(account), None) => Some(*account),
        _ => None,
    };
    if let Some(account) = wrote_in_the_timeline {
        crate::order::note_posted_in(ctx, account, &crate::state::seq_key(&row.root_key));
    }
    crate::discussion::note(ctx, row)
}

pub(crate) fn followed(
    ctx: &QueryCtx,
    root_key: String,
    account: AccountNumber,
    roots: &[u64],
) -> Result<Followed, Error> {
    let me = Principal::Account(account);
    let room = crate::opened::follows(ctx, &root_key, account).then_some(0);
    let mut threads = Vec::new();
    for &root in roots {
        let taking_part = (root_key.clone(), Some(root), me.clone());
        let since = TAKING_PART.get(ctx, &taking_part)?;
        threads.extend(since.map(|since| (root, since)));
    }
    let direct =
        crate::opened::peers(ctx, &root_key)?.is_some_and(|peers| peers.contains(&account));
    Ok(Followed {
        room,
        direct,
        threads,
    })
}

pub(crate) fn listeners(ctx: &QueryCtx, row: &MsgRow) -> Result<Vec<AccountNumber>, Error> {
    let hearing = crate::hearing::hearing_all(ctx, &row.root_key, row.height)?;
    Ok(hearing.into_iter().collect())
}

/// Whom a call to the room reaches: its people, and its agents where a person wrote it.
#[derive(Default)]
pub(crate) struct InRoom {
    pub(crate) agents: Vec<AccountNumber>,
    pub(crate) people: Vec<AccountNumber>,
}

pub(crate) fn in_room(ctx: &QueryCtx, row: &MsgRow) -> Result<InRoom, Error> {
    let id = crate::address::resource_key(&row.root_key).to_owned();
    let mut in_room: BTreeSet<AccountNumber> = listeners(ctx, row)?.into_iter().collect();
    for (_, who) in FOLLOWING.scan(ctx, FOLLOWING.prefix_of(&id))? {
        in_room.insert(who);
    }
    let mut room = InRoom::default();
    let mut agents = Vec::new();
    for account in in_room {
        match manager(ctx, account)?.is_some() {
            true => agents.push(account),
            false => room.people.push(account),
        }
    }
    let by_a_person = match row.author {
        Principal::Account(author) => crate::foreign::is_a_person(ctx, author)?,
        Principal::Root => false,
    };
    if by_a_person {
        room.agents = crate::asked::members(ctx, &row.root_key, agents)?;
    }
    Ok(room)
}

pub(crate) fn watchers(ctx: &QueryCtx, row: &MsgRow) -> Result<Vec<AccountNumber>, Error> {
    let resource_key = crate::address::resource_key(&row.root_key).to_owned();
    let watching = WATCHERS.scan(ctx, WATCHERS.prefix_of(&resource_key))?;
    Ok(watching
        .into_iter()
        .filter(|(_, since)| *since <= row.height)
        .map(|((_, account), _)| account)
        .collect())
}
