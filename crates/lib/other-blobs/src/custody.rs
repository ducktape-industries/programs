//! What accounts put, each bundle under its number until its putter lets go of the last blob it names.
use abi::BlobId;
use abi::stowed::HeldAs;
use awaits_role::{Ending, Ends as _, Unhindered, WorkEnd};
use blob::contract::{NEXT, bundle_key, bundle_of, index_key, index_prefix, indexed_bundle};
use blobs_role::{Bundle, Custody, Entry, Holding, Released, quorum};
use program::kernel::error_from;
use program::{
    Error, ExecCtx, QueryCtx, Range, already_exists, invalid, not_found, unauthorized, wrong_state,
};

/// The most bundles one Release walks past.
const PAGE: usize = 256;

pub(crate) fn bundle(ctx: &QueryCtx, n: u64) -> Result<Option<Bundle>, Error> {
    ctx.record(bundle_key(n))
}

/// The bundles that name `blob`, the oldest first.
fn naming(ctx: &QueryCtx, blob: &BlobId) -> Result<Vec<(u64, Bundle)>, Error> {
    let mut naming = Vec::new();
    for claim in ctx.scan(Range::prefix(index_prefix(blob))) {
        let Some(n) = indexed_bundle(&claim.key, blob) else {
            continue;
        };
        naming.extend(bundle(ctx, n)?.map(|bundle| (n, bundle)));
    }
    Ok(naming)
}

pub(crate) fn held(ctx: &QueryCtx, blob: &BlobId) -> Result<Option<Holding>, Error> {
    let holds = |(n, bundle): (u64, Bundle)| {
        let since = bundle.held_since()?;
        let entry = bundle.blobs.into_iter().find(|entry| entry.id == *blob)?;
        Some(Holding {
            bundle: n,
            len: entry.len,
            kind: entry.kind,
            since,
        })
    };
    Ok(naming(ctx, blob)?.into_iter().find_map(holds))
}

pub(crate) fn put(ctx: &ExecCtx, blobs: Vec<Entry>) -> Result<(), Error> {
    let putter = ctx.sender_account()?;
    if blobs.is_empty() {
        return Err(invalid("a put names at least one blob"));
    }
    let height = ctx.env().height;
    let mut is_held = true;
    for entry in &blobs {
        if !is_as_known(ctx, entry) {
            return Err(invalid(format!(
                "{:?} is here already, of another kind or length than this put says, so no validator would ever hold it",
                entry.id
            )));
        }
        is_held &= held(ctx, &entry.id)?.is_some();
    }
    let n: u64 = ctx.record(NEXT)?.unwrap_or_default();
    ctx.put(NEXT, &(n + 1));
    for entry in &blobs {
        ctx.set(index_key(&entry.id, n), Vec::new());
    }
    let (custody, ending) = match is_held {
        true => (Custody::Held { since: height }, Ending::Now),
        false => (Custody::Receipted(Vec::new()), Ending::later(&n, None)),
    };
    let bundle = Bundle {
        putter,
        height,
        blobs,
        custody,
    };
    ctx.put(bundle_key(n), &bundle);
    ctx.set_return_data(abi::encode(&n));
    Unhindered(ctx).ending(ending)
}

fn is_as_known(ctx: &QueryCtx, entry: &Entry) -> bool {
    let Some(known) = ctx.blob_stat(entry.id) else {
        return true;
    };
    let framed = blob::header(&known.kind, known.len).len() as u64 + known.len;
    (known.kind == entry.kind) & (framed == entry.len)
}

pub(crate) fn receipt(ctx: &ExecCtx, n: u64) -> Result<(), Error> {
    let (key, seated) = by_a_validator(ctx)?;
    let bundle = bundle(ctx, n)?.ok_or_else(|| not_found(format!("nobody put bundle {n}")))?;
    let Custody::Receipted(mut keys) = bundle.custody else {
        return Err(wrong_state(format!("bundle {n} is held already")));
    };
    let is_new = !keys.contains(&key);
    if is_new {
        keys.push(key);
    }
    let of_those_seated = keys.iter().filter(|key| seated.contains(key)).count();
    let is_held = of_those_seated >= quorum(seated.len());
    if !(is_new | is_held) {
        return Err(already_exists(format!(
            "this key receipted bundle {n} already"
        )));
    }
    let since = ctx.env().height;
    let custody = match is_held {
        true => Custody::Held { since },
        false => Custody::Receipted(keys),
    };
    ctx.put(bundle_key(n), &Bundle { custody, ..bundle });
    match is_held {
        true => Unhindered(ctx).end(&n, WorkEnd::done(format!("bundle {n} is held"))),
        false => Ok(()),
    }
}

