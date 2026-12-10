//! A request's secrets: each taken from secrets' vault for this node and put in its header, or the
//! request left assigned while its ask waits on chain, and its asks closed once it ends.
use abi::role::halo::http::Head;
use egress_contract::{Endpoint, Request, RequestRow, destination};
use program::{Ctx, Error};
use secrets::AccountNumber;
use secrets::lane::{Asked, Taken, take};

pub(crate) const ASKS_FOLLOWED: u32 = 2;

pub(crate) type Secret = (AccountNumber, String);

pub(crate) enum Injected {
    Ready(Head),
    Waiting,
    Failed(String),
}

fn run_of(program: &str, id: u64) -> Option<String> {
    ducklink::path(program, &["request", &id.to_string()])
}

pub(crate) fn request_of(program: &str, at: &str) -> Option<u64> {
    let requests = ducklink::path(program, &["request"])?;
    ducklink::number(at.strip_prefix(&requests)?.strip_prefix('/')?)
}

pub(crate) fn secrets_of(ctx: &Ctx, id: u64) -> Result<Vec<Secret>, Error> {
    let named = egress::placed_injects(ctx, id)?.into_iter();
    Ok(named
        .filter_map(|inject| secrets::secret_of(&inject.secret))
        .collect())
}

pub(crate) async fn injected(
    ctx: &Ctx,
    row: &RequestRow,
    mut head: Head,
    endpoint: Option<&Endpoint>,
) -> Result<Injected, Error> {
    let injects = egress::placed_injects(ctx, row.id)?;
    if injects.is_empty() {
        return Ok(Injected::Ready(head));
    }
    let Request::Http {
        service,
        head: sent,
        ..
    } = &row.request
    else {
        return Ok(Injected::Failed(
            "only an HTTP request takes secrets".into(),
        ));
    };
    let Some((dest, pin)) = destination(service, &sent.target, endpoint) else {
        return Ok(Injected::Failed(format!(
            "{} names no destination a secret may be allowed for",
            sent.target
        )));
    };
    let Some(account) = egress::placed_sender(ctx, row.id)? else {
        return Ok(Injected::Failed(
            "a secret is injected for the account a request is sent as, and this one has none"
                .into(),
        ));
    };
    let Some(at) = run_of(&ctx.env().program, row.id) else {
        return Ok(Injected::Failed(format!(
            "request {} has no chain path",
            row.id
        )));
    };
    let mut waiting = false;
    for inject in injects {
        let Some((owner, name)) = secrets::secret_of(&inject.secret) else {
            return Ok(Injected::Failed(format!(
                "{} is not a secret's chain path",
                inject.secret
            )));
        };
        let asked = Asked {
            owner,
            name,
            at: at.clone(),
            account,
            dest: dest.clone(),
            pin,
            height: ctx.env().height,
        };
        match take(ctx, &row.node, asked).await? {
            Taken::Value(value) => match String::from_utf8(value) {
                Ok(value) => head.headers.push((inject.header, value)),
                Err(_) => {
                    return Ok(Injected::Failed(format!(
                        "{} is not text, so it cannot go in a header",
                        inject.secret
                    )));
                }
            },
            Taken::Waiting => waiting = true,
            Taken::Refused(why) => return Ok(Injected::Failed(why)),
        }
    }
    match waiting {
        true => Ok(Injected::Waiting),
        false => Ok(Injected::Ready(head)),
    }
}

pub(crate) async fn closed(ctx: &Ctx, row: &RequestRow, secrets: &[Secret]) -> Result<(), Error> {
    match (secrets.is_empty(), run_of(&ctx.env().program, row.id)) {
        (false, Some(at)) => secrets::lane::close(ctx, &row.node, &at, secrets).await,
        _ => Ok(()),
    }
}
