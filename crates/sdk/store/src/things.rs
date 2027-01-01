//! The two questions of a program's things, for a reader that keeps lines of programs it knows none
//! of, as a sidebar does. link_things: the thing each of a program's own duck:// link paths belongs
//! to, what a line calls it and whether the line stands. links_listed: the things the program lists
//! for whoever asks, in its own order.
use abi::open::{Later, Open};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::{Error, QueryCtx};
use serde::{Deserialize, Serialize};

use crate::{PageRequest, PageResponse, PageRows};

pub const QUERY: &str = "link_things";
pub const LISTED: &str = "links_listed";

const ASKED: &str = "LinkThings";

/// The link paths of the lines a reader keeps, decoded, and the page of their things it wants. It is
/// asked as the account whose lines they are, since what is not theirs to read is told by who asks.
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
pub struct LinkThings {
    pub paths: Vec<Vec<String>>,
    pub page: PageRequest,
}

/// The page of a program's own list a reader wants, the program's first things first.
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
pub struct LinksListed {
    pub page: PageRequest,
}

/// One thing of a program, as a line of a list shows it to whoever asks.
#[derive(
    Clone,
    Debug,
    Default,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    Serialize,
    Deserialize,
)]
pub struct Thing {
    /// Its own path, which every link into it belongs to. With nothing in it the link leads to no one
    /// thing, as one to a screen of the program's does, and no line stands for it. That is said and
    /// never read out of silence: an answer that lacks its path does not read, and takes no line away.
    pub path: Vec<String>,
    /// What link_previews calls it, unless a line says it another way, as with a task's number and how
    /// it stands. With nothing in it nobody named the thing, and its reader says so in its own words.
    #[serde(default)]
    pub title: String,
    /// Nothing is left there for whoever asks: it was removed or put away, or is not theirs to read.
    /// A list lets its line go. link_standings' over is another thing: what came to its end and is
    /// still there to read, as a finished task, keeps its line.
    #[serde(default)]
    pub leaves_lists: bool,
    /// The program's own links_found finds it by this title, so a reader that finds things of its own
    /// beside that need not find this one too.
    #[serde(default)]
    pub is_found: bool,
    /// Whether `title` is only what anyone may be shown, since what the thing is called is encrypted: a
    /// reader that has the title from its own device keeps it over this. None where the program does not say.
    #[serde(default, with = "alone")]
    pub is_a_label: Later<Option<bool>>,
}

/// `Later` as the JSON of a reply has it: the value alone.
mod alone {
    use abi::open::Later;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    type Said = Later<Option<bool>>;

    pub fn serialize<S: Serializer>(said: &Said, to: S) -> Result<S::Ok, S::Error> {
        said.0.serialize(to)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<Said, D::Error> {
        Option::deserialize(from).map(Later)
    }
}

impl Thing {
    pub fn named(path: Vec<String>, title: impl Into<String>) -> Thing {
        Thing {
            path,
            title: title.into(),
            ..Thing::default()
        }
    }

    pub fn found(self) -> Thing {
        Thing {
            is_found: true,
            ..self
        }
    }

    pub fn leaves_lists(self) -> Thing {
        Thing {
            leaves_lists: true,
            ..self
        }
    }

