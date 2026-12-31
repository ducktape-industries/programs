//! `Taken`: ends its putter's custody of each blob it lists that a program holds, so much of the list a
//! run, so that no list holds up a block: the first as the op lands, and the rest in runs blobs books for
//! itself, whether or not whoever sent the op is still there.
use std::collections::BTreeSet;
use std::collections::btree_map::{BTreeMap, Entry};

use ::program::schema::Table;
use ::program::{Error, ExecCtx, QueryCtx, Range};
use abi::stowed::HeldAs;
use abi::{AccountNumber, BlobId};
use blob::contract::{Bundle, NEXT, index_key};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use store::{Item, Map};

use crate::rules::{CLAIMS_INDEXED, bundle, claim_key, claim_prefix, held_key, numbered, unname};
use crate::upgrade::CARRY_ON;

/// A blob costs a run for each bundle of its putter's that names it, so a run counts those claims and not
/// the blobs: one in more bundles than this goes on in the next run.
pub(crate) const CLAIMS_A_RUN: usize = 16;
/// A run writes each bundle it takes blobs out of again, whole and once, so past this many entries it
/// takes up no other.
pub(crate) const ENTRIES_A_RUN: usize = 4096;

const LISTS: Map<u64, Listed> = Map::new("taken/");
/// The lists still to end, by number: from the first up to but not including the second.
const LEFT: Item<(u64, u64)> = Item::new("taken-left");
const ASKED: Item<BlobId> = Item::new("taken-asked");

pub(crate) const TABLES: &[Table] = &[LISTS.table(), LEFT.table(), ASKED.table()];

/// At most as many blobs as a run ends claims, whose custody their putter ends in every bundle numbered
/// below `before`, the next one as the op landed: what it put since is another upload.
#[derive(BorshSerialize, BorshDeserialize, BorshSchema)]
struct Listed {
    putter: AccountNumber,
    before: u64,
    blobs: Vec<BlobId>,
}

pub(crate) fn taken(ctx: &ExecCtx, blobs: Vec<BlobId>) -> Result<(), Error> {
    let putter = ctx.sender_account()?;
    let before = ctx.record(NEXT)?.unwrap_or(0);
    let blobs: Vec<BlobId> = BTreeSet::from_iter(blobs).into_iter().collect();
    let mut lists: Vec<Listed> = (blobs.chunks(CLAIMS_A_RUN))
        .map(|blobs| Listed {
            putter,
            before,
            blobs: blobs.to_vec(),
        })
        .collect();
    let mut ended = 0;
    let runs_come_later = ctx.env().role(abi::role::SCHEDULER).is_ok();
    if !runs_come_later {
        for listed in &mut lists {
            while !listed.blobs.is_empty() {
                ended += end_some(ctx, listed)?;
            }
        }
    } else if CLAIMS_INDEXED.whole(ctx)?
        && let Some(first) = lists.first_mut()
    {
        ended = end_some(ctx, first)?;
    }
    lists.retain(|listed| !listed.blobs.is_empty());
    if !lists.is_empty() {
        let (first, mut past) = LEFT.get(ctx)?.unwrap_or_default();
        for listed in &lists {
            LISTS.put(ctx, &past, listed);
            past += 1;
        }
        go_on(ctx, first, past);
    }
    ctx.set_return_data(abi::encode(&ended));
    Ok(())
}

fn go_on(ctx: &ExecCtx, first: u64, past: u64) {
    if first == past {
        LEFT.remove(ctx);
        return;
    }
    LEFT.put(ctx, &(first, past));
    scheduler_role::again_in_turn(ctx, &CARRY_ON);
}

pub(crate) fn carry_on(ctx: &ExecCtx) -> Result<(), Error> {
    let Some((mut first, past)) = LEFT.get(ctx)? else {
        return Ok(());
    };
    let mut left = LISTS.get(ctx, &first)?;
    if let Some(listed) = &mut left {
        end_some(ctx, listed)?;
    }
    match left.filter(|listed| !listed.blobs.is_empty()) {
        Some(listed) => LISTS.put(ctx, &first, &listed),
        None => {
            LISTS.remove(ctx, &first);
            first += 1;
        }
    }
    go_on(ctx, first, past);
    Ok(())
}

