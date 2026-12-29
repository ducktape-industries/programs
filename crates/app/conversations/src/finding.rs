//! The messages a reader finds by what they typed, as links: those they read that hold every word of
//! it, newest first, each from the first word found on, beside where it was said and by whom.
use std::collections::BTreeMap;

use ::program::{Error, Principal, QueryCtx};
use conversations_contract::{author_name, naming_mentions, plain_text};
use store::found::{FoundBy, FoundLink};
use store::{PageRequest, PageResponse};

use crate::index::Within;
use crate::reader::Reader;
use crate::{Address, MsgRow};

pub(crate) fn links(
    ctx: &QueryCtx,
    reader: &Reader,
    typed: &str,
    page: &PageRequest,
) -> Result<PageResponse<FoundLink>, Error> {
    let terms = words::search_terms(typed);
    let mut origins: BTreeMap<(String, Principal), String> = BTreeMap::new();
    let found = crate::queries::text_search(ctx, reader, typed, Within::Everywhere, page)?;
    let links = found.try_map(|row| {
        let Some(at) = Address::of_root_key(&row.root_key) else {
            return Ok(None);
        };
        let origin = (row.root_key.clone(), row.author.clone());
        let beside = match origins.get(&origin) {
            Some(beside) => beside.clone(),
            None => {
                let place = crate::previews::named(ctx, &at)?;
                let beside = format!("{place} · {}", author_name(ctx, &row.author)?);
                origins.insert(origin, beside.clone());
                beside
            }
        };
        link(ctx, at, row, beside, &terms)
    })?;
    Ok(links.filter_map(|link| link))
}

fn link(
    ctx: &QueryCtx,
    mut at: Address,
    row: MsgRow,
    beside: String,
    terms: &[String],
) -> Result<Option<FoundLink>, Error> {
    crate::names::Names::current(ctx).address(&mut at)?;
    let path = crate::link::path(&at, Some(row.seq));
    let path: Vec<&str> = path.iter().map(String::as_str).collect();
    let row = crate::voices::in_its_words(ctx, row)?;
    let said = plain_text(&naming_mentions(ctx, &row.blocks)?);
    let address = ducklink::path(&ctx.env().program, &path);
    Ok(address.map(|address| FoundLink {
        address,
        name: words::from_the_word_found(&said, terms),
        beside,
        by: FoundBy::Words,
    }))
}
