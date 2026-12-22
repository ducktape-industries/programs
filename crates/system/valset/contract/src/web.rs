//! The web app a network serves: the archive the validators' vote put up and the one before it, both
//! held here, so a vote can go back with no bytes to send. Every node serves the archive under /app.
use abi::BlobId;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::{Error, QueryCtx, invalid, not_found};
use store::Item;

pub const WEB: Item<Web> = Item::new("web");
pub const KIND: &str = "web";
pub const FILE: &str = "web.tar.zst";

/// The archive the network serves and the one it served before.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Web {
    pub archive: BlobId,
    pub before: Option<BlobId>,
}

pub fn held_archive(ctx: &QueryCtx, archive: BlobId) -> Result<(), Error> {
    let Some(header) = ctx.blob_stat(archive) else {
        return Err(not_found(format!(
            "{archive:?} is not held here: put the web app's archive as a {KIND} blob first"
        )));
    };
    if header.kind != KIND {
        return Err(invalid(format!(
            "{archive:?} is a {} blob, not a {KIND} one",
            header.kind
        )));
    }
    Ok(())
}
