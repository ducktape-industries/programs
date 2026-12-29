//! A page as somebody with no account reads it: the one page that the key they sign by opens, as
//! identity keeps it, shown to whoever holds that key while the page is live and everyone's here.
use ::program::{Error, QueryCtx, not_found};
use abi::open::Open;
use identity_contract::{CallsAccount as _, OpenedOutside as _, ResourceAddress};
use personal_trait::keeping::Keeper;
use store::PageRequest;

use crate::state::{BLOCKS, KEEPERS};
use crate::{BlockId, Kind, Outside, OutsideBlock, OutsidePicture, Page, PageBlock, PageId, rules};

fn opens_nothing() -> Error {
    not_found(
        "the key this is signed with opens no page: its link was closed or never opened, or the page is gone",
    )
}

fn no_picture(block: BlockId) -> Error {
    not_found(format!("block {block} of the page shows no picture"))
}

fn page_at(ctx: &QueryCtx, place: &ResourceAddress) -> Option<PageId> {
    let is_a_page_here = place.program == ctx.env().program && place.kind == "page";
    let page = place.id.parse::<PageId>().ok()?;
    let is_written_as_pages_writes_it = page.to_string() == place.id;
    (is_a_page_here & is_written_as_pages_writes_it).then_some(page)
}

fn opened(ctx: &QueryCtx) -> Result<Page, Error> {
    let place = ctx.opened_outside()?;
    let Some(page) = place.and_then(|place| page_at(ctx, &place)) else {
        return Err(opens_nothing());
    };
    let live = rules::live(ctx, page)?;
    let is_everyones = KEEPERS.of(ctx, page)? == Keeper::Shared;
    live.filter(|_| is_everyones).ok_or_else(opens_nothing)
}

fn shown(block: PageBlock) -> OutsideBlock {
    let kind = match block.kind {
        Kind::Image { url } => Kind::Image {
            url: url.rsplit('/').next().unwrap_or_default().to_owned(),
        },
        kind => kind,
    };
    OutsideBlock {
        id: block.id,
        parent: block.parent,
        pos: block.pos,
        kind,
        text: block.text,
        marks: block.marks,
        checked: block.checked,
    }
}

pub(crate) fn outside(ctx: &QueryCtx, list: &PageRequest) -> Result<Outside, Error> {
    let page = opened(ctx)?;
    let read = rules::blocks(ctx, page.id, list)?;
    let blocks = read.items.into_iter().map(shown);
    Ok(Outside {
        page: page.id,
        by: ctx.called(page.by)?,
        blocks: blocks.map(|block| Open::of(&block)).collect(),
        next: read.next,
    })
}

fn path_in_files(ctx: &QueryCtx, url: &str) -> Result<Option<String>, Error> {
    if url.starts_with('/') {
        return Ok(Some(url.to_owned()));
    }
    let Ok(link) = ducklink::Link::parse(url) else {
        return Ok(None);
    };
    if crosspond_trait::this_chain(ctx).as_ref() != Some(&link.chain) {
        return Ok(None);
    }
    let Some(files) = files_trait::seated(ctx) else {
        return Ok(None);
    };
    let is_in_files = ctx.same_program(link.program.as_str(), &files)?;
    Ok(is_in_files.then(|| format!("/{}", link.tail.join("/"))))
}

pub(crate) fn picture(
    ctx: &QueryCtx,
    block: BlockId,
    offset: u64,
) -> Result<OutsidePicture, Error> {
    let page = opened(ctx)?;
    let Some(Kind::Image { url }) = BLOCKS.get(ctx, &(page.id, block))?.map(|row| row.kind) else {
        return Err(no_picture(block));
    };
    let Some(path) = path_in_files(ctx, &url)? else {
        return Err(no_picture(block));
    };
    let Some(found) = files_trait::file_at(ctx, &path, None)? else {
        return Err(no_picture(block));
    };
    let read = files_trait::read_part(ctx, &path, found.snapshot, offset)?;
    Ok(OutsidePicture {
        file: found.file,
        bytes: read.bytes,
        ends: read.ends,
    })
}
