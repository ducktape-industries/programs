//! The web app a network serves, as every node reads it from the row whoever fills the role keeps it in, and
//! the archive a vote may put up.
use abi::BlobId;
pub use abi::web::{KIND, Web};
use program::{Error, QueryCtx, invalid, not_found};
use store::Item;

pub const WEB: Item<Web> = Item::new(abi::web::WEB);

/// A vote puts up only an archive that is held here, as the kind every node serves.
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
