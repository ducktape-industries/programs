//! Where the network keeps the bodies no block reads, and the pass over what was held before it had such a
//! place.
use abi::BlobId;
use abi::open::Open;
use abi::stowed::Stowed;
use blob::contract::storage::{
    COPIES, Label, PAGE, Page, REASON, SAID, STORAGES, STOWING, Standing, Storage, Storages,
    Stowing, said_key, standing_key, storage_key,
};
use blobs_role::quorum;
use program::{
    Error, ExecCtx, QueryCtx, Range, invalid, not_found, stale, unauthorized, wrong_state,
};

use crate::OFFERED;
use crate::custody::by_a_validator;

fn offered_key(program: &str) -> Vec<u8> {
    [OFFERED, program.as_bytes()].concat()
}

pub(crate) fn offer(ctx: &ExecCtx, title: Option<String>) -> Result<(), Error> {
    let key = offered_key(&ctx.env().sending_program()?);
    match title {
        Some(title) => ctx.put(key, &title),
        None => ctx.delete(key),
    }
    Ok(())
}

pub(crate) fn keep_in(ctx: &ExecCtx, storages: Vec<Storage>, copies: u32) -> Result<(), Error> {
    ctx.env().authority()?;
    for (at, storage) in storages.iter().enumerate() {
        let is_another =
            |other: &Storage| (other.name != storage.name) & (other.label != storage.label);
        if storage.name.is_empty() | !storages[..at].iter().all(is_another) {
            return Err(invalid("each storage is named once, by a name of its own"));
        }
        if ctx.get(offered_key(&storage.program)).is_none() {
            return Err(wrong_state(format!(
                "{} offers no storages, so nothing would answer for {}",
                storage.program, storage.name
            )));
        }
    }
    let is_first = !storages.is_empty() & ctx.get(STOWING).is_none();
    if is_first {
        no_block_reads_them(ctx)?;
        let begins = Stowing::Past {
            after: None,
            kinds: 0,
        };
        ctx.put(STOWING, &begins);
    }
    for listed in ctx.scan(Range::prefix(STORAGES)) {
        ctx.delete(listed.key);
    }
    for storage in &storages {
        ctx.put(storage_key(&storage.name), storage);
    }
    ctx.put(COPIES, &copies);
    Ok(())
}

/// A block is refused these bodies from the first storage on.
fn no_block_reads_them(ctx: &QueryCtx) -> Result<(), Error> {
    let readers = ctx.blob_readers().read();
    let readers =
        readers.ok_or_else(|| wrong_state("the kernel says who reads bodies otherwise"))?;
    match readers.programs.is_empty() {
        true => Ok(()),
        false => Err(wrong_state(format!(
            "blocks of {} read bodies that a storage would keep from them",
            readers.programs.join(", ")
        ))),
    }
}

pub(crate) fn stand(ctx: &ExecCtx, label: Label, stopped: Option<String>) -> Result<(), Error> {
    let length = stopped.as_ref().map_or(0, String::len);
    if length > REASON {
        return Err(invalid(format!(
            "why a storage stopped is said in {REASON} bytes at most, not {length}"
        )));
    }
    let mut listed = listed(ctx)?.into_iter();
    let storage = listed.find(|storage| storage.label == label);
    let storage = storage.ok_or_else(|| not_found("no storage of this label is listed"))?;
    if !ctx.sent_by_program(&storage.program)? {
        return Err(unauthorized(format!(
            "{} alone says how {} does",
            storage.program, storage.name
        )));
    }
    let said = ctx.env().height;
    ctx.put(standing_key(&label), &Standing { said, stopped });
    Ok(())
}

fn listed(ctx: &QueryCtx) -> Result<Vec<Storage>, Error> {
    let rows = ctx.records(Range::prefix(STORAGES))?;
    Ok(rows.into_iter().map(|(_, storage)| storage).collect())
}

pub(crate) fn storages(ctx: &QueryCtx) -> Result<Storages, Error> {
    let mut storages = Vec::new();
    for storage in listed(ctx)? {
        let standing: Option<Standing> = ctx.record(standing_key(&storage.label))?;
        storages.push((Open::of(&storage), standing.as_ref().map(Open::of)));
    }
    let stowing: Option<Stowing> = ctx.record(STOWING)?;
    Ok(Storages {
        copies: ctx.record(COPIES)?.unwrap_or_default(),
        stowing: stowing.as_ref().map(Open::of),
        storages,
    })
}

pub(crate) fn stow(ctx: &ExecCtx, page: Page) -> Result<(), Error> {
    let (key, seated) = by_a_validator(ctx)?;
    if page.blobs.len() > PAGE {
        return Err(invalid(format!("a page names {PAGE} blobs at most")));
    }
    let stands: Option<Stowing> = ctx.record(STOWING)?;
    let stands = stands.ok_or_else(|| wrong_state("the network never had a storage"))?;
    let is_next = match stands {
        Stowing::Past { after: None, .. } => page.after.is_none(),
        Stowing::Past { after, kinds } => (page.after == after) & (page.kinds == kinds),
        Stowing::Done { kinds } => page.after.is_none() & (page.kinds > kinds),
    };
    if !is_next {
        return Err(stale(format!("the pass goes on from {stands:?}")));
    }
    let id = page.id();
    ctx.put(said_key(&key), &id);
    let mut alike = 0;
    for validator in &seated {
        let said: Option<BlobId> = ctx.record(said_key(validator))?;
        alike += usize::from(said == Some(id));
    }
    if alike < quorum(seated.len()) {
        return Ok(());
    }
    for said in ctx.scan(Range::prefix(SAID)) {
        ctx.delete(said.key);
    }
    let kinds = page.kinds;
    let reached = match page.last {
        Some(_) => Stowing::Past {
            after: page.last,
            kinds,
        },
        None => Stowing::Done { kinds },
    };
    ctx.put(STOWING, &reached);
    ctx.blob_stow(page.blobs)
}

pub(crate) fn stowed(
    ctx: &QueryCtx,
    blobs: Vec<BlobId>,
) -> Result<Vec<Option<Open<Stowed>>>, Error> {
    if blobs.len() > PAGE {
        return Err(invalid(format!("one query asks of {PAGE} blobs at most")));
    }
    Ok(blobs
        .into_iter()
        .map(|blob| ctx.blob_stowed(blob))
        .collect())
}
