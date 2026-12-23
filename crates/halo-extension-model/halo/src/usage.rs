//! Follow only the outstanding checks on this node. Each check is for one registration at a fixed
//! observation revision and returns once, including failures and unsupported credentials.
use abi::role::halo::FollowAsk;
use abi::role::halo::http::{Head, Method};
use contract::usage::{Source, windows_of};
use contract::{Measurement, Op, Reading, UsageWindow};
use program::{Ctx, Error};

use crate::accounts::{self, Account, Auth, Reached};
use crate::hosted;

pub(crate) const FOLLOWED: u32 = 2;

pub(crate) fn following(program: &str, node: &[u8]) -> FollowAsk {
    FollowAsk {
        id: FOLLOWED,
        program: program.to_owned(),
        prefixes: vec![model::CHECKS.key(&node.to_vec())],
    }
}

pub(crate) fn source_of(account: &Account) -> Result<Source, String> {
    let provider = account.key().map(|(provider, _)| provider);
    match (&account.auth, provider.as_deref()) {
        (Auth::Grant(_), Some("anthropic")) => Ok(Source::ClaudeLogin),
        (Auth::Grant(_), Some("google")) => Ok(Source::GoogleLogin),
        (Auth::Grant(_), Some("openai")) if account.base.starts_with("https://chatgpt.com/") => {
            Ok(Source::ChatGptLogin)
        }
        (Auth::Grant(_), _) => Err(format!("a login at {} has no usage address", account.base)),
        (Auth::None | Auth::Key { .. }, _) => {
            Err("an API key has no usage its provider answers".to_owned())
        }
    }
}

async fn reading_of(ctx: &Ctx, account: &Account, now_ms: u64) -> Reading {
    match windows_read(ctx, account, now_ms).await {
        Ok(windows) => Reading::Windows(windows),
        Err(why) => Reading::Unread(why),
    }
}

pub(crate) async fn answered_by(
    ctx: &Ctx,
    account: &Account,
    source: Source,
    address: &str,
    now_ms: u64,
) -> Result<(u16, Vec<u8>), String> {
    let mut headers = match accounts::reached(account, now_ms) {
        Reached::Credential(headers) => headers,
        Reached::Refused(why) | Reached::Expired(why) => return Err(why),
    };
    headers.extend(source.headers());
    let head = Head {
        method: Method::Get,
        target: address.to_owned(),
        headers,
    };
    let opened = hosted::open(ctx, &head, Vec::new())
        .await
        .map_err(|error| error.message)?;
    let answered = hosted::whole(ctx, opened.stream)
        .await
        .map_err(|error| error.message)?;
    Ok((opened.status, answered))
}

async fn windows_read(
    ctx: &Ctx,
    account: &Account,
    now_ms: u64,
) -> Result<Vec<UsageWindow>, String> {
    let source = source_of(account)?;
    let (status, answered) = answered_by(ctx, account, source, source.address(), now_ms).await?;
    windows_of(source, status, &answered)
}

pub(crate) async fn changed(
    ctx: &Ctx,
    writes: Vec<(Vec<u8>, Option<Vec<u8>>)>,
    failure: Option<String>,
) -> Result<(), Error> {
    let rows = writes
        .into_iter()
        .filter_map(|(key, value)| Some((key, value?)))
        .collect();
    read(ctx, rows, failure).await
}

pub(crate) async fn read(
    ctx: &Ctx,
    rows: Vec<(Vec<u8>, Vec<u8>)>,
    failure: Option<String>,
) -> Result<(), Error> {
    if rows.is_empty() {
        return Ok(());
    }
    let mut requested = Vec::new();
    for (raw, bytes) in rows {
        let key = model::CHECKS.key_of(&raw)?;
        let check: model::Check = program::decoded(contract::PROGRAM, "Check", &bytes)?;
        let current = model::CHECKS.row_of(ctx, &ctx.env().program, &key)?;
        if current.as_ref() == Some(&check) {
            requested.push(check);
        }
    }
    if requested.is_empty() {
        return Ok(());
    }
    let renewal = accounts::renew(ctx).await;
    let announced = accounts::announced(ctx, &renewal).await;
    let held = match failure {
        Some(why) => Err(why),
        None => accounts::kept(ctx).await.map_err(|error| error.message),
    };
    let at = ctx.env().time;
    for batch in requested.chunks(abi::role::halo::MAX_PAGE as usize) {
        let reads = batch.iter().map(|check| async {
            let reading = match &held {
                Err(why) => Reading::Unread(why.clone()),
                Ok(held) => match accounts::credential(ctx, held, &check.account).await {
                    Ok(Some(account)) => reading_of(ctx, &account, at).await,
                    Ok(None) => Reading::Unread("The node no longer holds this login.".into()),
                    Err(error) => Reading::Unread(error.message),
                },
            };
            let reading = match (reading, &renewal.failed) {
                (Reading::Unread(_), Some(error)) => Reading::Unread(error.message.clone()),
                (reading, _) => reading,
            };
            Measurement {
                account: check.account.clone(),
                since: check.since,
                at,
                reading,
            }
        });
        let measurements = program::all(reads).await;
        hosted::land(ctx, &Op::Measured(measurements)).await?;
    }
    announced
}
