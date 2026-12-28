// The rules: an account puts a numbered bundle and indexes each blob and its putter to it, a current
// validator's key receipts it once, a quorum's receipt marks it held, and its putter's Taken (a blob a
// program holds) or Release (a kind over a range of its own bundles) unindexes a blob and unnames it.

use ::program::schema::{Table, joined, table_at};
use ::program::{
    Error, ExecCtx, QueryCtx, Range, already_exists, invalid, not_found, unauthorized,
    unexpected_reply, wrong_state,
};
use abi::stowed::HeldAs;
use abi::{AccountNumber, BlobId};
use awaits_contract::{Ending, Ends as _, Unhindered, WorkEnd};
use blob::contract::storage::{
    COPIES, SAID, STANDINGS, STORAGES, STOWING, Standing, Storage, Stowing,
};
use blob::contract::{
    BUNDLES, Bundle, Custody, Entry, Holding, INDEX, NEXT, bundle_key, index_key, index_prefix,
    indexed_bundle, quorum,
};
use store::{Indexed, Map};
use valset_contract as validators;

use crate::Released;
use crate::storages::OFFERS;

pub(crate) const RELEASE_PAGE: u64 = 1024;

pub(crate) const PUTTERS: &[u8] = b"p/";
pub(crate) const CLAIMS: &[u8] = b"claim/";
pub(crate) const HELD: &[u8] = b"held/";
pub(crate) const CLAIMS_INDEXED: Indexed = Indexed::new("claims-indexed");
const RECORDED: Map<u64, Bundle> = Map::new("b/");

pub(crate) const TABLES: &[Table] =
    &joined::<{ OWN.len() + moves::TABLES.len() }>(&[OWN, moves::TABLES]);

pub(crate) const CLAIMED: &[Table] = &[table_at::<()>(CLAIMS), table_at::<Holding>(HELD)];

const OWN: &[Table] = &[
    table_at::<Bundle>(BUNDLES),
    table_at::<u64>(NEXT),
    table_at::<()>(INDEX),
    table_at::<()>(PUTTERS),
    table_at::<()>(CLAIMS),
    table_at::<Holding>(HELD),
    CLAIMS_INDEXED.table(),
    table_at::<Storage>(STORAGES),
    table_at::<Standing>(STANDINGS),
    table_at::<u32>(COPIES),
    table_at::<Stowing>(STOWING),
    table_at::<BlobId>(SAID),
    table_at::<String>(OFFERS),
];

fn putter_prefix(putter: AccountNumber) -> Vec<u8> {
    [PUTTERS, &putter.to_be_bytes()].concat()
}

pub(crate) fn putter_key(putter: AccountNumber, n: u64) -> Vec<u8> {
    [putter_prefix(putter), n.to_be_bytes().to_vec()].concat()
}

pub(crate) fn bundle(ctx: &QueryCtx, n: u64) -> Result<Option<Bundle>, Error> {
    ctx.record(bundle_key(n))
}

fn claim_prefix(putter: AccountNumber, blob: &BlobId) -> Vec<u8> {
    [CLAIMS, &putter.to_be_bytes(), &index_prefix(blob)].concat()
}

fn claim_key(putter: AccountNumber, blob: &BlobId, n: u64) -> Vec<u8> {
    [CLAIMS, &putter.to_be_bytes(), &index_key(blob, n)].concat()
}

fn held_prefix(blob: &BlobId) -> Vec<u8> {
    [HELD, &index_prefix(blob)].concat()
}

fn held_key(blob: &BlobId, n: u64) -> Vec<u8> {
    [HELD, &index_key(blob, n)].concat()
}

