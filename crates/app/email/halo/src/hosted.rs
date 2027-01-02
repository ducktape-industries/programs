//! The host calls the door makes: email read at its node's head, the parts of a body put and read,
//! and email's op landed as its node.
use std::ops::Range;

use abi::role::halo::{
    BLOBS_PUT, BLOBS_READ, BlobsAsk, BlobsPut, BlobsRead, LAND, QUERY, QueryAsk,
};
use abi::{Blob, BlobId};
use blob::contract::{Op as Blobs, Released};
use borsh::{BorshDeserialize, BorshSerialize};
use email::{BODY, Op, Query, Reply};
use program::{Ctx, Error, ProgramId, kernel::error_from, wrong_state};

fn decoded<T: BorshDeserialize>(bytes: &[u8]) -> Result<T, Error> {
    abi::decode(bytes).map_err(error_from)
}

pub(crate) async fn email(ctx: &Ctx, query: &Query) -> Result<Reply, Error> {
    let ask = QueryAsk {
        program: ctx.env().program.clone(),
        query: abi::encode(query),
    };
    decoded(&ctx.call_raw(QUERY, abi::encode(&ask)).await?)
}

async fn landed(ctx: &Ctx, program: ProgramId, op: &impl BorshSerialize) -> Result<Vec<u8>, Error> {
    ctx.call_raw(LAND, abi::encode(&(program, abi::encode(op))))
        .await
}

pub(crate) async fn land(ctx: &Ctx, op: &Op) -> Result<(), Error> {
    landed(ctx, ctx.env().program.clone(), op).await.map(drop)
}

pub(crate) async fn put(ctx: &Ctx, parts: Vec<Vec<u8>>) -> Result<(u64, Vec<BlobId>), Error> {
    let blobs = parts.into_iter().map(|part| (BODY.to_owned(), part));
    let ask = BlobsAsk {
        blobs: blobs.collect(),
    };
    let put: BlobsPut = decoded(&ctx.call_raw(BLOBS_PUT, abi::encode(&ask)).await?)?;
    let bundle = (put.bundle).ok_or_else(|| wrong_state("the node put a body under no bundle"))?;
    Ok((bundle, put.blobs))
}

pub(crate) async fn blobs(ctx: &Ctx, ids: Vec<BlobId>) -> Result<Vec<Vec<u8>>, Error> {
    let answer = ctx
        .call_raw(BLOBS_READ, abi::encode(&BlobsRead { ids }))
        .await?;
    let read: Vec<Option<Blob>> = decoded(&answer)?;
    let gone = || wrong_state("a part of the letter is no longer held");
    (read.into_iter())
        .map(|blob| blob.map(|blob| blob.body).ok_or_else(gone))
        .collect()
}

/// Ends the node's custody of the bodies it put in these bundles: a mail that keeps one holds it from
/// here on.
pub(crate) async fn release(ctx: &Ctx, bundles: Range<u64>) -> Result<(), Error> {
    let blobs = ctx.env().role(abi::role::BLOBS)?.clone();
    let mut from = Some(bundles.start);
    while let Some(at) = from {
        let op = Blobs::Release {
            from: at,
            to: bundles.end,
            kind: BODY.to_owned(),
        };
        let released: Released = decoded(&landed(ctx, blobs.clone(), &op).await?)?;
        from = released.next;
    }
    Ok(())
}