pub(crate) fn taken(ctx: &ExecCtx, blobs: Vec<BlobId>) -> Result<(), Error> {
    let by = ctx.sender_account()?;
    let mut taken: u64 = 0;
    for blob in blobs {
        let mut own = naming(ctx, &blob)?;
        own.retain(|(_, bundle)| bundle.putter == by);
        let is_taken = !own.is_empty() && stays_without(ctx, &blob, &own);
        if !is_taken {
            continue;
        }
        for (n, bundle) in own {
            lets_go(ctx, n, bundle, |entry| entry.id == blob)?;
        }
        taken += 1;
    }
    ctx.set_return_data(abi::encode(&taken));
    Ok(())
}

/// Whether the network has the blob once these bundles claim it no more, which it says only while they
/// do not.
fn stays_without(ctx: &ExecCtx, blob: &BlobId, own: &[(u64, Bundle)]) -> bool {
    for (n, _) in own {
        ctx.delete(index_key(blob, *n));
    }
    let stowed = ctx.blob_stowed(*blob).and_then(|stowed| stowed.read());
    let is_left_to_uploads = stowed.is_some_and(|stowed| stowed.holding == HeldAs::Uploaded);
    let stays = ctx.blob_stat(*blob).is_some() & !is_left_to_uploads;
    for (n, _) in own {
        ctx.set(index_key(blob, *n), Vec::new());
    }
    stays
}

pub(crate) fn release(ctx: &ExecCtx, from: u64, to: u64, kind: &str) -> Result<(), Error> {
    let by = ctx.sender_account()?;
    let names_one = from.checked_add(1) == Some(to);
    let mut walked = match from < to {
        true => {
            let between = Range::new(bundle_key(from), Some(bundle_key(to)));
            ctx.scan(between.limit(PAGE as u64 + 1))
        }
        false => Vec::new(),
    };
    let next = walked.get(PAGE).and_then(|row| bundle_of(&row.key));
    walked.truncate(PAGE);
    let mut released: u64 = 0;
    for row in walked {
        let Some(n) = bundle_of(&row.key) else {
            continue;
        };
        let bundle: Bundle = abi::decode(&row.value).map_err(error_from)?;
        let is_anothers = bundle.putter != by;
        if is_anothers & names_one {
            return Err(unauthorized(format!(
                "account {} put bundle {n} and alone lets go of it",
                bundle.putter
            )));
        }
        if !is_anothers {
            released += lets_go(ctx, n, bundle, |entry| entry.kind == kind)?;
        }
    }
    ctx.set_return_data(abi::encode(&Released { released, next }));
    Ok(())
}

/// Bundle `n` names no more what `of` picks, and is gone with the last of it. Answers how many went.
fn lets_go(
    ctx: &ExecCtx,
    n: u64,
    bundle: Bundle,
    of: impl Fn(&Entry) -> bool,
) -> Result<u64, Error> {
    let is_held = bundle.held();
    let (gone, stays): (Vec<Entry>, Vec<Entry>) = bundle.blobs.into_iter().partition(of);
    for entry in &gone {
        ctx.delete(index_key(&entry.id, n));
        ctx.blob_release(entry.id);
    }
    let released = gone.len() as u64;
    if !stays.is_empty() {
        let blobs = stays;
        ctx.put(bundle_key(n), &Bundle { blobs, ..bundle });
        return Ok(released);
    }
    ctx.delete(bundle_key(n));
    if !is_held {
        let let_go = format!("its putter let bundle {n} go before it was held");
        Unhindered(ctx).end(&n, WorkEnd::withdrawn(let_go))?;
    }
    Ok(released)
}

/// The key that signs, which a current validator has, and every current validator's.
pub(crate) fn by_a_validator(ctx: &QueryCtx) -> Result<(Vec<u8>, Vec<Vec<u8>>), Error> {
    let key = ctx.env().signer()?;
    let seated = validators_role::validators(ctx)?;
    match seated.contains(&key) {
        true => Ok((key, seated)),
        false => Err(unauthorized("only a current validator's node says this")),
    }
}