/// Ends as many of the list's claims as one run may, takes each blob it is through with off the list, and
/// says how many of those a program holds.
fn end_some(ctx: &ExecCtx, listed: &mut Listed) -> Result<u64, Error> {
    let mut ended = 0;
    let mut run = Run::default();
    while let Some(blob) = listed.blobs.last().copied() {
        let claims = claimed(ctx, listed, &blob);
        if !claims.is_empty() && a_program_holds(ctx, blob) {
            ctx.blob_release(blob);
            let through = run.end(ctx, listed.putter, blob, claims)?;
            if !through {
                break;
            }
            ended += 1;
        }
        listed.blobs.pop();
    }
    run.write(ctx)?;
    Ok(ended)
}

/// The oldest bundles of the list's putter that claim the blob, one more than a run ends.
fn claimed(ctx: &QueryCtx, listed: &Listed, blob: &BlobId) -> Vec<u64> {
    let from = claim_prefix(listed.putter, blob);
    let to = claim_key(listed.putter, blob, listed.before);
    let claims = Range::new(from.clone(), Some(to)).limit(CLAIMS_A_RUN as u64 + 1);
    (ctx.scan(claims).iter())
        .filter_map(|claim| numbered(&claim.key, &from))
        .collect()
}

/// Whether a program holds the blob, so that it stays readable whatever uploads end. A node asks `Held`
/// here for one that no program holds, and `Held` tells nothing of the blob that is asked about.
fn a_program_holds(ctx: &ExecCtx, blob: BlobId) -> bool {
    ASKED.put(ctx, &blob);
    let is_readable = ctx.blob_stat(blob).is_some();
    ASKED.remove(ctx);
    let stowed = ctx.blob_stowed(blob).and_then(|stowed| stowed.read());
    let left_to_uploads = stowed.is_some_and(|stowed| stowed.holding == HeldAs::Uploaded);
    is_readable && !left_to_uploads
}

pub(crate) fn is_asked_about(ctx: &QueryCtx, blob: &BlobId) -> Result<bool, Error> {
    Ok(ASKED.get(ctx)?.as_ref() == Some(blob))
}

#[derive(Default)]
struct Run {
    claims: usize,
    entries: usize,
    bundles: BTreeMap<u64, Cut>,
}

struct Cut {
    put: Bundle,
    blobs: BTreeSet<BlobId>,
}

impl Run {
    /// Ends the claims of these bundles on a blob, oldest first, and says whether it had room for all.
    fn end(
        &mut self,
        ctx: &ExecCtx,
        putter: AccountNumber,
        blob: BlobId,
        claims: Vec<u64>,
    ) -> Result<bool, Error> {
        for n in claims {
            if self.claims == CLAIMS_A_RUN {
                return Ok(false);
            }
            let cut = match self.bundles.entry(n) {
                Entry::Occupied(cut) => Some(cut.into_mut()),
                Entry::Vacant(_) if self.entries >= ENTRIES_A_RUN => return Ok(false),
                Entry::Vacant(room) => bundle(ctx, n)?.map(|put| {
                    self.entries += put.blobs.len();
                    let blobs = BTreeSet::new();
                    room.insert(Cut { put, blobs })
                }),
            };
            for key in [
                index_key(&blob, n),
                held_key(&blob, n),
                claim_key(putter, &blob, n),
            ] {
                ctx.delete(key);
            }
            if let Some(cut) = cut {
                cut.blobs.insert(blob);
            }
            self.claims += 1;
        }
        Ok(true)
    }

    fn write(self, ctx: &ExecCtx) -> Result<(), Error> {
        for (n, cut) in self.bundles {
            unname(ctx, n, cut.put, |entry| cut.blobs.contains(&entry.id))?;
        }
        Ok(())
    }
}
