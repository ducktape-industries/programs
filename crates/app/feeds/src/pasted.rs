//! What comes of an address somebody pastes where its things would be shown: it is followed from then on,
//! by an op they send themselves, unless somebody follows it already.
use ::program::{AccountNumber, Error, QueryCtx};
use pasted_trait::{Taken, TakesPasted};

use crate::state::{FEEDS, FeedRow};
use crate::{Feeds, Op, following, text};

/// How often what was pasted is looked at, in minutes.
const EVERY: u32 = 60;
const WORD_LETTERS: usize = 60;
/// The path above the names given here, and how many of them are tried.
const UNDER: &str = "calendars";
const TRIED: u32 = 50;

/// Steps of an address that say of no calendar which one it is.
const SAY_NOTHING: &[&str] = &[
    "calendar",
    "calendars",
    "ical",
    "ics",
    "public",
    "basic",
    "feed",
];

impl TakesPasted for Feeds {
    fn takes(ctx: &QueryCtx, words: String, reader: AccountNumber) -> Result<Taken, Error> {
        let words = words.trim();
        let is_an_address = !words.contains(char::is_whitespace) & words.contains("://");
        if !is_an_address {
            return Ok(Taken::No);
        }
        let url = match following::opened(words.to_owned()) {
            Ok(url) => url,
            Err(refused) => return Ok(Taken::Not(refused.message)),
        };
        let feeds = FEEDS.all(ctx)?.into_iter();
        let known = feeds.map(|(_, row)| row).find(|row| row.url == url);
        Ok(match known {
            Some(row) => here(row, reader),
            None => Taken::ByOp(abi::encode(&Op::Follow {
                name: a_name(ctx, &url),
                url,
                every: EVERY,
                how: None,
            })),
        })
    }
}

fn here(row: FeedRow, reader: AccountNumber) -> Taken {
    let silent = match (&row.trouble, row.read) {
        (Some(trouble), _) => Some(trouble.why.to_string()),
        (None, None) => Some("it is read for the first time now".to_owned()),
        (None, Some(_)) => None,
    };
    let lets_go = Op::Unfollow {
        name: row.name.clone(),
    };
    Taken::Here {
        path: row.name.split('/').map(str::to_owned).collect(),
        silent,
        lets_go: (row.by == reader).then(|| abi::encode(&lets_go)),
    }
}

/// `calendars/example.org/meetings` for `https://www.example.org/ics/meetings.ics`, or the first such name
/// with a number that nobody took.
fn a_name(ctx: &QueryCtx, url: &str) -> String {
    let address = url.split_once("://").map_or(url, |(_, rest)| rest);
    let address = address.split(['?', '#']).next().unwrap_or_default();
    let mut steps = address.split('/').map(word).filter(|step| !step.is_empty());
    let site = steps.next().unwrap_or_else(|| "calendar".to_owned());
    let site = site.strip_prefix("www.").unwrap_or(&site).to_owned();
    let mut named = steps
        .map(|step| step.strip_suffix(".ics").unwrap_or(&step).to_owned())
        .filter(|step| !SAY_NOTHING.contains(&step.as_str()));
    let name = match named.next_back() {
        // a number alone names an entry
        Some(last) if ducklink::number(&last).is_some() => format!("{UNDER}/{site}/{last}-dates"),
        Some(last) => format!("{UNDER}/{site}/{last}"),
        None => format!("{UNDER}/{site}"),
    };
    let numbered = (2..TRIED).map(|n| format!("{name}-{n}"));
    let mut names = std::iter::once(name.clone()).chain(numbered);
    let is_free = |name: &String| following::may_be_named(ctx, name).is_ok();
    names.find(is_free).unwrap_or(name)
}

/// A step of an address as a step of a name.
fn word(step: &str) -> String {
    // a letter that an address writes by its bytes, such as %23, parts two words
    let parts = step.split('%').enumerate();
    let parts = parts.map(|(at, part)| {
        if at == 0 {
            part
        } else {
            part.get(2..).unwrap_or_default()
        }
    });
    let step = parts.collect::<Vec<&str>>().join("-").to_lowercase();
    let plain = |letter: char| match letter.is_alphanumeric() | (letter == '.') {
        true => letter,
        false => '-',
    };
    let step: String = step.chars().map(plain).collect();
    text::cut(step.trim_matches(['-', '.']), WORD_LETTERS)
}
