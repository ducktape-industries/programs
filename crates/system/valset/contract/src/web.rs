//! The web app a network serves: the archive the validators' vote put up and the one before it, both
//! held here, so a vote can go back with no bytes to send. Every node serves the archive under /app.
//! The record's key, kind and shape are the kernel ABI's, since every node reads the record too.
use abi::BlobId;
pub use abi::web::{KIND, Web};
use program::{Error, QueryCtx, invalid, not_found};
use store::Item;

pub const WEB: Item<Web> = Item::new(abi::web::WEB);
pub const FILE: &str = "web.tar.zst";

pub fn held_archive(ctx: &QueryCtx, archive: BlobId) -> Result<(), Error> {
    let id = abi::hex(archive.digest());
    let Some(header) = ctx.blob_stat(archive) else {
        return Err(not_found(format!(
            "blob {id} is not held here: put the web app's archive as a {KIND} blob first"
        )));
    };
    if header.kind != KIND {
        return Err(invalid(format!(
            "blob {id} is a {} blob, not a {KIND} one: put the archive as kind {KIND}",
            header.kind
        )));
    }
    Ok(())
}
