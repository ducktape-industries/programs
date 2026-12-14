//! Follow the founding introduction. The peer's public node supplies a proof, never a trusted relay.
use abi::prove::{Asked, Found, Prove, Proved};
use abi::role::halo::{FOLLOW, FollowAsk, HTTP, http};
use crosspond::placed;
use crosspond_contract::{Attempt, Discovery, Introduction, Op, PROGRAM, halos_key};
use program::{Ctx, Error, invalid, kernel::error_from, wrong_state};

use crate::hosted;

pub(crate) async fn follow(ctx: &Ctx) -> Result<(), Error> {
    let ask = FollowAsk {
        id: 0,
        program: hosted::crosspond(ctx)?,
        prefixes: vec![placed::introduction_key()],
    };
    ctx.call_raw(FOLLOW, abi::encode(&ask)).await.map(drop)
}

pub(crate) fn request(origin: &str, before: Option<u64>) -> (http::Head, Vec<u8>) {
    let head = http::Head {
        method: http::Method::Post,
        target: format!("{}/v1/prove", origin.trim_end_matches('/')),
        headers: vec![("content-type".into(), "application/octet-stream".into())],
    };
    let prove = Prove {
        program: PROGRAM.to_owned(),
        rows: vec![Asked {
            key: halos_key(),
            value: None,
            before,
        }],
    };
    (head, abi::encode(&prove))
}

pub(crate) enum Page {
    Earlier(u64),
    Proven(Box<Op>),
}

pub(crate) fn page(
    attempt: Attempt,
    before: Option<u64>,
    response: http::Response,
) -> Result<Page, Error> {
    if response.status != 200 {
        return Err(wrong_state(format!(
            "the public node refused the relay proof: HTTP {}",
            response.status
        )));
    }
    let Proved { header, rows } = abi::decode(&response.body).map_err(error_from)?;
    let [row] = rows.as_slice() else {
        return Err(invalid("the relay proof must answer just the Halos row"));
    };
    if row.key != halos_key() {
        return Err(invalid("the proof names another row than Halos"));
    }
    match &row.found {
        Found::Written { value, proof } => Ok(Page::Proven(Box::new(Op::Discovered {
            attempt,
            header,
            halos: abi::decode(value).map_err(error_from)?,
            proof: proof.clone(),
        }))),
        Found::Before(end) => {
            if before.is_some_and(|bound| *end >= bound) {
                return Err(invalid("the relay proof did not advance its cursor"));
            }
            Ok(Page::Earlier(*end))
        }
        Found::Absent => Err(wrong_state("the other network lists no Halos")),
        Found::Unheld => Err(wrong_state("the public node does not hold the Halos proof")),
    }
}

pub(crate) async fn requested(ctx: &Ctx) -> Result<(), Error> {
    let program = hosted::crosspond(ctx)?;
    let Some(Introduction {
        invitation,
        discovery: Discovery::Requested(attempt),
        ..
    }) = placed::introduction(ctx, &program)?
    else {
        return Ok(());
    };
    match discover(ctx, &invitation.origin, attempt).await {
        Ok(()) => Ok(()),
        Err(error) => {
            hosted::land(
                ctx,
                &Op::DiscoveryFailed {
                    attempt,
                    why: error.message,
                },
            )
            .await
        }
    }
}

async fn discover(ctx: &Ctx, origin: &str, attempt: Attempt) -> Result<(), Error> {
    let mut before = None;
    loop {
        let ask = request(origin, before);
        let response = ctx.call_raw(HTTP, abi::encode(&ask)).await?;
        match page(attempt, before, abi::decode(&response).map_err(error_from)?)? {
            Page::Earlier(end) => before = Some(end),
            Page::Proven(op) => return hosted::land(ctx, &op).await,
        }
    }
}
