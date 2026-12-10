//! The accounts added to this node, taken under HOLD each time they move, read whole at the run's
//! head: each waiting one is opened by the host for this placement, kept in the `accounts` secret and
//! said Ready, or Failed with why; one the chain no longer holds here leaves the secret, its grant too.
use abi::role::halo::FollowAsk;
use contract::{Op, Sealed, State};
use program::{Ctx, Error};

use crate::accounts::{self, ACCOUNTS, Account, Auth};
use crate::hosted;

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
    kept.into_iter().partition(|account| {
        let before = (account.service.clone(), account.name.clone());
        account.key().is_some_and(|key| on_node.contains(&key)) || on_node.contains(&before)
    })
}

pub(crate) fn checked(sealed: &Sealed, opened: &[u8]) -> Result<Account, String> {
    let account: Account = serde_json::from_slice(opened)
        .map_err(|error| format!("the sealed account is not an account: {error}"))?;
    let added_as = (sealed.provider.clone(), sealed.name.clone());
    match account.key() == Some(added_as) {
        true => Ok(account),
        false => Err(format!(
            "the sealed account is {} at {}, not {} {}",
            account.name, account.base, sealed.provider, sealed.name
        )),
    }
}

async fn opened(ctx: &Ctx, sealed: &Sealed) -> Result<Account, String> {
    let value = hosted::opened(ctx, sealed.sealed.clone())
        .await
        .map_err(|error| error.message)?;
    checked(sealed, &value)
}

async fn forgotten(ctx: &Ctx, account: &Account) -> Result<(), Error> {
    match account.auth {
        Auth::Grant(_) => {
            hosted::keep(ctx, &accounts::grant_secret(&account.name), Vec::new()).await
        }
        Auth::None | Auth::Key { .. } => Ok(()),
    }
}

pub(crate) async fn taken(ctx: &Ctx, node: &[u8]) -> Result<(), Error> {
    hosted::hold(ctx).await?;
    let node = node.to_vec();
    let asked = model::WAITING.rows_of(ctx, &ctx.env().program, model::WAITING.prefix_of(&node))?;
    let mut waiting = Vec::with_capacity(asked.len());
    for (_, key) in asked {
        let Some(kept) = model::ACCOUNTS.row_of(ctx, &ctx.env().program, &key)? else {
            continue;
        };
        let sealed = model::SEALED.row_of(ctx, &ctx.env().program, &key)?;
        waiting.push(Sealed {
            provider: key.0,
            name: key.1,
            owner: kept.owner(),
            sealed: sealed.unwrap_or_default(),
        });
    }
    let on_node: Vec<(String, String)> = model::ON_NODE
        .rows_of(ctx, &ctx.env().program, model::ON_NODE.prefix_of(&node))?
        .into_iter()
        .map(|(_, key)| key)
        .collect();
    let kept = accounts::kept(ctx).await?;
    let (mut now, gone) = reconciled(kept.clone(), &on_node);
    for account in &gone {
        forgotten(ctx, account).await?;
    }
    let mut said = Vec::new();
    for sealed in waiting {
        let state = match opened(ctx, &sealed).await {
            Ok(account) => {
                forgotten(ctx, &account).await?;
                now = merged(now, account);
                State::Ready
            }
            Err(why) => State::Failed(why),
        };
        said.push(Op::Account {
            provider: sealed.provider,
            name: sealed.name,
            state,
        });
    }
    if now != kept {
        let text = serde_json::to_vec_pretty(&now).unwrap_or_default();
        hosted::keep(ctx, ACCOUNTS, text).await?;
    }
    for op in &said {
        hosted::submit(ctx, op).await?;
    }
    Ok(())
}

pub(crate) fn added_waiting(
    writes: &[(Vec<u8>, Option<Vec<u8>>)],
) -> Result<Vec<(String, String)>, Error> {
    (writes.iter())
        .filter(|(raw, value)| value.is_some() && model::WAITING.owns(raw))
        .map(|(raw, _)| model::WAITING.key_of(raw).map(|(_, key)| key))
        .collect()
}

pub(crate) async fn unanswered(
    ctx: &Ctx,
    node: &[u8],
    writes: &[(Vec<u8>, Option<Vec<u8>>)],
    why: String,
) -> Result<(), Error> {
    hosted::hold(ctx).await?;
    for key in added_waiting(writes)? {
        let still =
            model::WAITING.row_of(ctx, &ctx.env().program, &(node.to_vec(), key.clone()))?;
        if !still {
            continue;
        }
        let state = State::Failed(why.clone());
        let (provider, name) = key;
        let op = Op::Account {
            provider,
            name,
            state,
        };
        hosted::submit(ctx, &op).await?;
    }
    Ok(())
}
