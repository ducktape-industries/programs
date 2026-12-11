//! Each held account's usage as its provider answers it when model asks: a Claude login's OAuth
//! usage and a ChatGPT login's Codex usage, each window's share in millionths with its reset; an API
//! key has none to read. What this node read goes to model as one Usage op.
use abi::role::halo::FollowAsk;
use abi::role::halo::http::{Head, Method};
use contract::{Op, Reading, UsageWindow, Used};
use program::{Ctx, Error};
use serde_json::Value;

use crate::accounts::{self, Account, Auth, Reached};
use crate::hosted;

pub(crate) const FOLLOWED: u32 = 2;
const CLAUDE_USAGE: &str = "https://api.anthropic.com/api/oauth/usage";
const CLAUDE_BETA: (&str, &str) = ("anthropic-beta", "oauth-2025-04-20");
const CHATGPT_USAGE: &str = "https://chatgpt.com/backend-api/wham/usage";
const CLAUDE_WINDOWS: [&str; 4] = [
    "five_hour",
    "seven_day",
    "seven_day_opus",
    "seven_day_sonnet",
];
const CHATGPT_WINDOWS: [&str; 2] = ["primary_window", "secondary_window"];
const MILLIONTHS_PER_PERCENT: f64 = 10_000.;

pub(crate) fn following(program: &str) -> FollowAsk {
    FollowAsk {
        id: FOLLOWED,
        program: program.to_owned(),
        prefixes: vec![model::USAGE_ASKED.key()],
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Source {
    ClaudeLogin,
    ChatGptLogin,
}

impl Source {
    fn address(self) -> &'static str {
        match self {
            Source::ClaudeLogin => CLAUDE_USAGE,
            Source::ChatGptLogin => CHATGPT_USAGE,
        }
    }

    fn headers(self) -> Vec<(String, String)> {
        match self {
            Source::ClaudeLogin => vec![(CLAUDE_BETA.0.to_owned(), CLAUDE_BETA.1.to_owned())],
            Source::ChatGptLogin => Vec::new(),
        }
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

pub(crate) fn windows_of(
    source: Source,
    status: u16,
    answered: &[u8],
) -> Result<Vec<UsageWindow>, String> {
    if !(200..300).contains(&status) {
        let words: String = String::from_utf8_lossy(answered)
            .chars()
            .take(300)
            .collect();
        return Err(format!("{} answered {status}: {words}", source.address()));
    }
    let value: Value = serde_json::from_slice(answered)
        .map_err(|error| format!("{} answered no JSON: {error}", source.address()))?;
    match source {
        Source::ClaudeLogin => claude_windows(&value),
        Source::ChatGptLogin => chatgpt_windows(&value),
    }
}

fn millionths(percent: f64) -> u64 {
    (percent.max(0.) * MILLIONTHS_PER_PERCENT).round() as u64
}

fn present<'a>(value: &'a Value, name: &str) -> Option<&'a Value> {
    value.get(name).filter(|window| !window.is_null())
}

fn claude_windows(value: &Value) -> Result<Vec<UsageWindow>, String> {
    let mut windows = Vec::new();
    for name in CLAUDE_WINDOWS {
        let Some(window) = present(value, name) else {
            continue;
        };
        let percent = window
            .get("utilization")
            .and_then(Value::as_f64)
            .ok_or_else(|| format!("{name} has no utilization"))?;
        let reset = match window.get("resets_at").and_then(Value::as_str) {
            Some(text) => unix_ms(text)
                .ok_or_else(|| format!("{name} resets at {text}, which is no RFC 3339 time"))?,
            None => 0,
        };
        windows.push(UsageWindow {
            name: name.to_owned(),
            used: millionths(percent),
            reset,
        });
    }
    Ok(windows)
}

fn chatgpt_windows(value: &Value) -> Result<Vec<UsageWindow>, String> {
    let limits = present(value, "rate_limit").ok_or("the answer has no rate_limit")?;
    let mut windows = Vec::new();
    for name in CHATGPT_WINDOWS {
        let Some(window) = present(limits, name) else {
            continue;
        };
        let percent = window
            .get("used_percent")
            .and_then(Value::as_f64)
            .ok_or_else(|| format!("{name} has no used_percent"))?;
        let reset = window
            .get("reset_at")
            .and_then(Value::as_u64)
            .map_or(0, |seconds| seconds.saturating_mul(1000));
        windows.push(UsageWindow {
            name: name.to_owned(),
            used: millionths(percent),
            reset,
        });
    }
    Ok(windows)
}

fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let of_era = year - era * 400;
    let of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let of_era_days = of_era * 365 + of_era / 4 - of_era / 100 + of_year;
    era * 146_097 + of_era_days - 719_468
}

pub(crate) fn unix_ms(text: &str) -> Option<u64> {
    let number = |from: usize, to: usize| text.get(from..to)?.parse::<i64>().ok();
    let separated = text.get(4..5) == Some("-")
        && text.get(7..8) == Some("-")
        && matches!(text.get(10..11), Some("T" | "t" | " "))
        && text.get(13..14) == Some(":")
        && text.get(16..17) == Some(":");
    if !separated {
        return None;
    }
    let (year, month, day) = (number(0, 4)?, number(5, 7)?, number(8, 10)?);
    let (hour, minute, second) = (number(11, 13)?, number(14, 16)?, number(17, 19)?);
    let mut rest = text.get(19..)?;
    let mut millis = 0;
    if let Some(fraction) = rest.strip_prefix('.') {
        let digits = fraction
            .bytes()
            .take_while(|byte| byte.is_ascii_digit())
            .count();
        let first: String = fraction[..digits]
            .chars()
            .chain("000".chars())
            .take(3)
            .collect();
        millis = first.parse::<i64>().ok()?;
        rest = &fraction[digits..];
    }
    let offset_minutes = match rest {
        "Z" | "z" => 0,
        _ if rest.len() == 6 && rest.get(3..4) == Some(":") => {
            let sign = match rest.get(0..1)? {
                "+" => 1,
                "-" => -1,
                _ => return None,
            };
            sign * (rest.get(1..3)?.parse::<i64>().ok()? * 60
                + rest.get(4..6)?.parse::<i64>().ok()?)
        }
        _ => return None,
    };
    let days = days_from_civil(year, month, day);
    let seconds = days * 86_400 + hour * 3_600 + minute * 60 + second - offset_minutes * 60;
    u64::try_from(seconds * 1_000 + millis).ok()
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