pub(crate) fn put(ctx: &ExecCtx, blobs: Vec<Entry>) -> Result<(), Error> {
    let putter = ctx.sender_account()?;
    if blobs.is_empty() {
        return Err(invalid("a put names at least one blob"));
    }
    for entry in &blobs {
        named_as_put(ctx, entry)?;
    }
    let custody = custody_as_put(ctx, &blobs)?;
    let n: u64 = ctx.record(NEXT)?.unwrap_or(0);
    for entry in &blobs {
        ctx.set(index_key(&entry.id, n), Vec::new());
        ctx.set(claim_key(putter, &entry.id, n), Vec::new());
    }
    ctx.set(putter_key(putter, n), Vec::new());
    let bundle = Bundle {
        putter,
        height: ctx.env().height,
        blobs,
        custody,
    };
    ctx.put(bundle_key(n), &bundle);
    note_held(ctx, n, &bundle);
    ctx.put(NEXT, &(n + 1));
    ctx.set_return_data(abi::encode(&n));
    let ending = match bundle.held() {
        true => Ending::Now,
        false => Ending::later(&n, None),
    };
    Unhindered(ctx).ending(ending)
}

fn custody_as_put(ctx: &QueryCtx, blobs: &[Entry]) -> Result<Custody, Error> {
    for entry in blobs {
        let a_quorum_has_it = held(ctx, entry.id)?.is_some();
        if !a_quorum_has_it {
            return Ok(Custody::Receipted(Vec::new()));
        }
    }
    Ok(Custody::Held {
        since: ctx.env().height,
    })
}

fn named_as_put(ctx: &QueryCtx, entry: &Entry) -> Result<(), Error> {
    let Some(header) = ctx.blob_stat(entry.id) else {
        return Ok(());
    };
    let framed_len = blob::header(&header.kind, header.len).len() as u64 + header.len;
    let same_kind = header.kind == entry.kind;
    let same_len = framed_len == entry.len;
    let named_as_put = same_kind && same_len;
    if named_as_put {
        return Ok(());
    }
    Err(invalid(format!(
        "{:?} is a {} blob of {framed_len} framed bytes, and this entry names a {} blob of {} framed bytes: no validator would receipt it, so the bundle would never be held",
        entry.id, header.kind, entry.kind, entry.len
    )))
}

pub(crate) fn receipt(ctx: &ExecCtx, n: u64) -> Result<(), Error> {
    let (key, seated) = by_a_validator(ctx)?;
    let Some(mut bundle) = bundle(ctx, n)? else {
        return Err(not_found(format!("no bundle {n}")));
    };
    let Custody::Receipted(mut keys) = bundle.custody else {
        return Err(wrong_state(format!(
            "bundle {n} is held: read the held bundle instead of receipting it again"
        )));
    };
    let receipted_already = keys.contains(&key);
    if !receipted_already {
        keys.push(key);
    }
    let counted = keys.iter().filter(|key| seated.contains(key)).count();
    let reached = counted >= quorum(seated.len());
    let nothing_new = receipted_already && !reached;
    if nothing_new {
        return Err(already_exists(format!(
            "this key receipted bundle {n}: read the existing receipt instead of sending it again"
        )));
    }
    bundle.custody = if reached {
        Custody::Held {
            since: ctx.env().height,
        }
    } else {
        Custody::Receipted(keys)
    };
    ctx.put(bundle_key(n), &bundle);
    note_held(ctx, n, &bundle);
    match reached {
        true => Unhindered(ctx).end(&n, WorkEnd::done(format!("bundle {n} is held"))),
        false => Ok(()),
    }
}

fn note_held(ctx: &ExecCtx, n: u64, bundle: &Bundle) {
    let Custody::Held { since } = bundle.custody else {
        return;
    };
    for entry in &bundle.blobs {
        let claimed = ctx.get(index_key(&entry.id, n)).is_some();
        if claimed {
            let holding = Holding {
                bundle: n,
                len: entry.len,
                kind: entry.kind.clone(),
                since,
            };
            ctx.put(held_key(&entry.id, n), &holding);
        }
    }
}

