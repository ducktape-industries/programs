//! What a sender kept before an alert could wait, read once and kept anew as it is now.
use borsh::BorshDeserialize;
use program::{Ctx, Error, ProgramId};

use super::{Built, Place, handed};
use crate::halo::hosted::{decode, forget, keep, kept};
use crate::halo::mark::Mark;

/// The record an account was handed its notices of, the order of the device it was, and through which
/// change.
type Handed = (ProgramId, u64, u64);

/// A place whose marks are in the shape of `Handed`.
#[derive(BorshDeserialize)]
struct Stood {
    record: ProgramId,
    through: u64,
    enrolled: u64,
    batches: u64,
    unanswered: Option<Built>,
    marks: Vec<(u64, Handed)>,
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

pub(super) async fn place(ctx: &Ctx, kept: &[u8]) -> Result<Place, Error> {
    let stood: Stood = decode(kept)?;
    let mut marks = Vec::new();
    for (account, older) in stood.marks {
        forget(ctx, &marked(account)).await?;
        marks.push((account, mark_of(older)));
    }
    Ok(Place {
        record: stood.record,
        through: stood.through,
        enrolled: stood.enrolled,
        batches: stood.batches,
        unanswered: stood.unanswered,
        marks,
    })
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
