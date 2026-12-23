//! The header model's node puts on every answer beside the provider's own: the account that
//! answered; and a provider's own usage windows, read only for when a limited account is asked
//! again.
pub const ACCOUNT: &str = "x-harness-account";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Window {
    pub name: String,
    pub used: String,
    pub reset: u64,
}

pub(crate) fn header<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    let found = headers
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(name));
    found.map(|(_, value)| value.trim())
}

pub fn named(minutes: u64) -> String {
    match minutes {
        0 => "0m".to_owned(),
        minutes if minutes.is_multiple_of(24 * 60) => format!("{}d", minutes / (24 * 60)),
        minutes if minutes.is_multiple_of(60) => format!("{}h", minutes / 60),
        minutes => format!("{minutes}m"),
    }
}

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
        other => other
            .strip_suffix("_minutes")?
            .parse()
            .ok()
            .filter(|minutes| *minutes > 0),
    }
}

pub fn percent(text: &str) -> Option<String> {
    let (whole, part) = match text.split_once('.') {
        Some((whole, part)) if !part.is_empty() => (whole, part),
        Some(_) => return None,
        None => (text, ""),
    };
    let digits = |part: &str| part.bytes().all(|byte| byte.is_ascii_digit());
    if whole.is_empty() || !digits(whole) || !digits(part) {
        return None;
    }
    let all = format!("{}{part}", whole.trim_start_matches('0'));
    let scale = part.len() + 2;
    let (int, fraction) = match all.len().checked_sub(scale) {
        Some(at) if at > 0 => (all[..at].to_owned(), all[at..].to_owned()),
        _ => ("0".to_owned(), format!("{all:0>scale$}")),
    };
    let fraction = fraction.trim_end_matches('0');
    Some(match fraction {
        "" => int,
        fraction => format!("{int}.{fraction}"),
    })
}