pub(crate) fn taken(ctx: &ExecCtx, blobs: Vec<BlobId>) -> Result<(), Error> {
    let sender = ctx.sender_account()?;
    let mut taken: u64 = 0;
    for blob in blobs {
        let custody = claimed_by(ctx, sender, &blob)?;
        if custody.is_empty() {
            continue;
        }
        let mut claims = Vec::new();
        for (n, _) in &custody {
            for key in [index_key(&blob, *n), held_key(&blob, *n)] {
                if let Some(row) = ctx.get(&key) {
                    ctx.delete(key.clone());
                    claims.push((key, row));
                }
            }
        }
        let stowed = ctx.blob_stowed(blob).and_then(|stowed| stowed.read());
        let left_to_uploads = stowed.is_some_and(|stowed| stowed.holding == HeldAs::Uploaded);
        let held_by_a_program = ctx.blob_stat(blob).is_some() && !left_to_uploads;
        if !held_by_a_program {
            for (key, row) in claims {
                ctx.set(key, row);
            }
            continue;
        }
        ctx.blob_release(blob);
        for (n, put) in custody {
            unname(ctx, n, put, |entry| entry.id == blob)?;
        }
        taken += 1;
    }
    ctx.set_return_data(abi::encode(&taken));
    Ok(())
}

fn claimed_by(
    ctx: &QueryCtx,
    putter: AccountNumber,
    blob: &BlobId,
) -> Result<Vec<(u64, Bundle)>, Error> {
    let whole = CLAIMS_INDEXED.whole(ctx)?;
    let within = if whole {
        claim_prefix(putter, blob)
    } else {
        index_prefix(blob)
    };
    let mut custody = Vec::new();
    for entry in ctx.scan(Range::prefix(within.clone())) {
        let Some(n) = numbered(&entry.key, &within) else {
            continue;
        };
        let Some(put) = bundle(ctx, n)? else {
            continue;
        };
        if put.putter == putter {
            custody.push((n, put));
        }
    }
    Ok(custody)
}

fn numbered(key: &[u8], prefix: &[u8]) -> Option<u64> {
    let number = key.strip_prefix(prefix)?;
    Some(u64::from_be_bytes(number.try_into().ok()?))
}

/// A range walks past what others put, but one bundle named alone is meant, so whose it is gets said.
fn its_own_where_one_is_named(
    ctx: &ExecCtx,
    named: std::ops::Range<u64>,
    sender: AccountNumber,
) -> Result<(), Error> {
    let n = named.start;
    if n.checked_add(1) != Some(named.end) {
        return Ok(());
    }
    match bundle(ctx, n)? {
        Some(put) if put.putter != sender => Err(unauthorized(format!(
            "bundle {n} was put by account {}, which alone lets go of it, not account {sender}. {}",
            put.putter,
            ctx.env()
                .ask_to_sign(&format!("account {}", put.putter), "this op")
        ))),
        _ => Ok(()),
    }
}

pub(crate) fn release(ctx: &ExecCtx, from: u64, to: u64, kind: String) -> Result<(), Error> {
    let sender = ctx.sender_account()?;
    its_own_where_one_is_named(ctx, from..to, sender)?;
    let mut released: u64 = 0;
    let mut spent: u64 = 0;
    let mut next = None;
    let mut walked = Vec::new();
    if from < to {
        let own = Range::new(putter_key(sender, from), Some(putter_key(sender, to)));
        walked = ctx.scan(own.limit(RELEASE_PAGE + 1));
    }
    for entry in walked {
        let Some(n) = numbered(&entry.key, &putter_prefix(sender)) else {
            continue;
        };
        if spent >= RELEASE_PAGE {
            next = Some(n);
            break;
        }
        spent += 1;
        let Some(put) = bundle(ctx, n)? else {
            continue;
        };
        for entry in put.blobs.iter().filter(|entry| entry.kind == kind) {
            spent += 1;
            let key = index_key(&entry.id, n);
            let claimed = ctx.get(&key).is_some();
            if claimed {
                ctx.delete(key);
                ctx.blob_release(entry.id);
                released += 1;
            }
        }
        unname(ctx, n, put, |entry| entry.kind == kind)?;
    }
    ctx.set_return_data(abi::encode(&Released { released, next }));
    Ok(())
}

