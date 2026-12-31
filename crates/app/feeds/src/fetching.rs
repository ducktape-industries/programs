//! What is asked of a feed's server, and what its answer comes to: a page, unpacked, or nothing new since
//! the last one, or another address to ask, or why there is none of these.
use std::io::Read as _;

use abi::role::halo::http::{Head, Method, Response};
use egress_trait::{Request, WEB};
use flate2::read::MultiGzDecoder;
use pending_trait::Delivery;

use crate::state::{FeedRow, Tag};
use crate::{PAGE_AT_MOST, Why, moment};

/// How often a server may send a look on to another address.
pub(crate) const SENT_ON_AT_MOST: usize = 5;

const WHO_ASKS: &str = "ducktape feeds";

/// The longest a server has a feed wait, whatever it says.
const DAY: u64 = 86_400_000;

/// The longest tag that is kept, to be sent back at each look.
const TAG_BYTES: usize = 1_000;

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Page {
    pub text: String,
    /// Whether it ends where it is cut off, being longer than what is read of one.
    pub is_cut: bool,
    pub tag: Option<Tag>,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Came {
    /// The page, or none where it is as it was when it was last read.
    Here(Option<Page>),
    SentOn(String),
}

pub(crate) fn request(row: &FeedRow, at: &str, delivery: Delivery) -> Request {
    let known = row.tag.as_ref().map(|tag| match tag {
        Tag::Etag(tag) => ("if-none-match", tag.as_str()),
        Tag::LastModified(at) => ("if-modified-since", at.as_str()),
    });
    let headers = [("user-agent", WHO_ASKS), ("accept-encoding", "gzip")];
    let headers = headers.into_iter().chain(known);
    Request {
        service: WEB.to_owned(),
        head: Head {
            method: Method::Get,
            target: at.to_owned(),
            headers: headers
                .map(|(name, value)| (name.to_owned(), value.to_owned()))
                .collect(),
        },
        body: Vec::new(),
        delivery,
    }
}

fn header<'a>(answer: &'a Response, name: &str) -> Option<&'a str> {
    let mut headers = answer.headers.iter();
    let held = headers.find(|(held, _)| held.eq_ignore_ascii_case(name));
    held.map(|(_, value)| value.trim())
}

pub(crate) fn came(row: &FeedRow, answer: Response, now: u64) -> Result<Came, Why> {
    let status = answer.status;
    if (200..300).contains(&status) {
        let tag = tag(&answer);
        let (text, is_cut) = unpacked(answer)?;
        return Ok(Came::Here(Some(Page { text, is_cut, tag })));
    }
    if status == 304 && row.tag.is_some() {
        return Ok(Came::Here(None));
    }
    let sent_on = (300..400)
        .contains(&status)
        .then(|| header(&answer, "location"));
    if let Some(to) = sent_on.flatten() {
        return Ok(Came::SentOn(to.to_owned()));
    }
    let asked_to_wait = header(&answer, "retry-after").and_then(|after| after_waiting(after, now));
    let asked_to_wait = asked_to_wait.or_else(|| once_it_counts_anew(&answer, now));
    Err(match asked_to_wait {
        Some(until) => Why::AskedToWait { until },
        None => Why::Status { status },
    })
}

/// When a `retry-after` says to come again: so many seconds from now, or at a moment.
fn after_waiting(said: &str, now: u64) -> Option<u64> {
    let until = match said.parse::<u64>() {
        Ok(seconds) => Some(now.saturating_add(seconds.saturating_mul(1_000))),
        Err(_) => moment::read(said),
    };
    until.map(|until| until.min(now.saturating_add(DAY)))
}

/// When a server that was asked as often as it allows counts from the start again, as GitHub says it.
fn once_it_counts_anew(answer: &Response, now: u64) -> Option<u64> {
    let is_refused_for_it =
        [403, 429].contains(&answer.status) && header(answer, "x-ratelimit-remaining") == Some("0");
    let resets = header(answer, "x-ratelimit-reset").filter(|_| is_refused_for_it)?;
    let until = resets.parse::<u64>().ok()?.saturating_mul(1_000);
    Some(until.clamp(now, now.saturating_add(DAY)))
}

fn tag(answer: &Response) -> Option<Tag> {
    let said = |name: &str| {
        let said = header(answer, name).filter(|said| said.len() <= TAG_BYTES);
        said.map(str::to_owned)
    };
    let etag = said("etag").map(Tag::Etag);
    etag.or_else(|| said("last-modified").map(Tag::LastModified))
}

/// A page unpacked, as far as one is read, and whether it goes on after that.
fn unpacked(answer: Response) -> Result<(String, bool), Why> {
    let no_feed = |said: String| Why::NoFeed { said };
    let packed_as = header(&answer, "content-encoding").map(str::to_ascii_lowercase);
    let mut page = match packed_as.as_deref() {
        None | Some("" | "identity") => answer.body,
        Some("gzip" | "x-gzip") => {
            let mut page = Vec::new();
            let one_more_says_it_is_too_long = PAGE_AT_MOST as u64 + 1;
            MultiGzDecoder::new(answer.body.as_slice())
                .take(one_more_says_it_is_too_long)
                .read_to_end(&mut page)
                .map_err(|why| {
                    no_feed(format!("it is said to be gzip and does not unpack: {why}"))
                })?;
            page
        }
        Some(other) => {
            let said = format!("it is packed as {other}, which nobody asked for");
            return Err(no_feed(said));
        }
    };
    let is_cut = page.len() > PAGE_AT_MOST;
    page.truncate(PAGE_AT_MOST);
    let text = match is_cut {
        true => String::from_utf8_lossy(&page).into_owned(),
        false => String::from_utf8(page).map_err(|_| no_feed("it is not UTF-8".to_owned()))?,
    };
    let text = match text.strip_prefix('\u{feff}') {
        Some(text) => text.to_owned(),
        None => text,
    };
    Ok((text, is_cut))
}

/// Whether an address names its own scheme, and does not only hold another address further on.
fn is_whole(address: &str) -> bool {
    let scheme = address.split_once("://").map_or("", |(scheme, _)| scheme);
    let is_of_a_scheme = |letter: char| letter.is_ascii_alphanumeric() || "+-.".contains(letter);
    scheme.starts_with(|letter: char| letter.is_ascii_alphabetic())
        && scheme.chars().all(is_of_a_scheme)
}

/// The address `to` names, as a server at `from` means it.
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
    let folder = match (to.starts_with('/'), path.rsplit_once('/')) {
        (true, _) => String::new(),
        (false, None) => "/".to_owned(),
        (false, Some((folder, _))) => format!("/{folder}/"),
    };
    format!("{scheme}://{host}{folder}{to}")
}
