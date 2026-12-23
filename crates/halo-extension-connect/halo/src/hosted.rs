//! The host calls the door makes: queries at its node's head as the node or a key it keeps, connect's
//! ops landed as its node, randomness, keys, a client's metadata document, one code blob at a time.
use abi::role::halo::http::{Head, Method, Response};
use abi::role::halo::{
    BLOBS_READ, BlobsRead, HTTP, LAND, QUERY, QUERY_AS, QueryAs, QueryAsk, SECRETS, SecretAsk,
};
use abi::{Blob, BlobId};
use borsh::{BorshDeserialize, BorshSerialize};
use program::kernel::error_from;
use program::{Ctx, Error, unexpected_reply};

fn decoded<T: BorshDeserialize>(bytes: &[u8]) -> Result<T, Error> {
    abi::decode(bytes).map_err(error_from)
}

fn own(ctx: &Ctx) -> String {
    ctx.env().program.to_string()
}

pub(crate) fn said(error: Error) -> String {
    error.message
}

pub(crate) async fn asked(ctx: &Ctx, program: &str, query: Vec<u8>) -> Result<Vec<u8>, Error> {
    let ask = QueryAsk {
        program: program.to_owned(),
        query,
    };
    ctx.call_raw(QUERY, abi::encode(&ask)).await
}

pub(crate) async fn asked_as(
    ctx: &Ctx,
    key: &str,
    program: &str,
    query: Vec<u8>,
) -> Result<Vec<u8>, Error> {
    let ask = QueryAs {
        key: key.to_owned(),
        program: program.to_owned(),
        query,
    };
    ctx.call_raw(QUERY_AS, abi::encode(&ask)).await
}

pub(crate) async fn read<Q: BorshSerialize, R: BorshDeserialize>(
    ctx: &Ctx,
    program: &str,
    query: &Q,
) -> Result<R, Error> {
    decoded(&asked(ctx, program, abi::encode(query)).await?)
}

pub(crate) async fn connect(ctx: &Ctx, query: &connect::Query) -> Result<connect::Reply, Error> {
    read(ctx, &own(ctx), query).await
}

pub(crate) async fn land(ctx: &Ctx, op: &connect::Op) -> Result<Vec<u8>, Error> {
    let asked = (own(ctx), abi::encode(op));
    ctx.call_raw(LAND, abi::encode(&asked)).await
}

pub(crate) async fn random(ctx: &Ctx) -> Result<String, Error> {
    let ask = SecretAsk::Random { len: 32 };
    let bytes: Vec<u8> = decoded(&ctx.call_raw(SECRETS, abi::encode(&ask)).await?)?;
    Ok(abi::hex(&bytes))
}

pub(crate) async fn page_secret(ctx: &Ctx) -> Result<Vec<u8>, Error> {
    let ask = SecretAsk::Make {
        name: "pages".to_owned(),
        len: 32,
    };
    decoded(&ctx.call_raw(SECRETS, abi::encode(&ask)).await?)
}

pub(crate) async fn key(ctx: &Ctx, name: &str) -> Result<Vec<u8>, Error> {
    let ask = SecretAsk::Key {
        name: name.to_owned(),
    };
    decoded(&ctx.call_raw(SECRETS, abi::encode(&ask)).await?)
}

pub(crate) async fn reads_as(ctx: &Ctx, key: Vec<u8>) -> Result<Option<u64>, Error> {
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    let asked = identity_contract::Query::ReadsAs { key };
    match read(ctx, &identity, &asked).await? {
        identity_contract::Reply::Number(number) => Ok(number),
        other => Err(unexpected_reply(&identity, "ReadsAs", &other)),
    }
}

pub(crate) async fn fetched(ctx: &Ctx, url: &str) -> Result<Response, Error> {
    let head = Head {
        method: Method::Get,
        target: url.to_owned(),
        headers: vec![("accept".to_owned(), "application/json".to_owned())],
    };
    let asked = abi::encode(&(head, Vec::<u8>::new()));
    decoded(&ctx.call_raw(HTTP, asked).await?)
}

pub(crate) async fn code(ctx: &Ctx, id: BlobId) -> Result<Option<Vec<u8>>, Error> {
    let ask = BlobsRead { ids: vec![id] };
    let read: Vec<Option<Blob>> = decoded(&ctx.call_raw(BLOBS_READ, abi::encode(&ask)).await?)?;
    Ok(read.into_iter().next().flatten().map(|blob| blob.body))
}
