//! The links_found contract: what of a program's own a reader finds by the text they typed, as
//! links with the words to show for each, first what is called that and then what says it; and
//! links_inside, what it finds in contents it keeps no index of the words of, read through as asked.
use abi::open::Open;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::{Error, QueryCtx};

use crate::{PageRequest, PageResponse};

pub const QUERY: &str = "links_found";
pub const INSIDE: &str = "links_inside";

/// How many bytes of text links_inside reads through for one question, at most.
pub const READ_THROUGH: u64 = 1 << 20;

/// What a reader typed to find something, as they typed it, and the page of what it finds.
#[derive(
    Clone,
    Debug,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
)]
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
        /// back gets to it, as an archived room is.
        NamePutAway = 2,
    }
}

/// A page of links found: every one found by its name before any found by its words, and those put
/// away last. A page may hold fewer than its limit, or none, and still go on: what is found is all
/// read once `next` is null.
pub type Found = PageResponse<Open<FoundLink>>;

/// Several texts looked for at once in what a program keeps no index of the words of, such as the
/// text of files, and how many links to answer for each at most.
#[derive(
    Clone,
    Debug,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
)]
pub struct LinksInside {
    pub texts: Vec<String>,
    pub limit: u32,
}

/// What each text was found in, in the order asked, and, where some of it was not read since it holds
/// more than one question reads, the words that say so and how to look there. Where all of it together
/// is too much none of it is read: a part of no meaning to the reader would pass for the whole.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Inside {
    pub found: Vec<Held>,
    pub unread: Option<String>,
}

/// The links one text was found in, and whether there are more than were asked for.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Held {
    pub links: Vec<Open<FoundLink>>,
    pub more: bool,
}

impl Inside {
    pub fn unread(ask: &LinksInside, why: String) -> Inside {
        Inside {
            found: vec![Held::default(); ask.texts.len()],
            unread: Some(why),
        }
    }

    /// One more link the text at `text` was found in, where the answer has room for it.
    pub fn found_in(&mut self, ask: &LinksInside, text: usize, link: FoundLink) {
        let Some(held) = self.found.get_mut(text) else {
            return;
        };
        match held.links.len() < ask.limit as usize {
            true => held.links.push(Open::from(link)),
            false => held.more = true,
        }
    }
}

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
pub fn inside_query(texts: &[String], limit: u32) -> serde_json::Value {
    serde_json::json!({ INSIDE: { "texts": texts, "limit": limit } })
}

/// What was read through as its reader takes it: for each text its links and whether there are more,
/// and what was not read.
#[cfg(feature = "json")]
#[derive(Debug, Default)]
pub struct ReadThrough {
    pub found: Vec<(Vec<FoundLink>, bool)>,
    pub unread: Option<String>,
}

#[cfg(feature = "json")]
pub fn inside(reply: &serde_json::Value) -> Option<ReadThrough> {
    let answer = reply.get(INSIDE)?;
    let found = answer.get("found")?.as_array()?.iter().map(|held| {
        let links = held.get("links").and_then(serde_json::Value::as_array);
        let links = links.into_iter().flatten().filter_map(link).collect();
        let more = held.get("more").and_then(serde_json::Value::as_bool);
        (links, more == Some(true))
    });
    Some(ReadThrough {
        found: found.collect(),
        unread: (answer.get("unread")).and_then(|why| Some(why.as_str()?.to_owned())),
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
    fn what_is_read_through_answers_each_text_for_itself_and_says_where_it_found_more_than_asked() {
        let ask = LinksInside {
            texts: ["hours", "opening"].map(str::to_owned).to_vec(),
            limit: 1,
        };
        let mut inside = Inside {
            found: vec![Held::default(); ask.texts.len()],
            unread: None,
        };
        for name in ["hours of the shop", "hours of the office"] {
            let link = FoundLink {
                address: "files/shared".to_owned(),
                name: name.to_owned(),
                beside: String::new(),
                by: FoundBy::Words,
            };
            inside.found_in(&ask, 0, link);
        }
        let told = (inside.found.iter()).map(|held| (held.links.len(), held.more));
        assert_eq!(told.collect::<Vec<_>>(), [(1, true), (0, false)]);
        assert_eq!(Inside::unread(&ask, "long".to_owned()).found.len(), 2);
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

        let held = serde_json::json!({ "links": [room], "more": true });
        let nothing = serde_json::json!({ "links": [], "more": false });
        let answer = serde_json::json!({ "found": [held, nothing], "unread": "a long one" });
        let read = super::inside(&serde_json::json!({ INSIDE: answer })).unwrap();
        let told = (read.found.iter()).map(|(links, more)| (links.len(), *more));
        assert_eq!(told.collect::<Vec<_>>(), [(1, true), (0, false)]);
        assert_eq!(read.unread.as_deref(), Some("a long one"));
    }
}
