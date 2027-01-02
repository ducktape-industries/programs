//! The accounts added to this node, taken each time they move: each one the event names that waits is
//! opened by the host for this placement, and a key shown to its provider, before HOLD, since a
//! provider answers when it likes; any other that waits is its own event's. Under HOLD, read whole at
//! the run's head, what still waits of them is kept in the `accounts` secret and said Ready, or Failed
//! with why. One that holds nothing is not kept, since the chain says all there is of it. One the chain no longer holds here leaves the secret, its grant too. What a run
//! broke over is said Failed under HOLD, so nothing is shown there.
use abi::role::halo::FollowAsk;
use contract::address::same_server;
use contract::{Kind, Op, Registered, Sealed, State};
use program::{Ctx, Error, QueryCtx};
use std::collections::BTreeSet;

use crate::accounts::{self, Account, Auth, Grant, Owned};
use crate::{answer, hosted};

pub(crate) const FOLLOWED: u32 = 1;

pub(crate) fn following(program: &str, node: &[u8]) -> FollowAsk {
    let node = node.to_vec();
    FollowAsk {
        id: FOLLOWED,
        program: program.to_owned(),
        prefixes: vec![model::WAITING.key(&node), model::ON_NODE.key(&node)],
    }
}

pub(crate) fn merged(mut kept: Vec<Account>, taken: Account) -> Vec<Account> {
    kept.retain(|account| account.key() != taken.key());
    kept.push(taken);
    kept
}

pub(crate) fn reconciled(
    kept: Vec<Account>,
    on_node: &[(String, String)],
) -> (Vec<Account>, Vec<Account>) {
    kept.into_iter()
        .partition(|account| on_node.contains(&account.key()))
}

/// The account that was sealed, held to what the chain says of it: whose it is, its name, and the server
/// its key goes to, which an owner of the network or the address's own adapter let it call.
pub(crate) fn checked(sealed: &Sealed, base: &str, opened: &[u8]) -> Result<Account, String> {
    let Owned { owner, account } = accounts::unquoted(opened).map_err(|why| {
        format!("what was sealed is not an account with owner, name, base and auth: {why}")
    })?;
    if owner != sealed.owner {
        return Err(format!(
            "the sealed account is not account {}'s, which added it",
            sealed.owner
        ));
    }
    if account.name != sealed.name || !same_server(&account.base, base) {
        return Err(format!(
            "the sealed account is not {} {} at {base}, which it was added as",
            sealed.provider, sealed.name
        ));
    }
    Ok(Account {
        provider: sealed.provider.clone(),
        ..account
    })
}

pub(crate) fn verified(account: &Account, id: &Registered, kind: Kind) -> Result<(), Error> {
    if account.registered() != *id {
        return Err(program::invalid(
            "the credential belongs to a different registration",
        ));
    }
    if account.kind() != kind {
        return Err(program::invalid(
            "the credential kind differs from the registered kind",
        ));
    }
    Ok(())
}

/// The account that was sealed, to be kept here. None: nothing was, as it holds nothing.
async fn opened(
    ctx: &Ctx,
    sealed: &Sealed,
    id: &Registered,
    added: &model::Kept,
) -> Result<Option<Account>, Error> {
    if sealed.sealed.is_empty() {
        return unsealed(id, added).map(|_| None);
    }
    let value = hosted::opened(ctx, sealed.sealed.clone()).await?;
    let mut account = checked(sealed, added.base(), &value).map_err(program::invalid)?;
    account.registration = id.number;
    if let Auth::Grant(grant) = &mut account.auth {
        grant.renewal = None;
        grant.tried_early = false;
    }
    verified(&account, id, added.kind())?;
    Ok(Some(account))
}

/// An account that holds nothing is what the chain says of it, whole.
pub(crate) fn unsealed(id: &Registered, added: &model::Kept) -> Result<Account, Error> {
    let account = Account {
        registration: id.number,
        name: id.name.clone(),
        provider: id.provider.clone(),
        base: added.base().to_owned(),
        auth: Auth::None,
        headers: Vec::new(),
    };
    verified(&account, id, added.kind())?;
    Ok(account)
}

fn waiting(ctx: &QueryCtx, node: &[u8]) -> Result<Vec<Registered>, Error> {
    let asked = model::WAITING.prefix_of(&node.to_vec());
    let asked = model::WAITING
        .rows_of(ctx, &ctx.env().program, asked)?
        .into_iter();
    asked.map(|(_, key)| registration(ctx, &key)).collect()
}

async fn shown(ctx: &Ctx, id: &Registered) -> Result<Option<Account>, Error> {
    let program = &ctx.env().program;
    let key = id.key();
    let added = model::ACCOUNTS.row_of(ctx, program, &key)?;
    let added = added.ok_or_else(|| program::not_found("the account is no longer here"))?;
    let sealed = Sealed {
        provider: id.provider.clone(),
        name: id.name.clone(),
        owner: added.owner(),
        sealed: model::SEALED
            .row_of(ctx, program, &key)?
            .unwrap_or_default(),
    };
    let Some(account) = opened(ctx, &sealed, id, &added).await? else {
        return Ok(None);
    };
    match answer::key_refused(ctx, &account).await {
        Some(why) => Err(program::invalid(why)),
        None => Ok(Some(account)),
    }
}

