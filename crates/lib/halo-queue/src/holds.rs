//! The blobs an open request names, held on lines of its own until it leaves the queue, however it
//! ends, so nothing it names goes with the upload that brought it.
use ::program::{BlobId, Error, ExecCtx, code};

fn lines_of(id: u64) -> Vec<u8> {
    [b"queue/holds/".as_slice(), &id.to_be_bytes()].concat()
}

pub fn hold(ctx: &ExecCtx, id: u64, blobs: &[BlobId]) -> Result<(), Error> {
    hold_on(ctx, &lines_of(id), blobs)
}

fn hold_on(ctx: &ExecCtx, lines: &[u8], blobs: &[BlobId]) -> Result<(), Error> {
    for blob in blobs {
        let line = [lines, &abi::encode(blob)].concat();
        match ctx.blob_hold_on(*blob, line) {
            Err(refused) if refused.code != code::NOT_FOUND => return Err(refused),
            Ok(()) | Err(_) => {}
        }
    }
    Ok(())
}

fn lines_of_a_part(id: u64, part: &str) -> Vec<u8> {
    [lines_of(id).as_slice(), b"part/", &abi::encode(&part)].concat()
}

pub fn hold_for_a_part(ctx: &ExecCtx, id: u64, part: &str, blobs: &[BlobId]) -> Result<(), Error> {
    hold_on(ctx, &lines_of_a_part(id, part), blobs)
}

pub fn let_go_of_a_part(ctx: &ExecCtx, id: u64, part: &str) {
    ctx.blob_release_lines(lines_of_a_part(id, part));
}

pub(crate) fn let_go(ctx: &ExecCtx, id: u64) {
    ctx.blob_release_lines(lines_of(id));
}
