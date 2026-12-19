//! The provider usage read by a login before genesis and by its node afterwards.
pub use model_wire::budget::{minutes_of, period};

use serde_json::Value;

use crate::UsageWindow;

#[cfg(test)]
mod tests;

const CLAUDE_USAGE: &str = "https://api.anthropic.com/api/oauth/usage";
const CLAUDE_BETA: (&str, &str) = ("anthropic-beta", "oauth-2025-04-20");
const CHATGPT_USAGE: &str = "https://chatgpt.com/backend-api/wham/usage";
const CLAUDE_WINDOWS: [&str; 4] = [
    "five_hour",
    "seven_day",
    "seven_day_opus",
    "seven_day_sonnet",
];
const CHATGPT_PLACES: [&str; 2] = ["primary_window", "secondary_window"];
const MILLIONTHS_PER_PERCENT: f64 = 10_000.;
const FULL_IN_MILLIONTHS: u64 = 1_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    ClaudeLogin,
    ChatGptLogin,
}

impl Source {
    pub fn address(self) -> &'static str {
        match self {
            Source::ClaudeLogin => CLAUDE_USAGE,
            Source::ChatGptLogin => CHATGPT_USAGE,
        }
    }

    pub fn headers(self) -> Vec<(String, String)> {
        match self {
            Source::ClaudeLogin => vec![(CLAUDE_BETA.0.to_owned(), CLAUDE_BETA.1.to_owned())],
            Source::ChatGptLogin => Vec::new(),
        }
    }
}

pub fn identified(window: &UsageWindow) -> bool {
    let name = window.name.as_str();
    CLAUDE_WINDOWS.contains(&name) || account_wide(window)
}

pub fn account_wide(window: &UsageWindow) -> bool {
    minutes_of(&window.name).is_some()
}

pub fn full_until(windows: &[UsageWindow], now: u64) -> Option<u64> {
    windows
        .iter()
        .filter(|window| account_wide(window))
        .filter(|window| window.used >= FULL_IN_MILLIONTHS)
        .map(|window| match window.reset {
            0 => u64::MAX,
            reset => reset,
        })
        .filter(|reset| *reset > now)
        .max()
}

pub fn refused_until(windows: &[UsageWindow], now: u64) -> Option<u64> {
    let spent = windows
        .iter()
        .filter(|window| window.used >= FULL_IN_MILLIONTHS)
        .map(|window| window.reset)
        .filter(|reset| *reset > now)
        .max();
    full_until(windows, now).or(spent)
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
        Source::ClaudeLogin => claude_windows(&value),
        Source::ChatGptLogin => chatgpt_windows(&value),
    }?;
    if windows.is_empty() {
        return Err(format!("{} returned no usage windows", source.address()));
    }
    Ok(windows)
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
    for place in CHATGPT_PLACES {
        let Some(window) = present(limits, place) else {
            continue;
        };
        let seconds = window.get("limit_window_seconds").and_then(Value::as_u64);
        let Some(name) = seconds.and_then(|seconds| period(seconds / 60)) else {
            continue;
        };
        let percent = window
            .get("used_percent")
            .and_then(Value::as_f64)
            .ok_or_else(|| format!("{place} has no used_percent"))?;
        let reset = window
            .get("reset_at")
            .and_then(Value::as_u64)
            .map_or(0, |seconds| seconds.saturating_mul(1000));
        windows.push(UsageWindow {
            name,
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