pub(crate) fn index(ctx: &ExecCtx, limit: u64) -> Result<(), Error> {
    let from_its_own_booking = ctx.sent_by_program(ctx.env().program.as_str())?;
    if from_its_own_booking {
        return crate::upgrade::carry_on(ctx);
    }
    let over = index_page(ctx, limit)?;
    ctx.set_return_data(abi::encode(&over));
    Ok(())
}

pub(crate) fn index_page(ctx: &ExecCtx, limit: u64) -> Result<bool, Error> {
    CLAIMS_INDEXED.page(ctx, &RECORDED, limit, |n, put| {
        ctx.set(putter_key(put.putter, n), Vec::new());
        for entry in &put.blobs {
            let claimed = ctx.get(index_key(&entry.id, n)).is_some();
            if claimed {
                ctx.set(claim_key(put.putter, &entry.id, n), Vec::new());
            }
        }
        note_held(ctx, n, &put);
        Ok(())
    })
}

fn unname(
    ctx: &ExecCtx,
    n: u64,
    mut put: Bundle,
    ended: impl Fn(&Entry) -> bool,
) -> Result<(), Error> {
    let named = put.blobs.len();
    for entry in put.blobs.iter().filter(|entry| ended(entry)) {
        ctx.delete(claim_key(put.putter, &entry.id, n));
        ctx.delete(held_key(&entry.id, n));
    }
    put.blobs.retain(|entry| !ended(entry));
    let unchanged = put.blobs.len() == named;
    if unchanged {
        return Ok(());
    }
    if !put.blobs.is_empty() {
        ctx.put(bundle_key(n), &put);
        return Ok(());
    }
    ctx.delete(bundle_key(n));
    ctx.delete(putter_key(put.putter, n));
    match put.custody {
        Custody::Held { .. } => Ok(()),
        Custody::Receipted(_) => {
            let let_go = format!("its putter let bundle {n} go before it was held");
            Unhindered(ctx).end(&n, WorkEnd::withdrawn(let_go))
        }
    }
}

pub(crate) fn held(ctx: &QueryCtx, blob: BlobId) -> Result<Option<Holding>, Error> {
    let oldest = Range::prefix(held_prefix(&blob)).limit(1);
    if let Some(entry) = ctx.scan(oldest).first() {
        return ctx.record(&entry.key);
    }
    if CLAIMS_INDEXED.whole(ctx)? {
        return Ok(None);
    }
    for entry in ctx.scan(Range::prefix(index_prefix(&blob))) {
        let Some(n) = indexed_bundle(&entry.key, &blob) else {
            continue;
        };
        let Some(bundle) = bundle(ctx, n)? else {
            continue;
        };
        let Custody::Held { since } = bundle.custody else {
            continue;
        };
        let Some(named) = bundle.blobs.into_iter().find(|named| named.id == blob) else {
            continue;
        };
        return Ok(Some(Holding {
            bundle: n,
            len: named.len,
            kind: named.kind,
            since,
        }));
    }
    Ok(None)
}

/// The key that signed this frame, a current validator's, and every current validator's.
pub(crate) fn by_a_validator(ctx: &QueryCtx) -> Result<(Vec<u8>, Vec<Vec<u8>>), Error> {
    let key = ctx.env().signer()?;
    let seated = validators(ctx)?;
    if seated.contains(&key) {
        return Ok((key, seated));
    }
    Err(unauthorized("only a current validator's key may do this"))
}

fn validators(ctx: &QueryCtx) -> Result<Vec<Vec<u8>>, Error> {
    let role = ctx.env().role(abi::role::VALIDATORS)?.clone();
    match ctx.query(role.clone(), &validators::Query::Validators)? {
        validators::Reply::Validators(seated) => Ok(seated),
        other => Err(unexpected_reply(&role, "Validators", &other)),
    }
}
