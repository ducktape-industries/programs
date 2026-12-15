//! The screenshots a call carries sealed to the opener key, each read and opened with the secret this
//! node keeps for it and put back as its image where it was taken for the program asking and the
//! agent and node the call names, or as words where it was not or this node can't open it.
use std::collections::BTreeMap;

use abi::BlobId;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use model_wire::Request;
use model_wire::unseal::{self, Unsealed};
use program::{Ctx, Error};

use crate::{hosted, opening};

pub(crate) async fn opened(ctx: &Ctx, request: &mut Request, requester: &str) -> Result<(), Error> {
    let sealed = unseal::sealed(request);
    if sealed.is_empty() {
        return Ok(());
    }
    let seed = opening::seed(ctx).await?;
    let requester = opening::runs_as(ctx, requester)
        .await?
        .unwrap_or_else(|| requester.to_owned());
    let mut opened = BTreeMap::new();
    for blob in sealed {
        let unsealed = open(ctx, seed.as_ref(), &blob, &requester).await?;
        opened.insert(blob, unsealed);
    }
    unseal::unseal(request, &requester, &opened);
    Ok(())
}

async fn bound_now(ctx: &Ctx, bound: Vec<u8>, requester: &str) -> Result<Vec<u8>, Error> {
    let Some((program, rest)) = unseal::program_of(&bound) else {
        return Ok(bound);
    };
    if program == requester {
        return Ok(bound);
    }
    Ok(match opening::runs_as(ctx, program).await? {
        Some(now) => unseal::bound_as(&now, rest),
        None => bound,
    })
}

async fn open(
    ctx: &Ctx,
    seed: Option<&[u8; 32]>,
    blob: &str,
    requester: &str,
) -> Result<Unsealed, Error> {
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
    let Some(seed) = seed else {
        return Ok(unshown(
            "as this model node holds no opener key yet".to_owned(),
        ));
    };
    let (sealed_for, bound, png) = match opening::shot(seed, &held.body) {
        Ok(shot) => shot,
        Err(why) => return Ok(unshown(why)),
    };
    let me = &ctx.env().program;
    let runs_as = match sealed_for == *me {
        true => None,
        false => opening::runs_as(ctx, &sealed_for).await?,
    };
    Ok(match opening::for_me(me, &sealed_for, runs_as.as_deref()) {
        true => Unsealed::Shot {
            bound: bound_now(ctx, bound, requester).await?,
            data: STANDARD.encode(png),
        },
        false => unshown(format!("as it was sealed for {sealed_for}, not {me}")),
    })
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
