//! What the address bar makes of what is typed: an address a page opens (https, a duck link, or
//! http on this machine), an http one off this machine, which no page opens, a typed address with a
//! user name in it, or words, which Google searches.
use serde::{Deserialize, Serialize};

const SEARCH: &str = "https://www.google.com/search?q=";

/// What typed text is to the address bar.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Address {
    /// An address a page opens: https, a duck link, http on this machine, or a Google search.
    Open(String),
    /// An http address off this machine, which no page opens.
    NotHttps(String),
    /// An address with a user name or password in it, or one of a scheme no page opens.
    NotAnAddress(String),
}

pub fn classify(typed: &str) -> Address {
    let typed = typed.trim();
    let lower = typed.to_ascii_lowercase();
    let spaced = typed.chars().any(char::is_whitespace);
    if spaced {
        return Address::Open(search(typed));
    }
    if let Some(rest) = lower.strip_prefix("http://") {
        return match (names_a_user(rest), on_this_machine(rest)) {
            (true, _) => Address::NotAnAddress(typed.to_owned()),
            (false, true) => Address::Open(typed.to_owned()),
            (false, false) => Address::NotHttps(typed.to_owned()),
        };
    }
    if let Some(rest) = lower.strip_prefix("duck://") {
        let names_a_network = !host_part(rest).is_empty();
        return match (names_a_user(rest), names_a_network) {
            (false, true) => Address::Open(typed.to_owned()),
            _ => Address::NotAnAddress(typed.to_owned()),
        };
    }
    if let Some(rest) = lower.strip_prefix("https://") {
        return match names_a_user(rest) {
            true => Address::NotAnAddress(typed.to_owned()),
            false => Address::Open(typed.to_owned()),
        };
    }
    if lower.contains("://") {
        return Address::NotAnAddress(typed.to_owned());
    }
    match names_a_host(typed) {
        true => Address::Open(format!("https://{typed}")),
        false => Address::Open(search(typed)),
    }
}

pub fn search(words: &str) -> String {
    let mut url = String::from(SEARCH);
    for byte in words.trim().bytes() {
        match byte {
            b' ' => url.push('+'),
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                url.push(char::from(byte))
            }
            other => url.push_str(&format!("%{other:02X}")),
        }
    }
    url
}

pub fn shown(url: &str, touch: bool) -> String {
    match touch {
        false => url.to_owned(),
        true => {
            let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
            host_part(rest).to_owned()
        }
    }
}

pub fn site(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    host_part(rest).to_ascii_lowercase()
}

fn host_part(rest: &str) -> &str {
    rest.split(['/', '?', '#']).next().unwrap_or_default()
}

fn names_a_user(rest: &str) -> bool {
    host_part(rest).contains('@')
}

fn on_this_machine(rest: &str) -> bool {
    let host = host_part(rest);
    let name = match host.strip_prefix('[') {
        Some(bracketed) => bracketed.split(']').next().unwrap_or_default(),
        None => host.split(':').next().unwrap_or_default(),
    };
    let octets: Vec<&str> = name.split('.').collect();
    let numeric = octets.len() == 4
        && octets
            .iter()
            .all(|octet| !octet.is_empty() && octet.bytes().all(|byte| byte.is_ascii_digit()));
    let loopback_v4 = numeric && octets.first() == Some(&"127");
    matches!(name, "localhost" | "::1") || loopback_v4
}

fn names_a_host(typed: &str) -> bool {
    let name = host_part(typed).split(':').next().unwrap_or_default();
    let labelled = name.split('.').all(|label| {
        let filled = !label.is_empty();
        filled && label.chars().all(|c| c.is_alphanumeric() || c == '-')
    });
    let dotted = name.contains('.');
    name == "localhost" || (dotted && labelled)
}