async fn forgotten(ctx: &Ctx, account: &Account) -> Result<(), Error> {
    if !matches!(account.auth, Auth::Grant(_)) {
        return Ok(());
    }
    let secret = accounts::grant_secret(ctx, &account.registered());
    hosted::keep(ctx, &secret, Vec::new()).await
}

pub(crate) fn registration(ctx: &QueryCtx, key: &(String, String)) -> Result<Registered, Error> {
    let number = model::NUMBER.row_of(ctx, &ctx.env().program, key)?;
    Ok(model::registered(key, number.map(|row| row.number)))
}

pub(crate) fn renewable(ctx: &QueryCtx, id: &Registered) -> Result<bool, Error> {
    let program = &ctx.env().program;
    let key = id.key();
    if !model::VERIFIED.row_of(ctx, program, &key)? || registration(ctx, &key)? != *id {
        return Ok(false);
    }
    let lapse = model::LAPSES.row_of(ctx, program, &key)?;
    Ok(model::ACCOUNTS
        .row_of(ctx, program, &key)?
        .is_some_and(|account| account.is_renewed(lapse.as_ref())))
}

pub(crate) fn is_renewal_under_way(ctx: &QueryCtx, id: &Registered) -> Result<bool, Error> {
    let said = model::RENEWALS.row_of(ctx, &ctx.env().program, &id.key())?;
    Ok(model::is_under_way(said, ctx.env().time))
}

pub(crate) fn continuing<'a>(
    original: &'a Grant,
    rotated: Option<&'a Grant>,
    unique: bool,
    now: u64,
) -> Result<Option<&'a Grant>, Error> {
    let used = rotated.filter(|grant| original.replaced_by(grant));
    let active = used.unwrap_or(original);
    if active.refused.is_some() || active.access.is_empty() || active.expires_at <= now {
        return Err(program::invalid(
            "the former login is not active; sign in again",
        ));
    }
    let Some(latest) = used else { return Ok(None) };
    let matches = original.token_url == latest.token_url
        && original.client_id == latest.client_id
        && original.header == latest.header
        && original.prefix == latest.prefix
        && original.scopes == latest.scopes
        && original.form == latest.form;
    if !unique || !matches {
        return Err(program::invalid(
            "could not match the former login; sign in again",
        ));
    }
    Ok(Some(latest))
}

async fn inherited(
    ctx: &Ctx,
    id: &Registered,
    kind: Kind,
    accounts: &[Account],
) -> Result<(), Error> {
    let account = accounts
        .iter()
        .find(|entry| entry.registered() == *id)
        .ok_or_else(|| program::not_found("the node holds no matching login; sign in again"))?;
    verified(account, id, kind)?;
    let Auth::Grant(original) = &account.auth else {
        return Ok(());
    };
    if id.number.is_some() {
        return Ok(());
    }
    let secret = accounts::grant_secret(ctx, id);
    if let Some(carried) = accounts::rotated(ctx, &secret).await? {
        continuing(original, Some(&carried), true, ctx.env().time)?;
        return Ok(());
    }
    let legacy = accounts::former_secret(&id.name);
    let rotated = accounts::rotated(ctx, &legacy).await?;
    let unique = accounts
        .iter()
        .filter(|other| other.name == id.name)
        .count()
        == 1;
    if let Some(latest) = continuing(original, rotated.as_ref(), unique, ctx.env().time)? {
        let bytes = serde_json::to_vec(latest).map_err(|e| program::invalid(e.to_string()))?;
        hosted::keep(ctx, &secret, bytes).await?;
        hosted::keep(ctx, &legacy, Vec::new()).await?;
    }
    Ok(())
}

async fn report(ctx: &Ctx, said: Vec<(Registered, State)>) -> Result<(), Error> {
    if said.is_empty() {
        return Ok(());
    }
    for batch in said.chunks(abi::role::halo::MAX_PAGE as usize) {
        hosted::land(ctx, &Op::Checked(batch.to_vec())).await?;
    }
    Ok(())
}

pub(crate) async fn taken(
    ctx: &Ctx,
    node: &[u8],
    writes: &[(Vec<u8>, Option<Vec<u8>>)],
) -> Result<(), Error> {
    let named = written_here(node, writes)?;
    let mut asked = waiting(ctx, node)?;
    asked.retain(|id| named.contains(&id.key()));
    let shown = program::all(asked.iter().map(|id| shown(ctx, id))).await;
    hosted::hold(ctx).await?;
    settled(ctx, node, asked.into_iter().zip(shown)).await
}

