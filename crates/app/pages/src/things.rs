//! What a list says of pages: the one a link leads into, and those pages lists for its reader, the
//! shared ones and then their own Home's, the one made last first, each by its title.
use ::program::{Error, QueryCtx};
use identity_contract::ReadingAccount as _;
use store::things::{LISTED, Thing};
use store::{PageRequest, PageResponse};

use crate::state::{KEEPERS, PAGES};
use crate::{PageId, Place, rules};

fn called(page: PageId, title: &str) -> Thing {
    Thing::named(vec![page.to_string()], title.trim())
}

pub(crate) fn thing(ctx: &QueryCtx, path: &[String]) -> Result<Option<Thing>, Error> {
    let Some(page) = path.first().and_then(|page| page.parse::<PageId>().ok()) else {
        return Ok(Some(Thing::default()));
    };
    let Some(row) = PAGES.get(ctx, &page)? else {
        return Ok(None);
    };
    let to_its_reader = match crate::kept::shown(ctx, page)? {
        true => rules::standing(ctx, row)?,
        false => None,
    };
    let Some(row) = to_its_reader else {
        return Ok(Some(called(page, "").leaves_lists()));
    };
    let title = rules::title_of(ctx, page)?;
    let is_looked_in = match row.place {
        Place::Shared => true,
        Place::Home(owner) => ctx.reading()?.account() == Some(owner),
    };
    Ok(Some(match is_looked_in {
        true => found_by_its_title(page, &title),
        false => called(page, &title),
    }))
}

fn found_by_its_title(page: PageId, title: &str) -> Thing {
    let thing = called(page, title);
    match thing.title.is_empty() {
        true => thing,
        false => thing.found(),
    }
}

pub(crate) fn listed(ctx: &QueryCtx, list: &PageRequest) -> Result<PageResponse<Thing>, Error> {
    let reader = ctx.reading()?.account();
    let listing = list.listing(ctx, PageRequest::scope_of(&(LISTED, reader)))?;
    let places = [
        Some((0u8, Place::Shared)),
        reader.map(|reader| (1, Place::Home(reader))),
    ];
    let titled = listing.each(places.into_iter().flatten(), |_, place, list| {
        let mut titled = rules::titles(ctx, &place, list)?;
        titled.items = KEEPERS.only_shown_rows(ctx, titled.items, |row| row.page)?;
        Ok(titled)
    })?;
    Ok(titled.map(|titled| found_by_its_title(titled.page, &titled.title)))
}
