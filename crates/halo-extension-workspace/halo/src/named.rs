//! An answer that names blobs the call put for it: they are put in one bundle, and the call lets that
//! bundle go once a block holds its answer, whatever became of it, since whoever hears the answer
//! holds what it wants of them. A bundle nothing waits for is let go beside what the call does next.
use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll};

use abi::BlobId;
use abi::role::halo::{BLOBS_PUT, BlobsAsk, BlobsPut, LAND, QUERY, QueryAsk};
use blob::contract::{Op as Blobs, Released};
use program::{Ctx, Error};

use crate::answer::{Answering, Refused, Whole};
use crate::hosted;

pub(crate) struct Named {
    pub(crate) whole: Whole,
    pub(crate) bundle: Bundle,
}

pub(crate) struct Bundle {
    pub(crate) number: u64,
    pub(crate) kind: String,
}

pub(crate) async fn put(
    ctx: &Ctx,
    kind: &'static str,
    bodies: Vec<Vec<u8>>,
) -> Result<(Bundle, Vec<BlobId>), Refused> {
    let blobs = bodies.into_iter().map(|body| (kind.to_owned(), body));
    let ask = BlobsAsk {
        blobs: blobs.collect(),
    };
    let wanted = ask.blobs.len();
    let put: BlobsPut = hosted::awaited(ctx, BLOBS_PUT, abi::encode(&ask), "blobs answer").await?;
    let Some(number) = put.bundle else {
        let why = format!("the node put the {kind} in no bundle");
        return Err(Refused::new(500, why));
    };
    let bundle = Bundle {
        number,
        kind: kind.to_owned(),
    };
    if put.blobs.len() != wanted {
        let_go(ctx, bundle).await.map_err(Refused::of)?;
        let named = put.blobs.len();
        let why = format!("the node put {wanted} blobs of kind {kind} and named {named}");
        return Err(Refused::new(500, why));
    }
    Ok((bundle, put.blobs))
}

async fn let_go(ctx: &Ctx, bundle: Bundle) -> Result<(), Error> {
    let blobs = blobs_program(ctx).await?;
    let mut from = Some(bundle.number);
    while let Some(at) = from {
        let release = Blobs::Release {
            from: at,
            to: bundle.number + 1,
            kind: bundle.kind.clone(),
        };
        let asked = (blobs.clone(), abi::encode(&release));
        let answer = ctx.call_raw(LAND, abi::encode(&asked)).await?;
        let released: Released = abi::decode(&answer).map_err(program::kernel::error_from)?;
        from = released.next;
    }
    Ok(())
}

pub(crate) async fn blobs_program(ctx: &Ctx) -> Result<String, Error> {
    let roles = QueryAsk {
        program: programs_contract::PROGRAM.to_owned(),
        query: abi::encode(&programs_contract::Query::Roles),
    };
    let answer = ctx.call_raw(QUERY, abi::encode(&roles)).await?;
    let programs_contract::Reply::Roles(roles) =
        abi::decode(&answer).map_err(program::kernel::error_from)?
    else {
        return Err(program::invalid(
            "programs answered Roles with another reply",
        ));
    };
    let blobs = roles
        .bound(abi::role::BLOBS)
        .map_err(program::kernel::error_from)?;
    Ok(blobs.to_owned())
}

type Going<'a> = Pin<Box<dyn Future<Output = Result<(), Error>> + 'a>>;

/// The bundles a call lets go while it goes on, and what became of each.
pub(crate) struct LettingGo<'a> {
    ctx: &'a Ctx,
    going: Vec<Going<'a>>,
    gone: Vec<Result<(), Error>>,
}

impl<'a> LettingGo<'a> {
    pub(crate) fn none_yet(ctx: &'a Ctx) -> LettingGo<'a> {
        LettingGo {
            ctx,
            going: Vec::new(),
            gone: Vec::new(),
        }
    }

    pub(crate) fn takes(&mut self, bundle: Bundle) {
        self.going.push(Box::pin(let_go(self.ctx, bundle)));
    }

    pub(crate) fn go_on(&mut self, context: &mut Context<'_>) {
        self.going
            .retain_mut(|going| match going.as_mut().poll(context) {
                Poll::Ready(gone) => {
                    self.gone.push(gone);
                    false
                }
                Poll::Pending => true,
            });
    }

    pub(crate) async fn over(self) -> Result<(), Error> {
        let last = program::all(self.going).await;
        self.gone.into_iter().chain(last).collect()
    }
}

pub(crate) async fn answered(
    ctx: &Ctx,
    answering: Answering,
    named: Result<Named, Refused>,
) -> Result<(), Error> {
    match named {
        Ok(Named { whole, bundle }) => {
            let answered = answering.landed(ctx, &whole).await;
            let released = let_go(ctx, bundle).await;
            answered.and(released)
        }
        Err(refused) => answering.whole(ctx, &Whole::refused(&refused)).await,
    }
}
