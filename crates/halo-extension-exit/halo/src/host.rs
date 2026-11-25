//! The exit's host calls: each halo target it uses, typed, and the queries it asks other
//! programs through the halo's `QUERY`, read over rows the halo proved.
use abi::BlobId;
use abi::role::halo::{
    BLOBS, BlobsAsk, HOLD, LAND, PLACEMENT, PROCESS, Placement, Port, ProcessAsk, QUERY, QueryAsk,
    Resident, Residing, SECRETS, SecretAsk, Stopped, WORKDIR, WorkdirAsk,
};
use program::kernel::error_from;
use program::{Ask, Ctx, Error, Interface};

fn decoded<T: borsh::BorshDeserialize>(bytes: &[u8]) -> Result<T, Error> {
    abi::decode(bytes).map_err(error_from)
}

fn is_not_found(error: &Error) -> bool {
    error.code == program::code::NOT_FOUND
}

async fn queried(ctx: &Ctx, program: &str, query: Vec<u8>) -> Result<Vec<u8>, Error> {
    let asked = QueryAsk {
        program: program.into(),
        query,
    };
    ctx.call_raw(QUERY, abi::encode(&asked)).await
}

async fn asked<A: Ask>(ctx: &Ctx, ask: A) -> Result<A::Reply, Error> {
    let query: <A::Program as Interface>::Query = ask.into();
    let program = <A::Program as Interface>::NAME;
    let answer = queried(ctx, program, abi::encode(&query)).await?;
    let reply: <A::Program as Interface>::Reply = decoded(&answer)?;
    A::answer(reply)
        .ok_or_else(|| program::wrong_state(format!("{program} answered another query")))
}

pub async fn hold(ctx: &Ctx) -> Result<(), Error> {
    ctx.call_raw(HOLD, Vec::new()).await.map(drop)
}

pub async fn placement(ctx: &Ctx) -> Result<Placement, Error> {
    decoded(&ctx.call_raw(PLACEMENT, Vec::new()).await?)
}

pub async fn name_of(ctx: &Ctx, number: u64) -> Result<String, Error> {
    let account = asked(ctx, identity_contract::ask::Get { number }).await?;
    let account = account.ok_or_else(|| program::not_found(format!("no account {number}")))?;
    Ok(account.card.name)
}

pub async fn listening(ctx: &Ctx, id: u64) -> Result<Vec<Port>, Error> {
    let halo = (ctx.env().roles.bound(abi::role::HALO))
        .map_err(error_from)?
        .to_string();
    let query = abi::role::halo::Query::Listening { id };
    let answer = queried(ctx, &halo, abi::encode(&query)).await?;
    match decoded(&answer)? {
        abi::role::halo::Reply::Listening(ports) => Ok(ports),
        _ => Err(program::wrong_state(
            "halo answered Listening with another reply",
        )),
    }
}

pub async fn members(
    ctx: &Ctx,
    group: u64,
    after: Option<Vec<u8>>,
) -> Result<ownership_contract::PageResponse<u64>, Error> {
    let page = ownership_contract::PageRequest { after, limit: None };
    asked(ctx, ownership_contract::ask::Members { group, page }).await
}

pub async fn devices(
    ctx: &Ctx,
    account: u64,
    after: Option<Vec<u8>>,
) -> Result<identity_contract::PageResponse<identity_contract::Device>, Error> {
    let page = identity_contract::PageRequest { after, limit: None };
    asked(ctx, identity_contract::ask::Devices { account, page }).await
}

pub async fn file(ctx: &Ctx, path: &str) -> Result<Option<Vec<u8>>, Error> {
    let mut bytes = Vec::new();
    loop {
        let read = files::Query::Read {
            path: path.to_owned(),
            at: None,
            offset: bytes.len() as u64,
            len: files::CHUNK_SIZE,
        };
        let answer = match queried(ctx, files::PROGRAM, abi::encode(&read)).await {
            Ok(answer) => answer,
            Err(error) if is_not_found(&error) => return Ok(None),
            Err(error) => return Err(error),
        };
        let files::Reply::Contents(contents) = decoded(&answer)? else {
            return Err(program::wrong_state(
                "files answered Read with another reply",
            ));
        };
        bytes.extend(contents.bytes);
        if contents.eof {
            return Ok(Some(bytes));
        }
    }
}

