//! The screenshots a call carries sealed to the model nodes, each read and opened with this node's
//! key and put back as its image where it was taken for the program asking and the agent and node
//! the call names, or as words where it was not or this node can't open it.
use std::collections::BTreeMap;

use abi::BlobId;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use model_wire::Request;
use model_wire::unseal::{self, Unsealed};
use program::{Ctx, Error};

use crate::hosted;

pub(crate) async fn opened(ctx: &Ctx, request: &mut Request, requester: &str) -> Result<(), Error> {
    let mut opened = BTreeMap::new();
    for blob in unseal::sealed(request) {
        let unsealed = open(ctx, &blob).await?;
        opened.insert(blob, unsealed);
    }
    unseal::unseal(request, requester, &opened);
    Ok(())
}

async fn open(ctx: &Ctx, blob: &str) -> Result<Unsealed, Error> {
    let unshown = |why: String| Unsealed::Words(format!("screenshot {blob}: not shown, {why}"));
    let Some(id) = blob_id(blob) else {
        return Ok(unshown("as it names no blob".to_owned()));
    };
    let held = hosted::blobs(ctx, vec![id])
        .await?
        .into_iter()
        .next()
        .flatten();
    let Some(held) = held else {
        return Ok(unshown("as this node does not hold its blob".to_owned()));
    };
    match hosted::opened(ctx, held.body).await {
        Ok(value) => Ok(match abi::decode::<(Vec<u8>, Vec<u8>)>(&value) {
            Ok((bound, png)) => Unsealed::Shot {
                bound,
                data: STANDARD.encode(png),
            },
            Err(fault) => unshown(format!("as it holds no bound shot ({})", fault.sentence)),
        }),
        Err(error) => Ok(unshown(format!(
            "as this model node does not open it ({}); take it again",
            error.message
        ))),
    }
}

pub(crate) fn blob_id(blob: &str) -> Option<BlobId> {
    let digits = blob.as_bytes();
    let mut digest = [0u8; 32];
    if digits.len() != digest.len() * 2 {
        return None;
    }
    for (byte, pair) in digest.iter_mut().zip(digits.chunks(2)) {
        *byte = u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()?;
    }
    Some(BlobId::Sha256(digest))
}
