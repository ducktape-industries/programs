//! How a tool read answers: a page by the hex cursor its `next` gave, and an account as the
//! tool names it; the text helpers come from text-reads.
use ::program::{Error, Principal, invalid};
use serde_json::{Value, json};
use store::PageRequest;

pub(crate) use store::LISTED;
pub(crate) use text_reads::{WHOLE_UP_TO, lines, symbols};

pub(crate) fn unhex(text: &str) -> Option<Vec<u8>> {
    let digits = text.as_bytes();
    if !digits.len().is_multiple_of(2) {
        return None;
    }
    digits
        .chunks(2)
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok())
        .collect()
}

pub(crate) fn page(cursor: &Option<String>) -> Result<PageRequest, Error> {
    match cursor {
        None => Ok(PageRequest::default()),
        Some(cursor) => {
            let after =
                unhex(cursor).ok_or_else(|| invalid("a cursor is the hex `next` of a page"))?;
            Ok(PageRequest {
                after: Some(after),
                ..PageRequest::default()
            })
        }
    }
}

pub(crate) fn next(next: &Option<Vec<u8>>) -> Value {
    next.as_deref().map(abi::hex).into()
}

pub(crate) fn principal(principal: &Principal) -> Value {
    match principal {
        Principal::Account(number) => json!(format!("account {number}")),
        Principal::Root => json!("the network"),
        Principal::Foreign(_) => json!("a user of another network"),
    }
}