async fn secrets(ctx: &Ctx, ask: SecretAsk) -> Result<Vec<u8>, Error> {
    ctx.call_raw(SECRETS, abi::encode(&ask)).await
}

pub async fn made(ctx: &Ctx, name: &str, len: u8) -> Result<[u8; 32], Error> {
    let ask = SecretAsk::Make {
        name: name.to_owned(),
        len,
    };
    let made: Vec<u8> = decoded(&secrets(ctx, ask).await?)?;
    made.try_into()
        .map_err(|_| program::wrong_state(format!("the secret {name} is not 32 bytes")))
}

pub async fn secret(ctx: &Ctx, name: &str) -> Result<Option<Vec<u8>>, Error> {
    let ask = SecretAsk::Get {
        name: name.to_owned(),
    };
    decoded(&secrets(ctx, ask).await?)
}

pub async fn sealed(ctx: &Ctx, to: Vec<u8>, plain: Vec<u8>) -> Result<Vec<u8>, Error> {
    decoded(&secrets(ctx, SecretAsk::Seal { to, plain }).await?)
}

pub async fn workdir_read(ctx: &Ctx, path: &str) -> Result<Option<Vec<u8>>, Error> {
    let ask = WorkdirAsk::Read {
        path: path.to_owned(),
    };
    match ctx.call_raw(WORKDIR, abi::encode(&ask)).await {
        Ok(answer) => Ok(Some(decoded::<abi::role::halo::Contents>(&answer)?.bytes)),
        Err(error) if is_not_found(&error) => Ok(None),
        Err(error) => Err(error),
    }
}

pub async fn workdir_write(ctx: &Ctx, path: &str, bytes: Vec<u8>) -> Result<(), Error> {
    let ask = WorkdirAsk::Write {
        path: path.to_owned(),
        bytes,
    };
    ctx.call_raw(WORKDIR, abi::encode(&ask)).await.map(drop)
}

pub async fn resident(ctx: &Ctx, resident: Resident) -> Result<Residing, Error> {
    let ask = ProcessAsk::Resident(resident);
    decoded(&ctx.call_raw(PROCESS, abi::encode(&ask)).await?)
}

pub async fn retire(ctx: &Ctx, name: &str) -> Result<(), Error> {
    let ask = ProcessAsk::Retire {
        name: name.to_owned(),
    };
    let answer = ctx.call_raw(PROCESS, abi::encode(&ask)).await?;
    decoded::<Option<Stopped>>(&answer).map(|_| ())
}

async fn snapshot_of(ctx: &Ctx, path: &str) -> Result<Option<BlobId>, Error> {
    let read = files::Query::Read {
        path: path.to_owned(),
        at: None,
        offset: 0,
        len: 0,
    };
    match queried(ctx, files::PROGRAM, abi::encode(&read)).await {
        Ok(answer) => match decoded(&answer)? {
            files::Reply::Contents(contents) => Ok(Some(contents.snapshot)),
            _ => Err(program::wrong_state(
                "files answered Read with another reply",
            )),
        },
        Err(error) if is_not_found(&error) => Ok(None),
        Err(error) => Err(error),
    }
}

pub async fn put_file(ctx: &Ctx, path: &str, bytes: Vec<u8>) -> Result<(), Error> {
    let size = bytes.len() as u64;
    let pieces: Vec<(String, Vec<u8>)> = bytes
        .chunks(files::CHUNK_SIZE as usize)
        .map(|piece| (files::CHUNK.to_owned(), piece.to_vec()))
        .collect();
    let asked = abi::encode(&BlobsAsk { blobs: pieces });
    let chunks: Vec<BlobId> = decoded(&ctx.call_raw(BLOBS, asked).await?)?;
    let put = files::Change::Put {
        path: path.to_owned(),
        exec: false,
        meta: Default::default(),
        content: files::Content::Chunks { size, chunks },
    };
    let commit = files::Op::Commit {
        base: snapshot_of(ctx, path).await?,
        message: format!("exit: {path}"),
        changes: vec![put],
    };
    let landed = (files::PROGRAM.to_owned(), abi::encode(&commit));
    ctx.call_raw(LAND, abi::encode(&landed)).await.map(drop)
}
