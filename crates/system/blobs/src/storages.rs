// The storages: the validators' vote lists each and says how many must have a body before a node lets
// go of it, a quorum of them saying one page moves the pass over what was held before the first was
// listed, and the program that runs one says how it does.

use ::program::{
    Error, ExecCtx, QueryCtx, Range, already_exists, invalid, not_found, stale, unauthorized,
    wrong_state,
};
use abi::BlobId;
use abi::open::Open;
use abi::stowed::{Readers, Stowed};
use blob::contract::quorum;
use blob::contract::storage::{
    COPIES, Label, Offered, PAGE, Page, REASON, SAID, STORAGES, STOWING, Standing, Storage,
    Storages, Stowing, said_key, standing_key, storage_key,
};

use crate::rules::by_a_validator;

pub(crate) const OFFERS: &[u8] = b"o/";

pub(crate) fn list(ctx: &ExecCtx, storage: Storage) -> Result<(), Error> {
    ctx.env().authority()?;
    if storage.name.is_empty() {
        return Err(invalid("a storage has a name"));
    }
    let listed = listed(ctx)?;
    let same_place = |other: &&Storage| other.label == storage.label && other.name != storage.name;
    if let Some(other) = listed.iter().find(same_place) {
        return Err(already_exists(format!(
            "this place is listed as {}: take that one off the list first",
            other.name
        )));
    }
    let stowing: Option<Stowing> = ctx.record(STOWING)?;
    if stowing.is_none() {
        read_by_no_block(ctx)?;
        let first = Stowing::Past {
            after: None,
            kinds: 0,
        };
        ctx.put(STOWING, &first);
    }
    ctx.put(storage_key(&storage.name), &storage);
    Ok(())
}

// from the first storage on a block is refused these bodies, so a program that reads one is updated
// before it
fn read_by_no_block(ctx: &QueryCtx) -> Result<(), Error> {
    let Some(Readers { programs }) = ctx.blob_readers().read() else {
        return Err(wrong_state(
            "the kernel names the programs that read stowed bodies in a way this code is too old for",
        ));
    };
    if programs.is_empty() {
        return Ok(());
    }
    Err(wrong_state(format!(
        "blocks of {} read bodies that a network with a storage refuses to blocks: update each to read them outside a block first",
        programs.join(", ")
    )))
}

pub(crate) fn unlist(ctx: &ExecCtx, name: String) -> Result<(), Error> {
    ctx.env().authority()?;
    let key = storage_key(&name);
    if ctx.get(&key).is_none() {
        return Err(not_found(format!("no storage is named {name}")));
    }
    ctx.delete(key);
    Ok(())
}

pub(crate) fn copies(ctx: &ExecCtx, copies: u32) -> Result<(), Error> {
    ctx.env().authority()?;
    ctx.put(COPIES, &copies);
    Ok(())
}

fn is_next(page: &Page, stowing: Stowing) -> bool {
    match stowing {
        Stowing::Past { after: None, .. } => page.after.is_none(),
        Stowing::Past { after, kinds } => (page.after, page.kinds) == (after, kinds),
        Stowing::Done { kinds } => page.after.is_none() && page.kinds > kinds,
    }
}

pub(crate) fn stow(ctx: &ExecCtx, page: Page) -> Result<(), Error> {
    let (key, seated) = by_a_validator(ctx)?;
    if page.blobs.len() > PAGE {
        return Err(invalid(format!(
            "a page is at most {PAGE} blobs, not {}",
            page.blobs.len()
        )));
    }
    let Some(stowing) = ctx.record::<Stowing>(STOWING)? else {
        return Err(wrong_state("the network never listed a storage"));
    };
    if !is_next(&page, stowing) {
        return Err(stale(format!(
            "the pass stands at {stowing:?}, and this page is past {:?} of one over {} kinds",
            page.after, page.kinds
        )));
    }
    let said = page.id();
    ctx.put(said_key(&key), &said);
    let mut alike = 0;
    for validator in &seated {
        let by_it: Option<BlobId> = ctx.record(said_key(validator))?;
        alike += usize::from(by_it == Some(said));
    }
    if alike < quorum(seated.len()) {
        return Ok(());
    }
    ctx.blob_stow(page.blobs)?;
    for row in ctx.scan(Range::prefix(SAID)) {
        ctx.delete(row.key);
    }
    let kinds = page.kinds;
    let reached = match page.last {
        Some(last) => Stowing::Past {
            after: Some(last),
            kinds,
        },
        None => Stowing::Done { kinds },
    };
    ctx.put(STOWING, &reached);
    Ok(())
}

pub(crate) fn stand(ctx: &ExecCtx, label: Label, stopped: Option<String>) -> Result<(), Error> {
    let too_long = stopped.as_ref().is_some_and(|why| why.len() > REASON);
    if too_long {
        return Err(invalid(format!("a reason is at most {REASON} bytes")));
    }
    let listed = listed(ctx)?;
    let Some(storage) = listed.iter().find(|storage| storage.label == label) else {
        return Err(not_found(
            "no storage of this label is on the network's list: the validators' vote lists it",
        ));
    };
    if !ctx.sent_by_program(&storage.program)? {
        return Err(unauthorized(format!(
            "{} speaks for {}, not {:?}",
            storage.program,
            storage.name,
            ctx.env().origin
        )));
    }
    let said = ctx.env().height;
    ctx.put(standing_key(&label), &Standing { said, stopped });
    Ok(())
}

pub(crate) fn offer(ctx: &ExecCtx, title: Option<String>) -> Result<(), Error> {
    let program = ctx.env().sending_program()?;
    let key = [OFFERS, program.as_bytes()].concat();
    match title {
        Some(title) => ctx.put(key, &title),
        None => ctx.delete(key),
    }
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
        storages.push((Open::of(&storage), standing.map(Open::from)));
    }
    let stowing: Option<Stowing> = ctx.record(STOWING)?;
    Ok(Storages {
        copies: ctx.record(COPIES)?.unwrap_or(0),
        stowing: stowing.map(Open::from),
        storages,
    })
}

pub(crate) fn stowed(
    ctx: &QueryCtx,
    blobs: Vec<BlobId>,
) -> Result<Vec<Option<Open<Stowed>>>, Error> {
    if blobs.len() > PAGE {
        return Err(invalid(format!(
            "ask of at most {PAGE} blobs at once, not {}",
            blobs.len()
        )));
    }
    Ok(blobs.into_iter().map(|id| ctx.blob_stowed(id)).collect())
}

pub(crate) fn offers(ctx: &QueryCtx) -> Result<Vec<Open<Offered>>, Error> {
    let rows = ctx.records::<String>(Range::prefix(OFFERS))?;
    let program = |key: &[u8]| String::from_utf8_lossy(&key[OFFERS.len()..]).into_owned();
    let offered = rows.into_iter().map(|(key, title)| {
        Open::of(&Offered {
            program: program(&key),
            title,
        })
    });
    Ok(offered.collect())
}
