//! The host calls a model endpoint makes: an http request opened and read a chunk at a time, and
//! the service's secrets on the node that runs it.
use abi::role::egress::http::{Head, Opened};
use abi::role::egress::{HTTP, HTTP_NEXT, HTTP_OPEN, SECRETS, SecretAsk};
use borsh::BorshDeserialize;
use program::{Ctx, Error, decoded};

fn read<T: BorshDeserialize>(shape: &str, bytes: &[u8]) -> Result<T, Error> {
    decoded("model-endpoint", shape, bytes)
}

pub(crate) async fn open(ctx: &Ctx, head: &Head, body: Vec<u8>) -> Result<Opened, Error> {
    let asked = abi::encode(&(HTTP.to_owned(), head.clone(), body));
    let answer = ctx.call_raw(HTTP_OPEN, asked).await?;
    read("Opened", &answer)
}

pub(crate) async fn next(ctx: &Ctx, stream: u64) -> Result<Option<Vec<u8>>, Error> {
    let answer = ctx.call_raw(HTTP_NEXT, abi::encode(&stream)).await?;
    read("Option<Vec<u8>>", &answer)
}

pub(crate) async fn whole(ctx: &Ctx, stream: u64) -> Result<Vec<u8>, Error> {
    let mut body = Vec::new();
    while let Some(chunk) = next(ctx, stream).await? {
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

pub(crate) async fn secret(ctx: &Ctx, name: &str) -> Result<Option<Vec<u8>>, Error> {
    let ask = SecretAsk::Get {
        name: name.to_owned(),
    };
    let answer = ctx.call_raw(SECRETS, abi::encode(&ask)).await?;
    read("Option<Vec<u8>>", &answer)
}

pub(crate) async fn keep(ctx: &Ctx, name: &str, value: Vec<u8>) -> Result<(), Error> {
    let ask = SecretAsk::Put {
        name: name.to_owned(),
        value,
    };
    ctx.call_raw(SECRETS, abi::encode(&ask)).await?;
    Ok(())
}