    pub fn is_a_label(self, is_a_label: bool) -> Thing {
        Thing {
            is_a_label: Later(Some(is_a_label)),
            ..self
        }
    }
}

/// None of a path is a program that says nothing of it, as of one it does not know: the line of such a
/// link stands, called as it was.
///
/// Neither answer says its height, since both are followed (`PageRows`).
pub type Things = PageRows<(Vec<String>, Option<Open<Thing>>)>;

/// A page may hold fewer than its limit, or none, and still go on. It goes on past the last thing it
/// told, so of a list whose order moves with what happens a later page may tell a thing again or pass
/// it over: a reader that follows such a list reads it again from its start as it moves.
pub type Listed = PageRows<Open<Thing>>;

pub fn answer(
    ctx: &QueryCtx,
    ask: LinkThings,
    mut thing: impl FnMut(&[String]) -> Result<Option<Thing>, Error>,
) -> Result<Things, Error> {
    let things = crate::labels::each_path(ctx, "link-things", ask.paths, ask.page, |path| {
        Ok(thing(path)?.map(Open::from))
    });
    Ok(things?.into())
}

/// What a program says of each of its own paths, asked on chain as the program that asks: nothing of
/// those it says nothing of, and nothing at all where it is not asked.
pub fn asked_each(
    ctx: &QueryCtx,
    program: &str,
    paths: Vec<Vec<String>>,
) -> Result<Vec<(Vec<String>, Thing)>, Error> {
    let said = crate::asked::each::<Things>(ctx, program, ASKED, paths)?;
    let told = said.into_iter().flatten();
    Ok(told
        .filter_map(|(path, thing)| Some((path, thing?.read()?)))
        .collect())
}

pub fn listing(
    ask: LinksListed,
    list: impl FnOnce(PageRequest) -> Result<PageResponse<Thing>, Error>,
) -> Result<Listed, Error> {
    Ok(list(ask.page)?.map(Open::from).into())
}

#[cfg(feature = "json")]
pub fn listed_query(after: Option<&serde_json::Value>, limit: u64) -> serde_json::Value {
    serde_json::json!({ LISTED: { "page": { "after": after, "limit": limit } } })
}

#[cfg(feature = "json")]
pub fn listed_page(reply: &serde_json::Value) -> Option<(Vec<Thing>, Option<serde_json::Value>)> {
    let page = reply.get(LISTED)?;
    let listed = page.get("items")?.as_array()?;
    let things = listed.iter().cloned().map(serde_json::from_value);
    let next = page.get("next").filter(|next| !next.is_null()).cloned();
    Some((things.collect::<Result<_, _>>().ok()?, next))
}

#[cfg(test)]
mod tests {
    use super::*;
    use program::MockHost;

    fn path(steps: &[&str]) -> Vec<String> {
        steps.iter().map(|step| (*step).to_owned()).collect()
    }

    #[test]
    fn a_link_into_a_thing_answers_the_thing_and_one_nothing_is_said_of_answers_none() {
        let ask = LinkThings {
            paths: vec![path(&["general", "4"]), path(&["elsewhere"])],
            page: PageRequest::every(),
        };
        let general = Thing::named(path(&["general"]), "#general");
        let page = answer(
            &MockHost::default().query(MockHost::env("test")),
            ask,
            |path| Ok((path[0] == "general").then(|| general.clone())),
        )
        .unwrap();
        let said = |at: usize| page.items[at].1.as_ref().and_then(Open::read);
        assert_eq!((said(0), said(1)), (None, Some(general.clone())));
    }

    #[cfg(feature = "json")]
    #[test]
    fn an_answer_that_lacks_its_path_does_not_read_and_one_with_no_more_than_its_path_does() {
        let read = |thing: serde_json::Value| {
            let items = [(path(&["7", "4"]), thing)];
            let reply = serde_json::json!({ QUERY: { "items": items, "next": null } });
            crate::labels::page::<Thing>(QUERY, &reply).map(|(items, _)| items[0].1.clone())
        };
        assert_eq!(read(serde_json::json!({ "title": "Launch" })), None);
        assert_eq!(
            read(serde_json::json!({ "path": ["7"] })),
            Some(Some(Thing::named(path(&["7"]), "")))
        );
    }

    #[cfg(feature = "json")]
    #[test]
    fn a_listed_page_reads_past_a_later_field_and_goes_on_while_next_is_there() {
        let thing = serde_json::json!({
            "path": ["7"], "title": "Launch", "leaves_lists": false, "is_found": true, "sung": 3,
        });
        let reply = |next: serde_json::Value| serde_json::json!({ LISTED: { "items": [&thing], "next": next } });
        let launch = Thing::named(path(&["7"]), "Launch").found();
        assert_eq!(
            listed_page(&reply(serde_json::Value::Null)),
            Some((vec![launch.clone()], None))
        );
        assert_eq!(
            listed_page(&reply("07".into())),
            Some((vec![launch], Some("07".into())))
        );
        assert!(listed_page(&serde_json::json!({ "labels": [] })).is_none());
    }
}
