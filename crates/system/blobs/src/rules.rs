// The rules: an account puts a numbered bundle and indexes each blob and its putter to it, a current
// validator's key receipts it once, a quorum's receipt marks it held, and its putter's Taken (a blob a
// program holds) or Release (a kind over a range of its own bundles) unindexes a blob and unnames it.

use ::program::schema::{Table, joined, table_at};
use ::program::{
    Error, ExecCtx, QueryCtx, Range, already_exists, invalid, not_found, unauthorized,
    unexpected_reply, wrong_state,
};
use abi::{AccountNumber, BlobId};
use blob::contract::{
    BUNDLES, Bundle, Custody, Entry, Holding, INDEX, NEXT, bundle_key, bundle_of, index_key,
    index_prefix, indexed_bundle, quorum,
};
use valset_contract as validators;

use crate::Released;

pub(crate) const RELEASE_PAGE: u64 = 1024;

const PUTTERS: &[u8] = b"p/";
const INDEXED: &[u8] = b"indexed";

pub(crate) const TABLES: &[Table] =
    &joined::<{ OWN.len() + moves::TABLES.len() }>(&[OWN, moves::TABLES]);

const OWN: &[Table] = &[
    table_at::<Bundle>(BUNDLES),
    table_at::<u64>(NEXT),
    table_at::<()>(INDEX),
    table_at::<()>(PUTTERS),
    table_at::<u64>(INDEXED),
];

fn putter_prefix(putter: AccountNumber) -> Vec<u8> {
    [PUTTERS, &putter.to_be_bytes()].concat()
}

pub(crate) fn putter_key(putter: AccountNumber, n: u64) -> Vec<u8> {
    [putter_prefix(putter), n.to_be_bytes().to_vec()].concat()
}

fn put_by(key: &[u8], putter: AccountNumber) -> Option<u64> {
    let number = key.strip_prefix(putter_prefix(putter).as_slice())?;
    Some(u64::from_be_bytes(number.try_into().ok()?))
}

pub(crate) fn bundle(ctx: &QueryCtx, n: u64) -> Result<Option<Bundle>, Error> {
    ctx.record(bundle_key(n))
}

fn recorded_bundle(n: u64, value: &[u8]) -> Result<Bundle, Error> {
    abi::decode(value)
        .map_err(|refusal| wrong_state(format!("bundle {n} does not decode: {}", refusal.sentence)))
}

pub(crate) fn put(ctx: &ExecCtx, blobs: Vec<Entry>) -> Result<(), Error> {
    let putter = ctx.sender_account()?;
    if blobs.is_empty() {
        return Err(invalid("a put names at least one blob"));
    }
    for entry in &blobs {
        named_as_put(ctx, entry)?;
    }
    let n: u64 = ctx.record(NEXT)?.unwrap_or(0);
    for entry in &blobs {
        ctx.set(index_key(&entry.id, n), Vec::new());
    }
    ctx.set(putter_key(putter, n), Vec::new());
    let bundle = Bundle {
        putter,
        height: ctx.env().height,
        blobs,
        custody: Custody::Receipted(Vec::new()),
    };
    ctx.put(bundle_key(n), &bundle);
    ctx.put(NEXT, &(n + 1));
    ctx.set_return_data(abi::encode(&n));
    Ok(())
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
    let key = ctx.env().signer()?;
    let seated = validators(ctx)?;
    let current = seated.contains(&key);
    if !current {
        return Err(unauthorized(
            "only a current validator's key receipts a bundle",
        ));
    }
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
    Ok(())
}

pub(crate) fn taken(ctx: &ExecCtx, blobs: Vec<BlobId>) -> Result<(), Error> {
    let sender = ctx.sender_account()?;
    let mut taken: u64 = 0;
    for blob in blobs {
        let mut custody = Vec::new();
        for entry in ctx.scan(Range::prefix(index_prefix(&blob))) {
            let Some(n) = indexed_bundle(&entry.key, &blob) else {
                continue;
            };
            let Some(put) = bundle(ctx, n)? else {
                continue;
            };
            let put_by_the_sender = put.putter == sender;
            if put_by_the_sender {
                custody.push((n, put));
            }
        }
        if custody.is_empty() {
            continue;
        }
        for (n, _) in &custody {
            ctx.delete(index_key(&blob, *n));
        }
        let readable_without_its_bundles = ctx.blob_stat(blob).is_some();
        if !readable_without_its_bundles {
            for (n, _) in custody {
                ctx.set(index_key(&blob, n), Vec::new());
            }
            continue;
        }
        for (n, put) in custody {
            unname(ctx, n, put, |entry| entry.id == blob);
        }
        taken += 1;
    }
    ctx.set_return_data(abi::encode(&taken));
    Ok(())
}

pub(crate) fn release(ctx: &ExecCtx, from: u64, to: u64, kind: String) -> Result<(), Error> {
    let sender = ctx.sender_account()?;
    let mut released: u64 = 0;
    let mut spent: u64 = 0;
    let mut next = None;
    let mut walked = Vec::new();
    if from < to {
        let own = Range::new(putter_key(sender, from), Some(putter_key(sender, to)));
        walked = ctx.scan(own.limit(RELEASE_PAGE + 1));
    }
    for entry in walked {
        let Some(n) = put_by(&entry.key, sender) else {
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
                released += 1;
            }
        }
        unname(ctx, n, put, |entry| entry.kind == kind);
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
    let mut page = Range::prefix(BUNDLES).limit(limit);
    let reached: Option<u64> = ctx.record(INDEXED)?;
    if let Some(last) = reached {
        page = page.after(bundle_key(last));
    }
    let walked = ctx.scan(page);
    let walked_to_the_last_bundle = (walked.len() as u64) < limit;
    let reached_now = walked.last().and_then(|entry| bundle_of(&entry.key));
    for entry in &walked {
        let Some(n) = bundle_of(&entry.key) else {
            continue;
        };
        let put = recorded_bundle(n, &entry.value)?;
        ctx.set(putter_key(put.putter, n), Vec::new());
    }
    if let Some(last) = reached_now {
        ctx.put(INDEXED, &last);
    }
    Ok(walked_to_the_last_bundle)
}

fn unname(ctx: &ExecCtx, n: u64, mut put: Bundle, ended: impl Fn(&Entry) -> bool) {
    let named = put.blobs.len();
    put.blobs.retain(|entry| !ended(entry));
    let unchanged = put.blobs.len() == named;
    if unchanged {
        return;
    }
    if put.blobs.is_empty() {
        ctx.delete(bundle_key(n));
        ctx.delete(putter_key(put.putter, n));
    } else {
        ctx.put(bundle_key(n), &put);
    }
}

pub(crate) fn held(ctx: &QueryCtx, blob: BlobId) -> Result<Option<Holding>, Error> {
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

fn validators(ctx: &QueryCtx) -> Result<Vec<Vec<u8>>, Error> {
    let role = ctx.env().role(abi::role::VALIDATORS)?.clone();
    match ctx.query(role.clone(), &validators::Query::Validators)? {
        validators::Reply::Validators(seated) => Ok(seated),
        other => Err(unexpected_reply(&role, "Validators", &other)),
    }
}
