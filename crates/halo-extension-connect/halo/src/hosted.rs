//! The host calls the door makes: queries at its node's head as the node or a key it keeps, connect's
//! ops landed as its node, randomness, keys, a client's metadata document.
use abi::role::halo::http::{Head, Method, Response};
use abi::role::halo::{
    LAND, LOCK, Lock, LockAsk, PLACEMENT, Placement, QUERY, QUERY_AS, QUERY_AT, QueryAs, QueryAsk,
    QueryAt, SECRETS, SUBMIT, SecretAsk,
};
use borsh::{BorshDeserialize, BorshSerialize};
use identity_role::{PageRequest, Which};
use program::kernel::error_from;
use program::within::Sealed;
use program::{Ctx, Error, unexpected_reply};

pub(crate) fn decoded<T: BorshDeserialize>(bytes: &[u8]) -> Result<T, Error> {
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

pub(crate) async fn connect_from(
    ctx: &Ctx,
    height: u64,
    query: &connect::Query,
) -> Result<connect::Reply, Error> {
    let ask = QueryAt {
        height,
        program: own(ctx),
        query: abi::encode(query),
    };
    decoded(&ctx.call_raw(QUERY_AT, abi::encode(&ask)).await?)
}

pub(crate) async fn land(ctx: &Ctx, op: &connect::Op) -> Result<Vec<u8>, Error> {
    let asked = (own(ctx), abi::encode(op));
    ctx.call_raw(LAND, abi::encode(&asked)).await
}

pub(crate) async fn submit(ctx: &Ctx, op: &connect::Op) -> Result<(), Error> {
    let asked = (own(ctx), abi::encode(op));
    ctx.call_raw(SUBMIT, abi::encode(&asked)).await.map(drop)
}

/// The lock under which one run at a time has connect take a request.
const REQUESTS: &[u8] = b"requests";

pub(crate) async fn lock(ctx: &Ctx) -> Result<Lock, Error> {
    let name = REQUESTS.to_vec();
    decoded(
        &ctx.call_raw(LOCK, abi::encode(&LockAsk::Take { name }))
            .await?,
    )
}

pub(crate) async fn unlock(ctx: &Ctx) -> Result<(), Error> {
    let name = REQUESTS.to_vec();
    let release = abi::encode(&LockAsk::Release { name });
    ctx.call_raw(LOCK, release).await.map(drop)
}

pub(crate) async fn random(ctx: &Ctx) -> Result<String, Error> {
    let ask = SecretAsk::Random { len: 32 };
    let bytes: Vec<u8> = decoded(&ctx.call_raw(SECRETS, abi::encode(&ask)).await?)?;
    Ok(abi::hex(&bytes))
}

pub(crate) async fn number_any_json_reader_holds(ctx: &Ctx) -> Result<u64, Error> {
    let ask = SecretAsk::Random { len: 4 };
    let bytes: Vec<u8> = decoded(&ctx.call_raw(SECRETS, abi::encode(&ask)).await?)?;
    Ok(bytes
        .iter()
        .fold(0, |number, byte| number << 8 | u64::from(*byte)))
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
    let asked = identity_role::Query::ReadsAs { key };
    match read(ctx, &identity, &asked).await? {
        identity_role::Reply::Number(number) => Ok(number),
        other => Err(unexpected_reply(&identity, "ReadsAs", &other)),
    }
}

/// What `output`, the answer to `op`, says in the words of the program whose tools work on a computer;
/// none where `program` is another one.
pub(crate) async fn said_by_a_computer(
    ctx: &Ctx,
    program: &str,
    op: &[u8],
    output: &[u8],
) -> Option<serde_json::Value> {
    let workspace = ctx.env().role(workspace_trait::NAME).ok()?.clone();
    if workspace != program {
        return None;
    }
    let query = workspace_trait::Query::Said {
        op: op.to_vec(),
        output: output.to_vec(),
    };
    let query = Sealed::of::<workspace_trait::Op>(&query).bytes();
    let answer = asked(ctx, &workspace, query).await.ok()?;
    let workspace_trait::Reply::Said(said) = decoded(&answer).ok()? else {
        return None;
    };
    serde_json::from_str(&said?).ok()
}

pub(crate) async fn node(ctx: &Ctx) -> Result<Vec<u8>, Error> {
    let placed: Placement = decoded(&ctx.call_raw(PLACEMENT, Vec::new()).await?)?;
    Ok(placed.node)
}

pub(crate) async fn owner(ctx: &Ctx, node: &[u8]) -> Result<Option<u64>, Error> {
    let listed = halo_role::placed_listed(ctx, node).await?;
    Ok(listed.and_then(|computer| computer.owner))
}

pub(crate) async fn named(ctx: &Ctx, user: u64, name: &str) -> Result<Vec<u64>, Error> {
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    let mut page = PageRequest::default();
    let mut named = Vec::new();
    loop {
        let asked = identity_role::Query::Find {
            which: Which::ManagedBy(user),
            page: page.clone(),
        };
        let accounts = match read(ctx, &identity, &asked).await? {
            identity_role::Reply::Listed(listed) => listed.accounts,
            other => return Err(unexpected_reply(&identity, "Find", &other)),
        };
        let read = accounts.items.iter().filter_map(|account| account.read());
        let ours = read.filter(|account| connect::runs_named(account, &own(ctx), name));
        named.extend(ours.map(|account| account.number));
        if accounts.next.is_none() {
            return Ok(named);
        }
        page.after = accounts.next;
    }
}

pub(crate) async fn fetched(ctx: &Ctx, url: &str) -> Result<Response, Error> {
    let head = Head {
        method: Method::Get,
        target: url.to_owned(),
        headers: vec![("accept".to_owned(), "application/json".to_owned())],
    };
    ctx.http(&head, &[]).await
}
