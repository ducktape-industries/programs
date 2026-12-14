//! Each held account's usage as its provider answers it when model asks: a Claude login's OAuth
//! usage and a ChatGPT login's Codex usage, each window's share in millionths with its reset; an API
//! key has none to read. What this node read goes to model as one Usage op.
use abi::role::halo::FollowAsk;
use abi::role::halo::http::{Head, Method};
use contract::usage::{Source, windows_of};
use contract::{Op, Reading, UsageWindow, Used};
use program::{Ctx, Error};

use crate::accounts::{self, Account, Auth, Reached};
use crate::hosted;

pub(crate) const FOLLOWED: u32 = 2;

pub(crate) fn following(program: &str) -> FollowAsk {
    FollowAsk {
        id: FOLLOWED,
        program: program.to_owned(),
        prefixes: vec![model::USAGE_ASKED.key()],
    }
}

pub(crate) fn source_of(account: &Account) -> Result<Source, String> {
    let provider = account.key().map(|(provider, _)| provider);
    match (&account.auth, provider.as_deref()) {
        (Auth::Grant(_), Some("anthropic")) => Ok(Source::ClaudeLogin),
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

async fn windows_read(
    ctx: &Ctx,
    account: &Account,
    now_ms: u64,
) -> Result<Vec<UsageWindow>, String> {
    let source = source_of(account)?;
    let mut headers = match accounts::reached(account, now_ms) {
        Reached::Credential(headers) => headers,
        Reached::Refused(why) | Reached::Expired(why) => return Err(why),
    };
    headers.extend(source.headers());
    let head = Head {
        method: Method::Get,
        target: source.address().to_owned(),
        headers,
    };
    let opened = hosted::open(ctx, &head, Vec::new())
        .await
        .map_err(|error| error.message)?;
    let answered = hosted::whole(ctx, opened.stream)
        .await
        .map_err(|error| error.message)?;
    windows_of(source, opened.status, &answered)
}

pub(crate) async fn read(ctx: &Ctx) -> Result<(), Error> {
    let now_ms = ctx.env().time;
    let mut providers: Vec<String> = accounts::kept(ctx)
        .await?
        .iter()
        .filter_map(|account| account.key().map(|(provider, _)| provider))
        .collect();
    providers.sort();
    providers.dedup();
    let mut used = Vec::new();
    for provider in providers {
        for account in accounts::held(ctx, &provider).await? {
            let reading = reading_of(ctx, &account, now_ms).await;
            used.push(Used {
                provider: provider.clone(),
                name: account.name.clone(),
                reading,
                at: now_ms,
            });
        }
    }
    if used.is_empty() {
        return Ok(());
    }
    hosted::land(ctx, &Op::Usage(used)).await.map(drop)
}
