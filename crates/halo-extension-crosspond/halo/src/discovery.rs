//! Follow the founding introduction. The peer's public node supplies a proof, never a trusted relay:
//! its Halos row opens the link, and its Meeting row names the coordinators its halos meet at.
use abi::prove::{Asked, Found, Prove, Proved};
use abi::role::halo::{FOLLOW, FollowAsk, HTTP, http};
use crosspond::placed;
use crosspond_contract::{
    Attempt, Discovery, Header, Introduction, LinkId, Op, PROGRAM, StateProof, halos_key,
    meeting_key,
};
use program::{Ctx, Error, kernel::error_from, wrong_state};

use crate::hosted;
use crate::relay::{Walked, walk};

pub(crate) async fn follow(ctx: &Ctx) -> Result<(), Error> {
    let ask = FollowAsk {
        id: 0,
        program: hosted::crosspond(ctx)?,
        prefixes: vec![placed::introduction_key()],
    };
    ctx.call_raw(FOLLOW, abi::encode(&ask)).await.map(drop)
}

pub(crate) fn request(origin: &str, rows: Vec<Asked>) -> (http::Head, Vec<u8>) {
    let head = http::Head {
        method: http::Method::Post,
        target: format!("{}/v1/prove", origin.trim_end_matches('/')),
        headers: vec![("content-type".into(), "application/octet-stream".into())],
    };
    let prove = Prove {
        program: PROGRAM.to_owned(),
        rows,
    };
    (head, abi::encode(&prove))
}

pub(crate) fn told(response: http::Response) -> Result<Proved, Error> {
    if response.status != 200 {
        return Err(wrong_state(format!(
            "the public node refused the proof: HTTP {}",
            response.status
        )));
    }
    abi::decode(&response.body).map_err(error_from)
}

pub(crate) struct Written {
    pub(crate) header: Header,
    pub(crate) value: Vec<u8>,
    pub(crate) proof: StateProof,
}

async fn written(ctx: &Ctx, origin: &str, key: Vec<u8>) -> Result<Option<Written>, Error> {
    let row = Asked {
        key,
        value: None,
        before: None,
    };
    let page = async |rows| {
        let ask = request(origin, rows);
        let response = ctx.call_raw(HTTP, abi::encode(&ask)).await?;
        let proved = told(abi::decode(&response).map_err(error_from)?)?;
        Ok((proved.header.block.clone(), proved))
    };
    let Walked {
        header, mut found, ..
    } = walk(vec![row], page).await?;
    Ok(match found.pop() {
        Some(Found::Written { value, proof }) => Some(Written {
            header,
            value,
            proof,
        }),
        _ => None,
    })
}

pub(crate) fn discovered(attempt: Attempt, halos: Option<Written>) -> Result<Op, Error> {
    let Some(Written {
        header,
        value,
        proof,
    }) = halos
    else {
        return Err(wrong_state("the other network lists no Halos"));
    };
    Ok(Op::Discovered {
        attempt,
        header,
        halos: abi::decode(&value).map_err(error_from)?,
        proof,
    })
}

pub(crate) fn met(link: LinkId, meeting: Written) -> Result<Op, Error> {
    let Written {
        header,
        value,
        proof,
    } = meeting;
    Ok(Op::Meets {
        link,
        height: placed::proven_height(&header)?,
        header: Some(header),
        meeting: abi::decode(&value).map_err(error_from)?,
        proof,
    })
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
    let halos = written(ctx, origin, halos_key()).await?;
    let op = discovered(attempt, halos)?;
    abi::decode(&hosted::landed(ctx, &op).await?).map_err(error_from)
}

async fn meet_offered(ctx: &Ctx, origin: &str, link: LinkId) -> Result<(), Error> {
    let Some(meeting) = written(ctx, origin, meeting_key()).await? else {
        return Ok(());
    };
    hosted::land(ctx, &met(link, meeting)?).await
}
