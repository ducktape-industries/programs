//! Who hears each conversation: each account's notify level there, All (`Listen`), Mentions (the
//! default) or Off (`SetNotices`), one choice; and where it is ([`followed`]): in the conversation
//! once it follows it, in a thread once it wrote the root, replied or was mentioned there.
use std::collections::BTreeSet;

use ::program::{Error, ExecCtx, QueryCtx, invalid, unauthorized, unexpected_reply};
use identity_contract as role;

use crate::attributed::mentioned;
use crate::state::{
    FOLLOWING, LAST_RESPONDERS, LISTENERS, LISTENING, MENTIONED, NOTICES, PARTICIPANTS, Stored,
    WATCHERS, WATCHING, stored,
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
        return Err(invalid("a room is heard whole or cut, never both"));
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
    if sender == account || manager(ctx, account)? == Some(sender) {
        return Ok(());
    }
    Err(unauthorized(format!(
        "what account {account} hears is its own choice or its manager's"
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

pub(crate) fn note(ctx: &ExecCtx, row: &MsgRow) {
    let Some(root) = row.thread else {
        if let Principal::Account(account) = row.author {
            crate::order::note_posted_in(ctx, account, &crate::state::seq_key(&row.root_key));
        }
        return;
    };
    for number in mentioned(&row.blocks) {
        let key = (
            crate::state::seq_key(&row.root_key),
            root,
            Principal::Account(number),
        );
        if !MENTIONED.has(ctx, &key) {
            MENTIONED.put(ctx, &key, &row.seq);
        }
    }
}

pub(crate) fn author_kind(ctx: &QueryCtx, row: &MsgRow) -> Result<Option<role::Kind>, Error> {
    match row.author {
        Principal::Account(author) => kind(ctx, author),
        Principal::Root => Ok(None),
    }
}

pub(crate) fn responded(
    ctx: &ExecCtx,
    row: &MsgRow,
    author: Option<&role::Kind>,
) -> Result<(), Error> {
    let Principal::Account(agent) = row.author else {
        return Ok(());
    };
    let by_agent = matches!(author, Some(role::Kind::Program { .. }));
    if !by_agent {
        return Ok(());
    }
    let own_thread = row.thread.is_none().then_some(row.seq);
    let parts = [Some(row.thread), own_thread.map(Some)];
    for thread in parts.into_iter().flatten() {
        hold(ctx, row, thread, agent)?;
    }
    Ok(())
}

pub(crate) fn tagged(ctx: &ExecCtx, row: &MsgRow, agent: AccountNumber) -> Result<(), Error> {
    hold(ctx, row, Some(row.thread.unwrap_or(row.seq)), agent)
}

fn hold(
    ctx: &ExecCtx,
    row: &MsgRow,
    thread: Option<u64>,
    agent: AccountNumber,
) -> Result<(), Error> {
    let part = (row.root_key.clone(), thread);
    let newest = (LAST_RESPONDERS.get(ctx, &part)?).is_none_or(|(_, seq)| seq < row.seq);
    if newest {
        LAST_RESPONDERS.put(ctx, &part, &(agent, row.seq));
    }
    Ok(())
}

pub(crate) fn last_responder(ctx: &QueryCtx, row: &MsgRow) -> Result<Option<AccountNumber>, Error> {
    let part = (row.root_key.clone(), row.thread);
    Ok(LAST_RESPONDERS.get(ctx, &part)?.map(|(agent, _)| agent))
}

pub(crate) fn fill_responders(
    ctx: &ExecCtx,
    from: Option<(String, u64)>,
    limit: u32,
) -> Result<(), Error> {
    let mut range = crate::state::MESSAGES.prefix_of(&());
    if let Some(from) = &from {
        range.start = crate::state::MESSAGES.key(from);
    }
    let read = crate::state::MESSAGES.scan(ctx, range.limit(u64::from(limit) + 1))?;
    let mut rows = read.into_iter();
    let mut kinds = std::collections::BTreeMap::new();
    for (_, kept) in rows.by_ref().take(limit as usize) {
        let row = kept.row();
        let Principal::Account(author) = row.author else {
            continue;
        };
        let known = kinds.get(&author).cloned();
        let author_kind = match known {
            Some(kind) => kind,
            None => {
                let read = kind(ctx, author)?;
                kinds.insert(author, read.clone());
                read
            }
        };
        responded(ctx, &row, author_kind.as_ref())?;
    }
    let next = rows.next().map(|(key, _)| key);
    ctx.set_return_data(abi::encode(&next));
    Ok(())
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
        let Some(row) = stored(ctx, &(root_key.clone(), root))?.map(Stored::row) else {
            continue;
        };
        let rooted = row.author == me || mentioned(&row.blocks).any(|number| number == account);
        let thread = (root_key.clone(), root, me.clone());
        let replied = PARTICIPANTS.get(ctx, &thread)?;
        let mentioned = MENTIONED.get(ctx, &thread)?;
        let since = [rooted.then_some(root), replied, mentioned]
            .into_iter()
            .flatten()
            .min();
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
    for account in in_room {
        match manager(ctx, account)?.is_some() {
            true => room.agents.push(account),
            false => room.people.push(account),
        }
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
