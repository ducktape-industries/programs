//! The pictures a call names by the blobs that hold their bytes, each blob read on this node and the
//! picture put back as the base64 its provider takes, or as words where one of its blobs can't be read,
//! so one picture out of reach leaves the call its others. A call that draws is refused instead.
use model_wire::{Failure, Request, named};
use program::{Ctx, all};

use crate::hosted;
use crate::sealed::blob_id;

pub(crate) async fn shown(ctx: &Ctx, request: &mut Request) -> Result<(), Failure> {
    let kept = named::kept(request);
    let read = all(kept.iter().map(|blob| read(ctx, blob))).await;
    named::show(request, &kept.into_iter().zip(read).collect())
}

async fn read(ctx: &Ctx, blob: &str) -> Result<Vec<u8>, String> {
    let id = blob_id(blob).ok_or("it is no blob's id")?;
    let held = hosted::blobs(ctx, vec![id]).await;
    let held = held.map_err(|error| format!("this node could not read it: {}", error.message))?;
    let blob = held.into_iter().next().flatten();
    Ok(blob.ok_or("this node does not hold it")?.body)
}
