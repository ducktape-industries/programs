//! Follow the founding introduction. The peer's public node supplies a proof, never a trusted relay:
//! its Halos row opens the link, and its Meeting row names the coordinators its halos meet at.
use abi::prove::{Asked, Found, Prove, Proved};
use abi::role::halo::{FOLLOW, FollowAsk, HTTP, http};
use crosspond::placed;
use crosspond_contract::{
    Attempt, Discovery, Header, Introduction, LinkId, Op, PROGRAM, StateProof, halos_key,
    meeting_key,
};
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

pub(crate) fn request(origin: &str, key: Vec<u8>, before: Option<u64>) -> (http::Head, Vec<u8>) {
    let head = http::Head {
        method: http::Method::Post,
        target: format!("{}/v1/prove", origin.trim_end_matches('/')),
        headers: vec![("content-type".into(), "application/octet-stream".into())],
    };
    let prove = Prove {
        program: PROGRAM.to_owned(),
        rows: vec![Asked {
            key,
            value: None,
            before,
        }],
    };
    (head, abi::encode(&prove))
}

enum Row {
    Earlier(u64),
    Written {
        header: Box<Header>,
        value: Vec<u8>,
        proof: StateProof,
    },
    Absent,
}

fn row(key: &[u8], before: Option<u64>, response: http::Response) -> Result<Row, Error> {
    if response.status != 200 {
        return Err(wrong_state(format!(
            "the public node refused the proof: HTTP {}",
            response.status
        )));
    }
    let Proved { header, rows } = abi::decode(&response.body).map_err(error_from)?;
    let [row] = rows.as_slice() else {
        return Err(invalid("the proof must answer just the row asked"));
    };
    if row.key != key {
        return Err(invalid("the proof names another row than the one asked"));
    }
    match &row.found {
        Found::Written { value, proof } => Ok(Row::Written {
            header: Box::new(header),
            value: value.clone(),
            proof: proof.clone(),
        }),
        Found::Before(end) => {
            if before.is_some_and(|bound| *end >= bound) {
                return Err(invalid("the proof did not advance its cursor"));
            }
            Ok(Row::Earlier(*end))
        }
        Found::Absent => Ok(Row::Absent),
        Found::Unheld => Err(wrong_state("the public node does not hold the proof")),
    }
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
    match row(&halos_key(), before, response)? {
        Row::Written {
            header,
            value,
            proof,
        } => Ok(Page::Proven(Box::new(Op::Discovered {
            attempt,
            header: *header,
            halos: abi::decode(&value).map_err(error_from)?,
            proof,
        }))),
        Row::Earlier(end) => Ok(Page::Earlier(end)),
        Row::Absent => Err(wrong_state("the other network lists no Halos")),
    }
}

pub(crate) enum Met {
    Earlier(u64),
    Proven(Box<Op>),
    Unkept,
}

pub(crate) fn met(
    link: LinkId,
    before: Option<u64>,
    response: http::Response,
) -> Result<Met, Error> {
    match row(&meeting_key(), before, response)? {
        Row::Written {
            header,
            value,
            proof,
        } => {
            let meeting = abi::decode(&value).map_err(error_from)?;
            let height = placed::proven_height(&header)?;
            let op = Op::Meets {
                link,
                height,
                header: Some(*header),
                meeting,
                proof,
            };
            Ok(Met::Proven(Box::new(op)))
        }
        Row::Earlier(end) => Ok(Met::Earlier(end)),
        Row::Absent => Ok(Met::Unkept),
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
        Ok(link) => meet_offered(ctx, &invitation.origin, link).await,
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

async fn discover(ctx: &Ctx, origin: &str, attempt: Attempt) -> Result<LinkId, Error> {
    let mut before = None;
    loop {
        let ask = request(origin, halos_key(), before);
        let response = ctx.call_raw(HTTP, abi::encode(&ask)).await?;
        match page(attempt, before, abi::decode(&response).map_err(error_from)?)? {
            Page::Earlier(end) => before = Some(end),
            Page::Proven(op) => {
                return abi::decode(&hosted::landed(ctx, &op).await?).map_err(error_from);
            }
        }
    }
}

async fn meet_offered(ctx: &Ctx, origin: &str, link: LinkId) -> Result<(), Error> {
    let mut before = None;
    loop {
        let ask = request(origin, meeting_key(), before);
        let response = ctx.call_raw(HTTP, abi::encode(&ask)).await?;
        match met(link, before, abi::decode(&response).map_err(error_from)?)? {
            Met::Earlier(end) => before = Some(end),
            Met::Proven(op) => return hosted::land(ctx, &op).await,
            Met::Unkept => return Ok(()),
        }
    }
}
