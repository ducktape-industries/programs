//! The web app the network serves, put up by the validators' vote and held with the one before it.
use ::program::{BlobId, Error, ExecCtx, QueryCtx, wrong_state};
use valset_contract::web::{WEB, Web, held_archive};
use valset_contract::{Adopted, WebUpdate};

use crate::announced::announce;

fn line(archive: &BlobId) -> Vec<u8> {
    let mut line = b"web/".to_vec();
    line.extend(abi::encode(archive));
    line
}

pub(crate) fn admits(ctx: &QueryCtx, archive: &BlobId) -> Result<(), Error> {
    let served_already = WEB.get(ctx)?.is_some_and(|web| web.archive == *archive);
    if served_already {
        return Err(wrong_state("the network serves this web app already"));
    }
    held_archive(ctx, *archive)
}

/// Whether the network still serves the web app an update takes the place of.
pub(crate) fn follows(ctx: &QueryCtx, update: &WebUpdate) -> Result<(), Error> {
    let served = WEB.get(ctx)?.map(|web| web.archive);
    if served != update.previous {
        return Err(wrong_state(
            "the network took up another web app since this vote opened: read Web and vote anew",
        ));
    }
    Ok(())
}

pub(crate) fn adopt(ctx: &ExecCtx, archive: BlobId) -> Result<(), Error> {
    let served = WEB.get(ctx)?;
    ctx.blob_hold_on(archive, line(&archive))?;
    let replaced = served.and_then(|web| web.before);
    if let Some(older) = replaced.filter(|older| *older != archive) {
        ctx.blob_release_lines(line(&older));
    }
    let before = served.map(|web| web.archive);
    let web = Web { archive, before };
    WEB.put(ctx, &web);
    announce(ctx, &Adopted::Web(web));
    Ok(())
}
