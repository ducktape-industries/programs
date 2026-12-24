//! Calls the sending placement makes of the node it runs on: its key, push's own queries, its kept
//! secrets, the body blob it puts and the ops it lands.
use abi::role::halo::{
    BLOBS_PUT, BlobsAsk, BlobsPut, LAND, PLACEMENT, Placement, QUERY, QueryAsk, SECRETS, SecretAsk,
};
use blob::contract::{Op as Blobs, Released};
use borsh::{BorshDeserialize, BorshSerialize};
use program::{Ctx, Error, kernel::error_from, wrong_state};

use crate::{Key, Query, Reply};

pub(crate) fn decode<T: BorshDeserialize>(bytes: &[u8]) -> Result<T, Error> {
    abi::decode(bytes).map_err(error_from)
}

pub(crate) async fn node(ctx: &Ctx) -> Result<Key, Error> {
    let placement: Placement = decode(&ctx.call_raw(PLACEMENT, []).await?)?;
    placement
        .node
        .try_into()
        .map_err(|_| wrong_state("push needs a node key"))
}

pub(crate) async fn asked<R: BorshDeserialize>(
    ctx: &Ctx,
    program: &str,
    query: &impl BorshSerialize,
) -> Result<R, Error> {
    decode(&asked_raw(ctx, program, abi::encode(query)).await?)
}

pub(crate) async fn asked_raw(ctx: &Ctx, program: &str, query: Vec<u8>) -> Result<Vec<u8>, Error> {
    let program = program.to_owned();
    ctx.call_raw(QUERY, abi::encode(&QueryAsk { program, query }))
        .await
}

pub(crate) async fn query(ctx: &Ctx, query: Query) -> Result<Reply, Error> {
    asked(ctx, &ctx.env().program, &query).await
}

pub(crate) async fn secret<T: BorshDeserialize>(ctx: &Ctx, ask: SecretAsk) -> Result<T, Error> {
    decode(&ctx.call_raw(SECRETS, abi::encode(&ask)).await?)
}

/// None where what a device gave is of no use to this node: sealed to another key, or a key nothing seals to.
pub(crate) async fn offered<T: BorshDeserialize>(
    ctx: &Ctx,
    ask: SecretAsk,
) -> Result<Option<T>, Error> {
    match secret(ctx, ask).await {
        Ok(answer) => Ok(Some(answer)),
        Err(error) => match error.code.as_str() {
            program::code::INVALID_INPUT | program::code::UNAUTHORIZED => Ok(None),
            _ => Err(error),
        },
    }
}

pub(crate) async fn kept<T: BorshDeserialize>(ctx: &Ctx, name: &str) -> Result<Option<T>, Error> {
    let bytes = kept_bytes(ctx, name).await?;
    bytes.as_deref().map(decode).transpose()
}

pub(crate) async fn kept_bytes(ctx: &Ctx, name: &str) -> Result<Option<Vec<u8>>, Error> {
    secret(ctx, SecretAsk::Get { name: name.into() }).await
}

pub(crate) async fn forget(ctx: &Ctx, name: &str) -> Result<(), Error> {
    let ask = SecretAsk::Remove { name: name.into() };
    ctx.call_raw(SECRETS, abi::encode(&ask)).await.map(drop)
}

pub(crate) async fn keep<T: BorshSerialize>(ctx: &Ctx, name: &str, value: &T) -> Result<(), Error> {
    let ask = SecretAsk::Put {
        name: name.into(),
        value: abi::encode(value),
    };
    ctx.call_raw(SECRETS, abi::encode(&ask)).await.map(drop)
}

pub(crate) async fn put(
    ctx: &Ctx,
    kind: &str,
    bytes: Vec<u8>,
) -> Result<(u64, abi::BlobId), Error> {
    let ask = BlobsAsk {
        blobs: vec![(kind.to_owned(), bytes)],
    };
    let put: BlobsPut = decode(&ctx.call_raw(BLOBS_PUT, abi::encode(&ask)).await?)?;
    let bundle = put
        .bundle
        .ok_or_else(|| wrong_state("the node put the batch body in no bundle"))?;
    match <[abi::BlobId; 1]>::try_from(put.blobs) {
        Ok([blob]) => Ok((bundle, blob)),
        Err(_) => Err(wrong_state(
            "the node put the batch body as other than one blob",
        )),
    }
}

pub(crate) async fn land(ctx: &Ctx, program: &str, op: Vec<u8>) -> Result<Vec<u8>, Error> {
    let ask = (program.to_owned(), op);
    ctx.call_raw(LAND, abi::encode(&ask)).await
}

pub(crate) async fn release(ctx: &Ctx, bundle: u64, kind: &str) -> Result<(), Error> {
    let programs_contract::Reply::Roles(roles) = asked(
        ctx,
        programs_contract::PROGRAM,
        &programs_contract::Query::Roles,
    )
    .await?
    else {
        return Err(wrong_state("programs answered Roles with another reply"));
    };
    let blobs = roles
        .bound(abi::role::BLOBS)
        .map_err(error_from)?
        .to_owned();
    let mut from = Some(bundle);
    while let Some(at) = from {
        let op = Blobs::Release {
            from: at,
            to: bundle + 1,
            kind: kind.to_owned(),
        };
        let released: Released = decode(&land(ctx, &blobs, abi::encode(&op)).await?)?;
        from = released.next;
    }
    Ok(())
}
