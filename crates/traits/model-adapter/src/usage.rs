//! What a provider says of an account's limits, read into `Window`s: each limit named by its length
//! where it states one, else as its provider names it, so that one nobody here knows is still shown.
use model_wire::time::unix_ms;
use serde_json::Value;

use crate::Window;

const SHARES: [&str; 2] = ["utilization", "used_percent"];
const NAMES: [&str; 4] = ["name", "kind", "type", "id"];
const DEPTH: usize = 4;
const MILLIONTHS_PER_PERCENT: f64 = 10_000.;
pub const FULL: u64 = 1_000_000;

pub fn period(minutes: u64) -> Option<String> {
    match minutes {
        0 => None,
        300 => Some("five_hour".to_owned()),
        10_080 => Some("seven_day".to_owned()),
        minutes => Some(format!("{minutes}_minutes")),
    }
}

pub fn minutes_of(period: &str) -> Option<u64> {
    match period {
        "five_hour" => Some(300),
        "seven_day" => Some(10_080),
        other => {
            let minutes = other.strip_suffix("_minutes")?.parse().ok();
            minutes.filter(|minutes| *minutes > 0)
        }
    }
}

/// Whether a window is one of a length, of all the account asks or of a part (`seven_day_opus`).
pub fn is_timed(name: &str) -> bool {
    let of_a_part = ["five_hour_", "seven_day_"];
    minutes_of(name).is_some() || of_a_part.iter().any(|period| name.starts_with(period))
}

/// A share said as part of a whole, `0.42`, or of a hundred, `42`, in millionths.
pub fn share(said: &str) -> Option<u64> {
    millionths(said.trim().parse().ok()?, FULL as f64)
}

pub fn percent(said: &str) -> Option<u64> {
    millionths(said.trim().parse().ok()?, MILLIONTHS_PER_PERCENT)
}

fn millionths(said: f64, each: f64) -> Option<u64> {
    let counts = said.is_finite() && said >= 0.;
    counts.then(|| (said * each).round() as u64)
}

/// Every limit in a provider's answer, wherever it stands: an item that says what share of it is used.
/// What stands straight under `family` is named by its length alone.
pub fn windows_in(answered: &Value, family: &str) -> Vec<Window> {
    let mut items = Vec::new();
    walk(answered, "", family, 0, &mut items);
    items
}

fn walk(value: &Value, path: &str, family: &str, depth: usize, items: &mut Vec<Window>) {
    let share = SHARES
        .iter()
        .find_map(|name| value.get(*name).and_then(Value::as_f64));
    if let Some(percent) = share {
        let named = item_name(value, path, family).filter(|name| !name.is_empty());
        if let Some(name) = named.filter(|name| !items.iter().any(|item| item.name == *name)) {
            items.push(Window {
                name,
                used: millionths(percent.max(0.), MILLIONTHS_PER_PERCENT).unwrap_or_default(),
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
