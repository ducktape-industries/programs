//! What an older sender kept, read once and kept anew as it is now: marks from before an alert could
//! wait, and a batch whose body lay in a bundle of the node's.
use abi::role::halo::{BLOBS_READ, BlobsRead};
use abi::{Blob, BlobId};
use blob::contract::{Op as Blobs, Released};
use borsh::{BorshDeserialize, BorshSerialize};
use program::{Ctx, Error, ProgramId, kernel::error_from, wrong_state};
use push_contract::Signed;

use super::{Built, PLACE, Place, handed};
use crate::devices::Retired;
use crate::halo::hosted::{asked, decode, forget, keep, kept, land};
use crate::halo::mark::Mark;

const BODY: &str = "push-batch";

/// The record an account was handed its notices of, the order of the device it was, and through which
/// change.
type Handed = (ProgramId, u64, u64);

/// A place whose batch is in the shape of `Carried`, its marks in the shape of `Handed` or as they are
/// now.
#[derive(BorshSerialize, BorshDeserialize)]
pub(super) struct Stood<M> {
    pub(super) record: ProgramId,
    pub(super) through: u64,
    pub(super) enrolled: u64,
    pub(super) batches: u64,
    pub(super) unanswered: Option<Carried>,
    pub(super) marks: Vec<(u64, M)>,
}

#[derive(BorshSerialize, BorshDeserialize)]
pub(super) struct Carried {
    pub(super) signed: Signed,
    pub(super) body: BlobId,
    pub(super) bundle: u64,
    pub(super) wakes: Vec<Retired>,
}

fn mark_of((record, _, through): Handed) -> Mark {
    Mark {
        through,
        ..Mark::new(&record)
    }
}

fn marked(account: u64) -> String {
    format!("marked.{account}")
}

async fn as_now(ctx: &Ctx, kept: &[u8]) -> Result<Stood<Mark>, Error> {
    if let Ok(stood) = decode(kept) {
        return Ok(stood);
    }
    let stood: Stood<Handed> = decode(kept)?;
    let mut marks = Vec::new();
    for (account, older) in stood.marks {
        forget(ctx, &marked(account)).await?;
        marks.push((account, mark_of(older)));
    }
    Ok(Stood {
        record: stood.record,
        through: stood.through,
        enrolled: stood.enrolled,
        batches: stood.batches,
        unanswered: stood.unanswered,
        marks,
    })
}

pub(super) async fn place(ctx: &Ctx, kept: &[u8]) -> Result<Place, Error> {
    let stood = as_now(ctx, kept).await?;
    let mut place = Place {
        record: stood.record,
        through: stood.through,
        enrolled: stood.enrolled,
        batches: stood.batches,
        unanswered: None,
        marks: stood.marks,
    };
    let Some(carried) = stood.unanswered else {
        return Ok(place);
    };
    let body = read(ctx, carried.body).await?;
    place.unanswered = body.map(|body| Built {
        signed: carried.signed,
        body,
        wakes: carried.wakes,
    });
    keep(ctx, PLACE, &place).await?;
    release(ctx, carried.bundle).await?;
    Ok(place)
}

async fn read(ctx: &Ctx, body: BlobId) -> Result<Option<Vec<u8>>, Error> {
    let ask = BlobsRead { ids: vec![body] };
    let read: Vec<Option<Blob>> = decode(&ctx.call_raw(BLOBS_READ, abi::encode(&ask)).await?)?;
    Ok(read.into_iter().flatten().next().map(|blob| blob.body))
}

async fn release(ctx: &Ctx, bundle: u64) -> Result<(), Error> {
    let programs_contract::Reply::Roles(roles) = asked(
        ctx,
        programs_contract::PROGRAM,
        &programs_contract::Query::Roles,
    )
    .await?
    else {
        return Err(wrong_state("programs answered Roles with another reply"));
    };
    let blobs = roles.bound(abi::role::BLOBS).map_err(error_from)?;
    let mut from = Some(bundle);
    while let Some(at) = from {
        let op = Blobs::Release {
            from: at,
            to: bundle + 1,
            kind: BODY.to_owned(),
        };
        let released: Released = decode(&land(ctx, blobs, abi::encode(&op)).await?)?;
        from = released.next;
    }
    Ok(())
}

pub(super) async fn mark(ctx: &Ctx, account: u64) -> Result<Option<Mark>, Error> {
    let Some(older) = kept::<Handed>(ctx, &marked(account)).await? else {
        return Ok(None);
    };
    let mark = mark_of(older);
    keep(ctx, &handed(account), &mark).await?;
    forget(ctx, &marked(account)).await?;
    Ok(Some(mark))
}
