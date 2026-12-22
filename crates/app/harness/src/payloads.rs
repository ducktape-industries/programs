//! Transcript payloads are held blobs; committed rows contain only their content identities.
use ::program::{Error, ExecCtx, HashKind, Range};
pub(crate) use harness_contract::Payloads;

pub(crate) fn store_transcripts(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
    limit: u64,
) -> Result<(), Error> {
    if limit == 0 {
        return Err(::program::invalid(
            "transcript storage needs a nonzero page limit",
        ));
    }
    let mut remaining = limit;
    let mut last = None;
    for (inline, stored) in [
        ("frame/", "frame-blob/"),
        ("held/", "held-blob/"),
        ("live/", "live-blob/"),
    ] {
        let mut scan = Range::prefix(inline).limit(remaining);
        if let Some(after) = &after {
            let end = scan.end.as_ref().unwrap();
            if after >= end {
                continue;
            }
            if after >= &scan.start {
                scan = scan.after(after);
            }
        }
        for entry in ctx.scan(scan) {
            let suffix = &entry.key[inline.len()..];
            let line = [stored.as_bytes(), suffix].concat();
            let id =
                ctx.blob_put_on(HashKind::Sha256, "transcript", entry.value, line.as_slice())?;
            ctx.put(line.as_slice(), &id);
            ctx.delete(entry.key.as_slice());
            last = Some(entry.key);
            remaining -= 1;
        }
        if remaining == 0 {
            break;
        }
    }
    let next = if remaining == 0 { last } else { None };
    ctx.set_return_data(abi::encode(&next));
    Ok(())
}
