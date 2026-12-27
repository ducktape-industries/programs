//! An address opened as anyone could open it, by a name that says who asks: followed where its server
//! sends it on, each time as a request of its own, and what keeps it from being read said in full.
use abi::role::halo::http::Response;
use feeds::{Why, host_of};
use program::Ctx;

use crate::{hosted, moments};

const WHO_ASKS: &str = "ducktape feeds";
const SENT_ON_AT_MOST: usize = 5;

pub(crate) struct Opened {
    pub at: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

pub(crate) enum Page {
    Whole(Opened),
    /// Nothing changed since the tag it was asked with.
    AsItWas,
}

impl Opened {
    pub(crate) fn header(&self, name: &str) -> Option<&str> {
        header(&self.headers, name)
    }

    pub(crate) fn text(&self) -> String {
        let text = String::from_utf8_lossy(&self.body);
        text.trim_start_matches('\u{feff}').to_owned()
    }
}

fn header<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    let mut headers = headers.iter();
    let held = headers.find(|(held, _)| held.eq_ignore_ascii_case(name));
    held.map(|(_, value)| value.as_str())
}

/// An address opened by who has not read it before.
pub(crate) async fn whole(
    ctx: &Ctx,
    address: &str,
    headers: &[(String, String)],
    now: u64,
) -> Result<Opened, Why> {
    match opened(ctx, address, headers, None, now).await? {
        Page::Whole(opened) => Ok(opened),
        Page::AsItWas => Err(Why::Unreadable {
            host: host_of(address),
            said: "it answers 304 to who has not read it before".into(),
        }),
    }
}

pub(crate) async fn opened(
    ctx: &Ctx,
    address: &str,
    headers: &[(String, String)],
    tag: Option<&str>,
    now: u64,
) -> Result<Page, Why> {
    let mut at = address.to_owned();
    let mut sent = headers.to_vec();
    sent.retain(|(name, _)| !name.eq_ignore_ascii_case("user-agent"));
    sent.push(("user-agent".into(), WHO_ASKS.into()));
    sent.extend(tag.map(|tag| ("if-none-match".to_owned(), tag.to_owned())));
    for _ in 0..=SENT_ON_AT_MOST {
        let host = host_of(&at);
        let answer = hosted::get(ctx, &at, sent.clone()).await;
        let answer = answer.map_err(|error| Why::NoAnswer {
            host: host.clone(),
            said: cause(&error.message),
        })?;
        match came(&host, &answer, now) {
            Came::Whole => {
                return Ok(Page::Whole(Opened {
                    at,
                    headers: answer.headers,
                    body: answer.body,
                }));
            }
            Came::AsItWas => return Ok(Page::AsItWas),
            Came::SentOn(to) => at = joined(&at, &to),
            Came::Not(why) => return Err(why),
        }
    }
    Err(Why::Unreadable {
        host: host_of(&at),
        said: "it only ever sends on to another address".into(),
    })
}

/// What lies under an error that tells each step it came through, one after a colon each.
pub(crate) fn cause(said: &str) -> String {
    said.rsplit(": ").next().unwrap_or(said).trim().to_owned()
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Came {
    Whole,
    AsItWas,
    SentOn(String),
    Not(Why),
}

pub(crate) fn came(host: &str, answer: &Response, now: u64) -> Came {
    let host = host.to_owned();
    let status = answer.status;
    let header = |name| header(&answer.headers, name);
    let is_told_to_wait = header("retry-after").is_some()
        || header("x-ratelimit-remaining").is_some_and(|left| left.trim() == "0");
    let asked_to_wait = || {
        let reset = header("x-ratelimit-reset").and_then(|at| at.trim().parse::<u64>().ok());
        let until = header("retry-after")
            .and_then(|after| after_waiting(after, now))
            .or(reset.map(|seconds| seconds.saturating_mul(1_000)));
        Came::Not(Why::AskedToWait {
            host: host.clone(),
            until: until.unwrap_or(now),
        })
    };
    match status {
        200..=299 => Came::Whole,
        304 => Came::AsItWas,
        300..=399 => match header("location") {
            Some(to) => Came::SentOn(to.to_owned()),
            None => Came::Not(Why::Unreadable {
                host,
                said: format!("it answers {status} and names no other address"),
            }),
        },
        429 => asked_to_wait(),
        403 | 500..=599 if is_told_to_wait => asked_to_wait(),
        401 | 403 | 407 => Came::Not(Why::SignIn { host, status }),
        404 | 410 => Came::Not(Why::Gone { host, status }),
        500..=599 => Came::Not(Why::NoAnswer {
            host,
            said: format!("it says {status}, that it is in trouble itself"),
        }),
        _ => Came::Not(Why::Unreadable {
            host,
            said: format!("it answers {status}"),
        }),
    }
}

/// When a `retry-after` says to come again: so many seconds from now, or at a moment.
fn after_waiting(said: &str, now: u64) -> Option<u64> {
    match said.trim().parse::<u64>() {
        Ok(seconds) => Some(now.saturating_add(seconds.saturating_mul(1_000))),
        Err(_) => moments::read(said).ms,
    }
}

/// Whether an address names its own scheme, and does not only hold another address further on.
fn is_whole(address: &str) -> bool {
    let scheme = address.split_once("://").map_or("", |(scheme, _)| scheme);
    let is_of_a_scheme = |letter: char| letter.is_ascii_alphanumeric() || "+-.".contains(letter);
    scheme.starts_with(|letter: char| letter.is_ascii_alphabetic())
        && scheme.chars().all(is_of_a_scheme)
}

/// The address `to` names, as a page at `from` means it.
pub(crate) fn joined(from: &str, to: &str) -> String {
    if is_whole(to) {
        return to.to_owned();
    }
    let (scheme, rest) = from.split_once("://").unwrap_or(("https", from));
    if let Some(elsewhere) = to.strip_prefix("//") {
        return format!("{scheme}://{elsewhere}");
    }
    let place = rest.split(['?', '#']).next().unwrap_or_default();
    if to.starts_with('?') {
        return format!("{scheme}://{place}{to}");
    }
    let (host, path) = place.split_once('/').unwrap_or((place, ""));
    match to.strip_prefix('/') {
        Some(path) => format!("{scheme}://{host}/{path}"),
        None => {
            let folder = path.rsplit_once('/').map_or("", |(folder, _)| folder);
            let folder = match folder {
                "" => String::new(),
                folder => format!("{folder}/"),
            };
            format!("{scheme}://{host}/{folder}{to}")
        }
    }
}
