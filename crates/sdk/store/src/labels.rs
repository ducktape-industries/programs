//! The link_previews contract: what every program answers for its own duck:// link paths and what
//! every view asks, plain-text labels a page at a time. A program labels its things. The app itself, which an empty
//! path is, and the screens it offers are named by its view's manifest, where a view reads them.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::{Error, QueryCtx};
use serde::{Deserialize, Serialize};

use crate::{PageRequest, PageResponse};

pub const QUERY: &str = "link_previews";
const ASKED: &str = "LinkPreviews";

/// The link paths a reader shows, decoded, and the page of their labels it wants.
#[derive(
    Clone,
    Debug,
    Default,
    PartialEq,
    PartialOrd,
    Ord,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    Serialize,
    Deserialize,
)]
pub struct LinkPreviews {
    pub paths: Vec<Vec<String>>,
    pub page: PageRequest,
}

pub type Labelled = (Vec<String>, Option<String>);

pub type Labels = PageResponse<Labelled>;

pub fn answer(
    ctx: &QueryCtx,
    ask: LinkPreviews,
    mut label: impl FnMut(&[String]) -> Result<Option<String>, Error>,
) -> Result<Labels, Error> {
    each_path(ctx, "link-previews", ask.paths, ask.page, |path| {
        Ok(label(path)?.filter(|text| !text.trim().is_empty()))
    })
}

/// What each path answers, or null.
pub(crate) type Each<T> = PageResponse<(Vec<String>, Option<T>)>;

pub(crate) fn each_path<T>(
    ctx: &QueryCtx,
    listing: &str,
    mut paths: Vec<Vec<String>>,
    page: PageRequest,
    mut read: impl FnMut(&[String]) -> Result<Option<T>, Error>,
) -> Result<Each<T>, Error> {
    paths.sort();
    paths.dedup();
    let one_reference_unless_asked = PageRequest {
        after: page.after,
        limit: Some(page.limit.unwrap_or(1)),
    };
    let scope = PageRequest::scope_of(&(listing, &paths));
    one_reference_unless_asked
        .listing(ctx, scope)?
        .slice(&paths)?
        .try_map(|path| {
            let answer = read(&path)?;
            Ok((path, answer))
        })
}

/// What a program calls one of its own paths, or none where it calls it nothing or is not asked.
pub fn asked(ctx: &QueryCtx, program: &str, path: Vec<String>) -> Result<Option<String>, Error> {
    let said = crate::asked::one(ctx, program, ASKED, path)?;
    Ok(said.flatten())
}

/// What a program calls each of its own paths, without those it calls nothing: none of them where it
/// is not asked.
pub fn asked_each(
    ctx: &QueryCtx,
    program: &str,
    paths: Vec<Vec<String>>,
) -> Result<Vec<(Vec<String>, String)>, Error> {
    let said = crate::asked::each::<Labels>(ctx, program, ASKED, paths)?;
    let named = said.into_iter().flatten();
    Ok(named
        .filter_map(|(path, said)| Some((path, said?)))
        .collect())
}

#[cfg(feature = "json")]
pub fn query(
    name: &str,
    paths: &[Vec<String>],
    after: &serde_json::Value,
    limit: u64,
) -> serde_json::Value {
    serde_json::json!({ name: { "paths": paths, "page": { "after": after, "limit": limit } } })
}

#[cfg(feature = "json")]
pub type Answered<T> = Vec<(Vec<String>, Option<T>)>;

#[cfg(feature = "json")]
pub fn page<T: serde::de::DeserializeOwned>(
    name: &str,
    reply: &serde_json::Value,
) -> Option<(Answered<T>, serde_json::Value)> {
    let page = reply.get(name)?;
    let items = serde_json::from_value(page.get("items")?.clone()).ok()?;
    Some((items, page.get("next")?.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use program::MockHost;

    fn ask(host: &MockHost, paths: &[&[&str]], page: PageRequest) -> Labels {
        let ctx = host.query(MockHost::env("labels"));
        let paths = paths
            .iter()
            .map(|path| path.iter().map(|part| part.to_string()).collect())
            .collect();
        answer(&ctx, LinkPreviews { paths, page }, |path| {
            if path.first().is_some_and(|first| first == "blank") {
                return Ok(Some(" ".into()));
            }
            let known = path.first().is_some_and(|first| first == "known");
            Ok(known.then(|| path.join(" ")))
        })
        .unwrap()
    }

    #[test]
    fn labels_are_sorted_deduplicated_one_a_page_unless_asked_and_resume_from_next() {
        let host = MockHost::default();
        let paths: &[&[&str]] = &[&["known", "b"], &["other"], &["known", "a"], &["other"]];
        let first = ask(&host, paths, PageRequest::default());
        assert_eq!(
            first.items,
            vec![(vec!["known".into(), "a".into()], Some("known a".into()))]
        );
        let rest = ask(&host, paths, PageRequest::resume(first.next.clone(), 10));
        assert_eq!(
            rest.items,
            vec![
                (vec!["known".into(), "b".into()], Some("known b".into())),
                (vec!["other".into()], None),
            ]
        );
        assert_eq!(rest.next, None);
    }

    #[test]
    fn a_blank_label_is_no_label() {
        let host = MockHost::default();
        let page = ask(&host, &[&["blank"]], PageRequest::default());
        assert_eq!(page.items, vec![(vec!["blank".into()], None)]);
    }

    #[test]
    fn a_cursor_of_other_paths_is_refused() {
        let host = MockHost::default();
        let first = ask(&host, &[&["a"], &["b"]], PageRequest::default());
        let ctx = host.query(MockHost::env("labels"));
        let other = LinkPreviews {
            paths: vec![vec!["c".into()], vec!["d".into()]],
            page: PageRequest::resume(first.next, 1),
        };
        assert!(answer(&ctx, other, |_| Ok(None)).is_err());
    }
}
