//! A picture a call answers: put on the network as files' chunks in one bundle and named in the
//! answer, so no block carries its bytes and whoever keeps it as a file holds the blobs put here.
use contract::{PICTURE, Picture};
use model_wire::picture::{dimensions, format, plain_jpeg};
use program::Ctx;

use crate::answer::{Refused, Whole};
use crate::named::{Named, put};

pub(crate) async fn named(ctx: &Ctx, picture: Whole) -> Result<Named, Refused> {
    let Whole { media, body, .. } = picture;
    let side = format(&body).and_then(|format| dimensions(&body, format));
    let size = body.len() as u64;
    let plain = plain_jpeg(&body);
    let chunks = body.chunks(files_contract::CHUNK_SIZE as usize);
    let chunks = chunks.map(<[u8]>::to_vec).collect();
    let (bundle, blobs) = put(ctx, files_contract::CHUNK, chunks).await?;
    let said = Picture {
        media,
        size,
        chunks: blobs.iter().map(|blob| abi::hex(blob.digest())).collect(),
        width: side.map(|(width, _)| width),
        height: side.map(|(_, height)| height),
        plain,
    };
    Ok(Named {
        whole: Whole {
            media: PICTURE.to_owned(),
            ..Whole::json(&said)
        },
        bundle,
    })
}
