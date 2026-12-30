//! How a tool answers, whichever program brings it: a page, read on from the hex cursor its `next`
//! gave, the accounts of a page by their names, and a moment as a clock shows it.
use std::collections::{BTreeMap, BTreeSet};

use ::program::{AccountNumber, BlobId, Error, Principal, QueryCtx, invalid, unexpected_reply};
use chrono::{DateTime, SecondsFormat, TimeZone, Utc};
use identity_contract::{Query as Identity, Reply as Known, name_and_number};
use serde_json::{Value, json};
use store::PageRequest;

pub use store::LISTED;

/// The page a tool's `cursor` asks for: an empty one, as a model writes it for the first page, is
/// none.
pub fn page(cursor: &Option<String>) -> Result<PageRequest, Error> {
    let after = match cursor.as_deref().filter(|cursor| !cursor.is_empty()) {
        Some(cursor) => {
            let after = abi::unhex(cursor);
            Some(after.ok_or_else(|| invalid("a cursor is the hex `next` of a page"))?)
        }
        None => None,
    };
    Ok(PageRequest {
        after,
        ..PageRequest::default()
    })
}

/// The same for a tool that takes a `limit`, `LISTED` where it is left out.
pub fn limited(cursor: &Option<String>, limit: Option<u64>) -> Result<PageRequest, Error> {
    let limit = limit.unwrap_or(LISTED);
    if limit == 0 {
        return Err(invalid("a limit is a number of entries from 1"));
    }
    Ok(PageRequest {
        limit: Some(limit),
        ..page(cursor)?
    })
}

pub fn next(next: &Option<Vec<u8>>) -> Value {
    next.as_deref().map(abi::hex).into()
}

pub const NONE_ON_THIS_PAGE: &str = "nothing found in what this page read, and more to read: go on with next as cursor until next is null";

/// A page of rows. An empty one that is not the last would be read as nothing found, so it says what
/// it is.
pub fn listed_page(key: &str, rows: Vec<Value>, more: &Option<Vec<u8>>) -> Value {
    let is_empty = rows.is_empty();
    let mut answer = json!({ "next": next(more) });
    answer[key] = Value::Array(rows);
    if is_empty && more.is_some() {
        answer["note"] = json!(NONE_ON_THIS_PAGE);
    }
    answer
}

pub fn blob(id: &BlobId) -> Value {
    json!(abi::hex(id.digest()))
}

/// What each account is called, as identity knows it now, read at once.
pub fn names_of(
    ctx: &QueryCtx,
    accounts: BTreeSet<AccountNumber>,
) -> Result<BTreeMap<AccountNumber, String>, Error> {
    let identity = &ctx.env().role(abi::role::IDENTITY)?.clone();
    let accounts = accounts.into_iter().collect();
    match ctx.query::<Identity, Known>(identity, &Identity::Faces { accounts })? {
        Known::Faces(faces) => Ok(faces
            .iter()
            .flatten()
            .filter_map(|face| face.read())
            .map(|face| (face.number, face.called()))
            .collect()),
        other => Err(unexpected_reply(identity, "Faces", &other)),
    }
}

/// The names a page of rows says its accounts by.
pub struct Names(BTreeMap<AccountNumber, String>);

impl Names {
    pub fn of<'p>(ctx: &QueryCtx, principals: impl IntoIterator<Item = &'p Principal>) -> Names {
        let accounts = principals.into_iter().filter_map(Principal::account);
        Names(names_of(ctx, accounts.collect()).unwrap_or_default())
    }

    pub fn words(&self, principal: &Principal) -> String {
        match principal {
            Principal::Account(number) => match self.0.get(number) {
                Some(name) => name_and_number(name, *number),
                None => format!("account {number}"),
            },
            Principal::Root => "the network".to_owned(),
        }
    }

    pub fn said(&self, principal: &Principal) -> Value {
        json!(self.words(principal))
    }
}

pub fn principal_named(ctx: &QueryCtx, principal: &Principal) -> String {
    Names::of(ctx, [principal]).words(principal)
}

/// A block's time, in milliseconds, as a clock in UTC shows it.
pub fn utc(time: u64) -> String {
    there(time, Utc)
}

pub fn there<Zone: TimeZone>(time: u64, zone: Zone) -> String {
    i64::try_from(time)
        .ok()
        .and_then(DateTime::from_timestamp_millis)
        .map_or_else(
            || format!("{time} ms"),
            |moment| {
                let there = moment.with_timezone(&zone);
                there.to_rfc3339_opts(SecondsFormat::Secs, true)
            },
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_goes_on_from_its_next_and_an_empty_cursor_begins() {
        let first = page(&None).unwrap();
        assert_eq!(first, page(&Some(String::new())).unwrap());
        let more = Some(b"/shared/b".to_vec());
        let cursor = next(&more).as_str().map(str::to_owned);
        assert_eq!(page(&cursor).unwrap().after, more);
        assert_eq!(limited(&cursor, None).unwrap().limit, Some(LISTED));
        assert!(page(&Some("xyz".to_owned())).is_err());
        assert!(limited(&None, Some(0)).is_err());
    }

    #[test]
    fn a_page_with_nothing_on_it_says_whether_more_is_to_read() {
        let ended = listed_page("hits", Vec::new(), &None);
        assert_eq!(ended, json!({ "hits": [], "next": null }));
        let goes_on = listed_page("hits", Vec::new(), &Some(vec![7]));
        assert_eq!(goes_on["note"], NONE_ON_THIS_PAGE);
        let found = listed_page("hits", vec![json!(1)], &Some(vec![7]));
        assert!(found.get("note").is_none());
    }

    #[test]
    fn a_moment_is_said_as_a_clock_shows_it() {
        assert_eq!(utc(1_798_000_000_000), "2026-12-23T04:26:40Z");
        assert_eq!(utc(u64::MAX), format!("{} ms", u64::MAX));
    }
}
