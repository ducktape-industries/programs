//! The links_found contract: what of a program's own a reader finds by the text they typed, as
//! links with the words to show for each, first what is called that and then what says it.
use abi::open::Open;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::{Error, QueryCtx};

use crate::{PageRequest, PageResponse};

pub const QUERY: &str = "links_found";

/// What a reader typed to find something, as they typed it, and the page of what it finds.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct LinksFound {
    pub text: String,
    pub page: PageRequest,
}

/// One thing found, as a row shows it: its duck:// address without the network, of whichever program
/// it names, what it is called or, found by its words, what it says from the first one found on, and
/// beside that the few words that tell it from another of the same name, in English where they are the
/// program's own.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct FoundLink {
    pub address: String,
    pub name: String,
    pub beside: String,
    pub by: FoundBy,
}

abi::words! {
    /// What of it holds the text; one a reader's build has no name for reads as its words, so it
    /// stands below what is called that.
    pub enum FoundBy {
        Name = 0,
        Words = 1,
        /// Its name, and it is put away: no list shows it, and it is found so that whoever wants it
        /// back gets to it, as an archived room is. It stands below all the rest.
        NamePutAway = 2,
    }
}

/// A page of links found: every one found by its name before any found by its words, and those put
/// away last. A page may hold fewer than its limit, or none, and still go on: what is found is all
/// read once `next` is null.
pub type Found = PageResponse<Open<FoundLink>>;

pub fn is_between_words(c: char) -> bool {
    c.is_whitespace() | c.is_ascii_punctuation() | c.is_control()
}

pub fn answer(
    ctx: &QueryCtx,
    ask: LinksFound,
    find: impl FnOnce(&str, PageRequest) -> Result<PageResponse<FoundLink>, Error>,
) -> Result<Found, Error> {
    let typed = ask.text.trim();
    let holds_a_word = typed.chars().any(|c| !is_between_words(c));
    let found = match holds_a_word {
        true => find(typed, ask.page)?,
        false => ask
            .page
            .listing(ctx, PageRequest::scope_of(&QUERY))?
            .page(Vec::new(), None),
    };
    Ok(found.map(Open::from))
}

/// A page of links found as its reader takes it, short where it held one this build can't read.
#[cfg(feature = "json")]
#[derive(Debug, Default)]
pub struct Read {
    pub links: Vec<FoundLink>,
    pub is_short: bool,
    pub next: Option<serde_json::Value>,
}

#[cfg(feature = "json")]
pub fn query(text: &str, after: Option<&serde_json::Value>, limit: u64) -> serde_json::Value {
    serde_json::json!({ QUERY: { "text": text, "page": { "after": after, "limit": limit } } })
}

#[cfg(feature = "json")]
pub fn page(reply: &serde_json::Value) -> Option<Read> {
    let page = reply.get(QUERY)?;
    let listed = page.get("items")?.as_array()?;
    let links: Vec<FoundLink> = listed.iter().filter_map(link).collect();
    Some(Read {
        is_short: links.len() < listed.len(),
        links,
        next: page.get("next").filter(|next| !next.is_null()).cloned(),
    })
}

#[cfg(feature = "json")]
fn link(item: &serde_json::Value) -> Option<FoundLink> {
    let said = |field: &str| Some(item.get(field)?.as_str()?.to_owned());
    Some(FoundLink {
        address: said("address")?,
        name: said("name")?,
        beside: said("beside").unwrap_or_default(),
        by: match item.get("by").and_then(serde_json::Value::as_str) {
            Some("name") => FoundBy::Name,
            Some("name_put_away") => FoundBy::NamePutAway,
            _ => FoundBy::Words,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use program::MockHost;

    fn found(text: &str) -> Vec<String> {
        let ask = LinksFound {
            text: text.to_owned(),
            page: PageRequest::every(),
        };
        let ctx = MockHost::default().query(MockHost::env("test"));
        let page = answer(&ctx, ask, |typed, page| {
            let link = FoundLink {
                address: "chat/general".to_owned(),
                name: typed.to_owned(),
                beside: String::new(),
                by: FoundBy::Name,
            };
            Ok(page
                .listing(&ctx, PageRequest::scope_of(&QUERY))?
                .page(vec![link], None))
        })
        .unwrap();
        let links = page.items.iter().filter_map(Open::read);
        links.map(|link| link.name).collect()
    }

    #[test]
    fn a_text_is_looked_for_without_the_space_around_it_and_one_with_no_word_finds_nothing() {
        assert_eq!(found("  desk 회의 "), ["desk 회의"]);
        for nothing in ["", "  ", "->"] {
            assert_eq!(found(nothing), Vec::<String>::new());
        }
    }

    #[test]
    fn what_a_link_was_found_by_keeps_its_place_on_the_wire() {
        assert_eq!(FoundBy::Name.byte(), 0);
        assert_eq!(FoundBy::Words.byte(), 1);
        assert_eq!(FoundBy::NamePutAway.byte(), 2);
    }

    #[cfg(feature = "json")]
    #[test]
    fn a_page_reads_past_a_later_field_and_says_it_is_short_of_a_link_it_can_not_read() {
        let room = serde_json::json!({
            "address": "chat/general", "name": "general", "beside": "", "by": "name", "sung": 3,
        });
        let said = serde_json::json!({ "address": "chat/general/4", "name": "hi", "by": "sung" });
        let away = serde_json::json!({
            "address": "chat/old", "name": "old", "beside": "Archived", "by": "name_put_away",
        });
        let page = |items: Vec<&serde_json::Value>| {
            let reply = serde_json::json!({ QUERY: { "items": items, "next": null, "height": 3 } });
            super::page(&reply).unwrap()
        };
        let read = page(vec![&room, &said, &away]);
        let by: Vec<FoundBy> = read.links.iter().map(|link| link.by).collect();
        assert_eq!(by, [FoundBy::Name, FoundBy::Words, FoundBy::NamePutAway]);
        assert_eq!((read.is_short, read.next), (false, None));
        assert!(page(vec![&room, &serde_json::Value::Null]).is_short);
        assert!(super::page(&serde_json::json!({ "labels": [] })).is_none());
    }
}
