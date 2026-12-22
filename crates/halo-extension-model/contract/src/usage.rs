//! The provider usage read by a login before genesis and by its node afterwards: every item the
//! provider's answer holds is kept under the provider's own name, a window that states its length
//! named by it, so an item no code here knows still reaches model.
pub use model_wire::budget::{minutes_of, period};

use serde_json::Value;

use crate::UsageWindow;

#[cfg(test)]
mod tests;

const CLAUDE_USAGE: &str = "https://api.anthropic.com/api/oauth/usage";
const CLAUDE_BETA: (&str, &str) = ("anthropic-beta", "oauth-2025-04-20");
const CHATGPT_USAGE: &str = "https://chatgpt.com/backend-api/wham/usage";
const GOOGLE_USAGE: &str = "https://generativelanguage.googleapis.com/v1alpha:getUsagePerUserQuota";
pub const MONTHLY: &str = "monthly";
const CLAUDE_WINDOWS: [&str; 4] = [
    "five_hour",
    "seven_day",
    "seven_day_opus",
    "seven_day_sonnet",
];
const SHARES: [&str; 2] = ["utilization", "used_percent"];
const NAMES: [&str; 4] = ["name", "kind", "type", "id"];
const DEPTH: usize = 4;
const MILLIONTHS_PER_PERCENT: f64 = 10_000.;
const FULL_IN_MILLIONTHS: u64 = 1_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    ClaudeLogin,
    ChatGptLogin,
    GoogleLogin,
}

impl Source {
    pub fn address(self) -> &'static str {
        match self {
            Source::ClaudeLogin => CLAUDE_USAGE,
            Source::ChatGptLogin => CHATGPT_USAGE,
            Source::GoogleLogin => GOOGLE_USAGE,
        }
    }

    pub fn headers(self) -> Vec<(String, String)> {
        match self {
            Source::ClaudeLogin => vec![(CLAUDE_BETA.0.to_owned(), CLAUDE_BETA.1.to_owned())],
            Source::ChatGptLogin | Source::GoogleLogin => Vec::new(),
        }
    }

    pub fn family(self) -> &'static str {
        match self {
            Source::ClaudeLogin | Source::GoogleLogin => "",
            Source::ChatGptLogin => "rate_limit",
        }
    }
}

pub fn identified(window: &UsageWindow) -> bool {
    let name = window.name.as_str();
    CLAUDE_WINDOWS.contains(&name) || account_wide(window)
}

pub fn account_wide(window: &UsageWindow) -> bool {
    let monthly = window.name == MONTHLY;
    minutes_of(&window.name).is_some() || monthly
}

pub fn spent(window: &UsageWindow) -> bool {
    window.used >= FULL_IN_MILLIONTHS
}

pub fn full_until(windows: &[UsageWindow], now: u64) -> Option<u64> {
    windows
        .iter()
        .filter(|window| account_wide(window))
        .filter(|window| spent(window))
        .map(|window| match window.reset {
            0 => u64::MAX,
            reset => reset,
        })
        .filter(|reset| *reset > now)
        .max()
}

pub fn refused_until(windows: &[UsageWindow], now: u64) -> Option<u64> {
    let any_spent = windows
        .iter()
        .filter(|window| spent(window))
        .map(|window| window.reset)
        .filter(|reset| *reset > now)
        .max();
    full_until(windows, now).or(any_spent)
}

pub fn windows_of(
    source: Source,
    status: u16,
    answered: &[u8],
) -> Result<Vec<UsageWindow>, String> {
    if !(200..300).contains(&status) {
        return Err(format!("{} answered {status}", source.address()));
    }
    let value: Value = serde_json::from_slice(answered)
        .map_err(|error| format!("{} answered no JSON: {error}", source.address()))?;
    let windows = match source {
        Source::GoogleLogin => allowance_of(&value).into_iter().collect(),
        Source::ClaudeLogin | Source::ChatGptLogin => items_of(&value, source.family()),
    };
    if windows.is_empty() {
        return Err(format!("{} returned no usage windows", source.address()));
    }
    Ok(windows)
}

fn allowance_of(value: &Value) -> Option<UsageWindow> {
    let remaining = value.get("remainingPercentage").and_then(Value::as_f64)?;
    let used = (100. - remaining).clamp(0., 100.);
    let reset = value
        .get("resetTime")
        .and_then(Value::as_str)
        .and_then(unix_ms)
        .unwrap_or(0);
    Some(UsageWindow {
        name: MONTHLY.to_owned(),
        used: millionths(used),
        reset,
    })
}

pub fn items_of(value: &Value, family: &str) -> Vec<UsageWindow> {
    let mut items = Vec::new();
    walk(value, "", family, 0, &mut items);
    let page = abi::role::halo::MAX_PAGE as usize;
    if items.len() > page {
        items.sort_by_key(|item| !identified(item));
        items.truncate(page);
    }
    items
}

fn walk(value: &Value, path: &str, family: &str, depth: usize, items: &mut Vec<UsageWindow>) {
    let share = SHARES
        .iter()
        .find_map(|name| value.get(*name).and_then(Value::as_f64));
    if let Some(percent) = share {
        let named = item_name(value, path, family).filter(|name| !name.is_empty());
        if let Some(name) = named.filter(|name| !items.iter().any(|item| item.name == *name)) {
            items.push(UsageWindow {
                name,
                used: millionths(percent),
                reset: reset_of(value),
            });
        }
        return;
    }
    if depth == DEPTH {
        return;
    }
    match value {
        Value::Object(fields) => {
            for (key, field) in fields {
                walk(field, &joined(path, key), family, depth + 1, items);
            }
        }
        Value::Array(entries) => {
            for (place, entry) in entries.iter().enumerate() {
                let named = NAMES
                    .iter()
                    .find_map(|name| entry.get(*name).and_then(Value::as_str));
                let key = named.map_or_else(|| place.to_string(), str::to_owned);
                walk(entry, &joined(path, &key), family, depth + 1, items);
            }
        }
        _ => {}
    }
}

fn item_name(value: &Value, path: &str, family: &str) -> Option<String> {
    let Some(seconds) = value.get("limit_window_seconds").and_then(Value::as_u64) else {
        return Some(path.to_owned());
    };
    let length = period(seconds / 60)?;
    let parent = path.rsplit_once('.').map_or("", |(parent, _)| parent);
    Some(match parent == family {
        true => length,
        false => format!("{parent}.{length}"),
    })
}

fn joined(path: &str, key: &str) -> String {
    match path {
        "" => key.to_owned(),
        path => format!("{path}.{key}"),
    }
}

fn reset_of(value: &Value) -> u64 {
    let told = value
        .get("resets_at")
        .and_then(Value::as_str)
        .and_then(unix_ms);
    let seconds = value
        .get("reset_at")
        .and_then(Value::as_u64)
        .map(|seconds| seconds.saturating_mul(1000));
    told.or(seconds).unwrap_or(0)
}

fn millionths(percent: f64) -> u64 {
    (percent.max(0.) * MILLIONTHS_PER_PERCENT).round() as u64
}

fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let of_era = year - era * 400;
    let of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let of_era_days = of_era * 365 + of_era / 4 - of_era / 100 + of_year;
    era * 146_097 + of_era_days - 719_468
}

fn unix_ms(text: &str) -> Option<u64> {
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
