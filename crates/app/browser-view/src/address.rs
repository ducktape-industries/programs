//! What the address bar makes of what is typed: an address a page opens (http, https or a duck
//! link), a typed address with a user name in it, or words, which Google searches.
use serde::{Deserialize, Serialize};

const SEARCH: &str = "https://www.google.com/search?q=";

/// What typed text is to the address bar.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Address {
    /// An address a page opens: http, https, a duck link, or a Google search.
    Open(String),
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
    if let Some(rest) = lower.strip_prefix("duck://") {
        let names_a_network = !host_part(rest).is_empty();
        return match (names_a_user(rest), names_a_network) {
            (false, true) => Address::Open(typed.to_owned()),
            _ => Address::NotAnAddress(typed.to_owned()),
        };
    }
    let web = ["https://", "http://"]
        .into_iter()
        .find(|scheme| lower.starts_with(scheme));
    if let Some(scheme) = web {
        let rest = &typed[scheme.len()..];
        return match names_a_user(rest) {
            true => Address::NotAnAddress(typed.to_owned()),
            false => Address::Open(format!("{scheme}{rest}")),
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

fn names_a_host(typed: &str) -> bool {
    let name = host_part(typed).split(':').next().unwrap_or_default();
    let labelled = name.split('.').all(|label| {
        let filled = !label.is_empty();
        filled && label.chars().all(|c| c.is_alphanumeric() || c == '-')
    });
    let dotted = name.contains('.');
    name == "localhost" || (dotted && labelled)
}
