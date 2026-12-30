//! What a list says of what stands in files: a file or folder by its name, a web page by its title,
//! and the folders files starts from by what it calls them. A sealed folder keeps its name for those
//! who can't read it too, since that it is there is no secret (`SealedTo`). What it holds is one, so
//! a path beneath it is called by its last step alone, whether or not anything stands there. Where
//! nothing stands, what a commit named there or a folder above it is gone, and of what none did files
//! says nothing: one made a moment ago may not have reached the node that is asked.
use ::program::{BlobId, Error, QueryCtx};
use identity_contract::ReadingAccount as _;
use store::things::{LISTED, Thing};

use crate::paths::{join, segments};
use crate::previews::{first_bytes, names_a_page, stands, text_of};
use crate::state::changed_after;
use crate::{EntryInfo, Node, PageRequest, PageResponse};

const HEAD_OF_A_PAGE: u64 = 64 * 1024;

/// The asker's home, then `/shared`, whether or not anything was put there yet.
pub(crate) fn starts(ctx: &QueryCtx) -> Result<Vec<Thing>, Error> {
    let home = match ctx.reading()?.account() {
        Some(account) => crate::homes::homes(ctx, vec![account])?.into_iter().next(),
        None => None,
    };
    let mut starts = Vec::new();
    if let Some(home) = home.flatten() {
        starts.push(Thing::named(segments(&home)?, "Home"));
    }
    starts.push(Thing::named(vec!["shared".to_owned()], "Shared").found());
    Ok(starts)
}

pub(crate) fn listed(ctx: &QueryCtx, page: &PageRequest) -> Result<PageResponse<Thing>, Error> {
    let starts = starts(ctx)?;
    let paths: Vec<&Vec<String>> = starts.iter().map(|start| &start.path).collect();
    page.listing(ctx, PageRequest::scope_of(&(LISTED, paths)))?
        .slice(&starts)
}

pub(crate) fn thing(
    ctx: &QueryCtx,
    starts: &[Thing],
    path: &[String],
) -> Result<Option<Thing>, Error> {
    if let Some(start) = starts.iter().find(|start| start.path == path) {
        return Ok(Some(start.clone()));
    }
    let Some(name) = path.last() else {
        return Ok(Some(Thing::default()));
    };
    let Ok(steps) = segments(&join(path)) else {
        return Ok(None);
    };
    let by_its_name = Thing::named(steps.clone(), name);
    if crate::sealed::is_beneath_one(ctx, &steps)? {
        return Ok(Some(by_its_name));
    }
    let Some((at, entry)) = stands(ctx, path)? else {
        if crate::sealed::at(ctx, &join(&steps))?.is_some() {
            return Ok(Some(by_its_name));
        }
        let has_stood = changed_after(ctx, &steps, 0)?.is_some();
        return Ok(has_stood.then(|| by_its_name.leaves_lists()));
    };
    Ok(Some(called(ctx, at, &entry)))
}

fn called(ctx: &QueryCtx, at: &[String], entry: &EntryInfo) -> Thing {
    let name = at.last().map_or("", String::as_str);
    let title = match &entry.node {
        Node::File { file, .. } if names_a_page(name) => title_of(ctx, file),
        Node::File { .. } | Node::Dir { .. } | Node::Symlink { .. } => None,
    };
    match title {
        Some(title) => Thing::named(at.to_vec(), title),
        None => Thing::named(at.to_vec(), name).found(),
    }
}

/// None too for a page whose bytes the node that answers can't read now, which is then called by its
/// file's name and holds up no other path asked beside it.
fn title_of(ctx: &QueryCtx, page: &BlobId) -> Option<String> {
    let head = first_bytes(ctx, page, HEAD_OF_A_PAGE).ok()?;
    crate::title::of_page(text_of(&head)?)
}