async fn settled(
    ctx: &Ctx,
    node: &[u8],
    shown: impl IntoIterator<Item = (Registered, Result<Option<Account>, Error>)>,
) -> Result<(), Error> {
    let node = node.to_vec();
    let waiting = waiting(ctx, &node)?;
    let on_node = on_node(ctx, &node)?;
    let before = accounts::kept(ctx).await?;
    let here = accounts::rows_here(ctx, &node)?;
    let kept = accounts::as_added(before.clone(), &here);
    let (mut now, gone) = reconciled(kept.clone(), &on_node);
    for account in &gone {
        forgotten(ctx, account).await?;
    }
    let mut said = Vec::new();
    for key in &on_node {
        if model::VERIFIED.row_of(ctx, &ctx.env().program, key)? {
            continue;
        }
        let Some(current) = model::ACCOUNTS.row_of(ctx, &ctx.env().program, key)? else {
            continue;
        };
        if !matches!(current.state(), State::Ready) {
            continue;
        }
        let id = registration(ctx, key)?;
        let state = match inherited(ctx, &id, current.kind(), &kept).await {
            Ok(()) => State::Ready,
            Err(error) => State::Failed(error.message),
        };
        said.push((id, state));
    }
    for (id, opened) in shown {
        if !waiting.contains(&id) {
            continue;
        }
        let previous = now.iter().position(|account| account.key() == id.key());
        if let Some(index) = previous {
            let account = now.remove(index);
            if account.registered() != id {
                forgotten(ctx, &account).await?;
            }
        }
        let state = match opened {
            Ok(account) => {
                if let Some(account) = account {
                    now = merged(now, account);
                }
                State::Ready
            }
            Err(error) => State::Failed(error.message),
        };
        said.push((id, state));
    }
    if now != before {
        accounts::keep_all(ctx, &now).await?;
    }
    report(ctx, said).await?;
    offered(ctx, &on_node).await
}

pub(crate) fn on_node(ctx: &QueryCtx, node: &Vec<u8>) -> Result<Vec<(String, String)>, Error> {
    let rows = model::ON_NODE.prefix_of(node);
    let rows = model::ON_NODE.rows_of(ctx, &ctx.env().program, rows)?;
    Ok(rows.into_iter().map(|(_, key)| key).collect())
}

pub(crate) async fn offered(ctx: &Ctx, on_node: &[(String, String)]) -> Result<(), Error> {
    let program = &ctx.env().program;
    let mut providers = BTreeSet::new();
    for key in on_node {
        let account = model::ACCOUNTS.row_of(ctx, program, key)?;
        let ready = account.is_some_and(|account| account.state() == &State::Ready);
        if ready && model::VERIFIED.row_of(ctx, program, key)? {
            providers.insert(key.0.clone());
        }
    }
    for provider in providers {
        if model::holds_calls(ctx, program, &provider)? {
            hosted::land(ctx, &Op::Unroutable { provider }).await?;
        }
    }
    Ok(())
}

pub(crate) fn written_here(
    node: &[u8],
    writes: &[(Vec<u8>, Option<Vec<u8>>)],
) -> Result<BTreeSet<(String, String)>, Error> {
    let mut written = BTreeSet::new();
    for (raw, value) in writes {
        if value.is_none() {
            continue;
        }
        let row = if model::WAITING.owns(raw) {
            model::WAITING.key_of(raw)?
        } else if model::ON_NODE.owns(raw) {
            model::ON_NODE.key_of(raw)?
        } else {
            continue;
        };
        if row.0 == node {
            written.insert(row.1);
        }
    }
    Ok(written)
}

pub(crate) fn unchecked(
    key: &(String, String),
    verified: bool,
    version: Option<model::Generation>,
    height: u64,
) -> Option<Registered> {
    let replaced = version.as_ref().is_some_and(|row| row.added > height);
    match verified || replaced {
        true => None,
        false => Some(model::registered(key, version.map(|row| row.number))),
    }
}

pub(crate) fn checks_left(
    ctx: &QueryCtx,
    node: &[u8],
    height: u64,
    writes: &[(Vec<u8>, Option<Vec<u8>>)],
) -> Result<Vec<Registered>, Error> {
    let program = &ctx.env().program;
    let mut left = Vec::new();
    for key in written_here(node, writes)? {
        if !model::ON_NODE.row_of(ctx, program, &(node.to_vec(), key.clone()))? {
            continue;
        }
        let verified = model::VERIFIED.row_of(ctx, program, &key)?;
        let version = model::NUMBER.row_of(ctx, program, &key)?;
        left.extend(unchecked(&key, verified, version, height));
    }
    Ok(left)
}

pub(crate) async fn unanswered(
    ctx: &Ctx,
    node: &[u8],
    height: u64,
    writes: &[(Vec<u8>, Option<Vec<u8>>)],
    why: String,
) -> Result<(), Error> {
    hosted::hold(ctx).await?;
    let failures = checks_left(ctx, node, height, writes)?
        .into_iter()
        .map(|id| (id, State::Failed(why.clone())))
        .collect();
    report(ctx, failures).await?;
    settled(ctx, node, []).await
}
