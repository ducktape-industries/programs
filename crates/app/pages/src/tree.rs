//! Where each page stands among its siblings: a position key under its parent in its place, so
//! moving a page writes its own rows and a place's tree reads as one paged scan.
use ::program::{Error, ExecCtx, QueryCtx, corrupt, invalid, not_found};
use store::{PageRequest, PageResponse};

use crate::rules::{editor, listed_page, live};
use crate::state::{PAGES, SPOT, TREE};
use crate::{Listed, Page, PageId, Place, Spot, order};

fn put(ctx: &ExecCtx, place: &Place, parent: Option<PageId>, page: PageId, pos: Vec<u8>) {
    TREE.put(ctx, &(place.key(), parent, pos.clone()), &page);
    SPOT.put(ctx, &page, &pos);
}

pub(crate) fn place_last(
    ctx: &ExecCtx,
    place: &Place,
    parent: Option<PageId>,
    page: PageId,
) -> Result<(), Error> {
    let last_sibling = TREE.prefix_of(&(place.key(), parent)).reverse().limit(1);
    let last = TREE
        .scan(ctx, last_sibling)?
        .into_iter()
        .next()
        .map(|((_, _, pos), _)| pos);
    put(
        ctx,
        place,
        parent,
        page,
        order::between(last.as_deref(), None),
    );
    Ok(())
}

fn is_or_is_under(ctx: &QueryCtx, page: PageId, from: &Page) -> Result<bool, Error> {
    let mut at = from.clone();
    loop {
        if at.id == page {
            return Ok(true);
        }
        let Some(parent) = at.parent else {
            return Ok(false);
        };
        at = PAGES.get(ctx, &parent)?.ok_or_else(|| {
            corrupt(
                PAGES.prefix(),
                &parent.to_be_bytes(),
                "a parent page with no row",
            )
        })?;
    }
}

fn position_of_sibling(
    ctx: &QueryCtx,
    row: &Page,
    parent: Option<PageId>,
    after: PageId,
) -> Result<Vec<u8>, Error> {
    let anchor = live(ctx, after)?.ok_or_else(|| not_found(format!("there is no page {after}")))?;
    let same_parent = (anchor.place == row.place) & (anchor.parent == parent);
    let is_another_sibling = same_parent & (anchor.id != row.id);
    if !is_another_sibling {
        return Err(invalid(format!(
            "page {after} is not another page under the parent page {} moves to",
            row.id
        )));
    }
    SPOT.get(ctx, &after)?.ok_or_else(|| {
        invalid(format!(
            "page {after} has no place among its siblings yet: index_tree places it"
        ))
    })
}

pub(crate) fn move_page(
    ctx: &ExecCtx,
    page: PageId,
    parent: Option<PageId>,
    after: Option<PageId>,
) -> Result<(), Error> {
    let (_, mut row) = editor(ctx, page)?;
    if let Some(parent) = parent {
        let above =
            live(ctx, parent)?.ok_or_else(|| not_found(format!("there is no page {parent}")))?;
        let same_place = above.place == row.place;
        if !same_place {
            return Err(invalid(format!(
                "page {parent} lives in another place than page {page}"
            )));
        }
        if is_or_is_under(ctx, page, &above)? {
            return Err(invalid(format!(
                "page {page} can't go under itself or a page under it"
            )));
        }
    }
    let low = after
        .map(|after| position_of_sibling(ctx, &row, parent, after))
        .transpose()?;
    let siblings = TREE.prefix_of(&(row.place.key(), parent));
    let from = match &low {
        None => siblings,
        Some(pos) => siblings.after(TREE.key(&(row.place.key(), parent, pos.clone()))),
    };
    let high = TREE
        .scan(ctx, from.limit(2))?
        .into_iter()
        .find(|(_, id)| *id != page)
        .map(|((_, _, pos), _)| pos);
    let pos = order::between(low.as_deref(), high.as_deref());
    if let Some(was) = SPOT.get(ctx, &page)? {
        TREE.remove(ctx, &(row.place.key(), row.parent, was));
    }
    row.parent = parent;
    PAGES.put(ctx, &page, &row);
    put(ctx, &row.place, parent, page, pos);
    Ok(())
}

pub(crate) fn index_tree(ctx: &ExecCtx, list: PageRequest) -> Result<(), Error> {
    let walked = PAGES.range(ctx, &list)?;
    for (page, row) in &walked.items {
        let placed = SPOT.has(ctx, page);
        if !placed {
            place_last(ctx, &row.place, row.parent, *page)?;
        }
    }
    ctx.set_return_data(abi::encode(&walked.next));
    Ok(())
}

pub(crate) fn tree(
    ctx: &QueryCtx,
    place: &Place,
    list: &PageRequest,
) -> Result<PageResponse<Listed>, Error> {
    let listed = TREE
        .range_of(ctx, &place.key(), list)?
        .try_map(|(_, page)| listed_page(ctx, page))?;
    Ok(PageResponse {
        height: listed.height,
        items: listed.items.into_iter().flatten().collect(),
        next: listed.next,
    })
}

pub(crate) fn spots(
    ctx: &QueryCtx,
    place: &Place,
    list: &PageRequest,
) -> Result<PageResponse<Spot>, Error> {
    let spots = TREE
        .range_of(ctx, &place.key(), list)?
        .try_map(|((_, _, pos), page)| {
            listed_page(ctx, page).map(|listed| listed.map(|listed| Spot { listed, pos }))
        })?;
    Ok(PageResponse {
        height: spots.height,
        items: spots.items.into_iter().flatten().collect(),
        next: spots.next,
    })
}

pub(crate) fn spots_of(
    ctx: &QueryCtx,
    place: &Place,
    pages: &[PageId],
    list: &PageRequest,
) -> Result<PageResponse<Spot>, Error> {
    let scope = PageRequest::scope_of(&(place.clone(), pages.to_vec()));
    let asked = list.listing(ctx, scope)?.slice(pages)?;
    let mut items = Vec::new();
    for page in asked.items {
        let standing = live(ctx, page)?.filter(|row| row.place == *place);
        let pos = match standing {
            Some(_) => SPOT.get(ctx, &page)?,
            None => None,
        };
        let Some(pos) = pos else { continue };
        items.extend(listed_page(ctx, page)?.map(|listed| Spot { listed, pos }));
    }
    Ok(PageResponse {
        height: asked.height,
        items,
        next: asked.next,
    })
}
