//! Each page's comment threads: a thread on one block with its notes in order, and every account a
//! note or a version mentions told through attribution.
use std::collections::BTreeSet;

use ::program::{AccountNumber, Error, ExecCtx, QueryCtx, Reply, corrupt, not_found};
use attribution::{Actor, Object, Reason, Relation, Update};
use store::{PageRequest, PageResponse};

use crate::rules::{editor, misfit};
use crate::state::{BLOCKS, NOTES, ON_BLOCK, THREADS};
use crate::{BlockId, Marked, Note, PageId, Style, Thread, Threaded, text};

pub(crate) const NOTE: &str = "note";
pub(crate) const VERSION: &str = "version";

fn account_of(id: &str) -> Option<AccountNumber> {
    id.strip_prefix("<@")?.strip_suffix('>')?.parse().ok()
}

fn mentioned(marks: &[Marked]) -> BTreeSet<AccountNumber> {
    marks
        .iter()
        .filter_map(|marked| match &marked.style {
            Style::Mention(id) => account_of(id),
            _ => None,
        })
        .collect()
}

pub(crate) fn tell_mentioned(
    ctx: &ExecCtx,
    sender: AccountNumber,
    kind: &str,
    id: String,
    marks: &[Marked],
) {
    let relations: Vec<Relation> = mentioned(marks)
        .into_iter()
        .filter(|account| *account != sender)
        .map(|recipient| Relation {
            recipient,
            reason: Reason::Mention,
            detail: Vec::new(),
        })
        .collect();
    if relations.is_empty() {
        return;
    }
    let update = Update {
        object: Object {
            kind: kind.into(),
            id,
        },
        revision: 1,
        actor: Actor::Account(sender),
        relations,
        transfers: Vec::new(),
    };
    ctx.emit(
        attribution::PROGRAM,
        &attribution::Op::Attribute(update),
        Reply::None,
    );
}

fn thread_row(ctx: &QueryCtx, page: PageId, thread: u64) -> Result<Thread, Error> {
    THREADS
        .get(ctx, &(page, !thread))?
        .ok_or_else(|| not_found(format!("page {page} has no thread {thread}")))
}

pub(crate) fn comment(
    ctx: &ExecCtx,
    page: PageId,
    block: BlockId,
    text: String,
    marks: Vec<Marked>,
) -> Result<(), Error> {
    let (sender, _) = editor(ctx, page)?;
    if !BLOCKS.has(ctx, &(page, block)) {
        return Err(not_found(format!("page {page} has no block {block}")));
    }
    text::marks_fit(&text, &marks).map_err(misfit)?;
    let thread = THREADS
        .scan(ctx, THREADS.prefix_of(&page).limit(1))?
        .first()
        .map_or(1, |((_, newest), _)| !newest + 1);
    let height = ctx.env().height;
    let row = Thread {
        thread,
        block,
        by: sender,
        height,
        resolved: false,
        notes: 1,
    };
    THREADS.put(ctx, &(page, !thread), &row);
    ON_BLOCK.insert(ctx, &(page, block, !thread));
    let note = Note {
        n: 0,
        by: sender,
        height,
        text,
        marks,
    };
    NOTES.put(ctx, &(page, thread, 0), &note);
    tell_mentioned(ctx, sender, NOTE, format!("{page}.{thread}.0"), &note.marks);
    ctx.set_return_data(abi::encode(&thread));
    Ok(())
}

pub(crate) fn reply(
    ctx: &ExecCtx,
    page: PageId,
    thread: u64,
    text: String,
    marks: Vec<Marked>,
) -> Result<(), Error> {
    let (sender, _) = editor(ctx, page)?;
    let mut row = thread_row(ctx, page, thread)?;
    text::marks_fit(&text, &marks).map_err(misfit)?;
    let n = row.notes;
    let note = Note {
        n,
        by: sender,
        height: ctx.env().height,
        text,
        marks,
    };
    NOTES.put(ctx, &(page, thread, n), &note);
    row.notes += 1;
    THREADS.put(ctx, &(page, !thread), &row);
    tell_mentioned(
        ctx,
        sender,
        NOTE,
        format!("{page}.{thread}.{n}"),
        &note.marks,
    );
    ctx.set_return_data(abi::encode(&n));
    Ok(())
}

pub(crate) fn resolve(
    ctx: &ExecCtx,
    page: PageId,
    thread: u64,
    resolved: bool,
) -> Result<(), Error> {
    editor(ctx, page)?;
    let mut row = thread_row(ctx, page, thread)?;
    row.resolved = resolved;
    THREADS.put(ctx, &(page, !thread), &row);
    Ok(())
}

fn threaded(ctx: &QueryCtx, page: PageId, thread: Thread) -> Result<Threaded, Error> {
    let opening = NOTES.get(ctx, &(page, thread.thread, 0))?.ok_or_else(|| {
        corrupt(
            THREADS.prefix(),
            &thread.thread.to_be_bytes(),
            "a thread with no opening note",
        )
    })?;
    Ok(Threaded { thread, opening })
}

pub(crate) fn threads(
    ctx: &QueryCtx,
    page: PageId,
    block: Option<BlockId>,
    list: &PageRequest,
) -> Result<PageResponse<Threaded>, Error> {
    match block {
        None => THREADS
            .range_of(ctx, &page, list)?
            .try_map(|(_, thread)| threaded(ctx, page, thread)),
        Some(block) => ON_BLOCK
            .range_of(ctx, &(page, block), list)?
            .try_map(|(_, _, newest)| threaded(ctx, page, thread_row(ctx, page, !newest)?)),
    }
}

pub(crate) fn notes(
    ctx: &QueryCtx,
    page: PageId,
    thread: u64,
    list: &PageRequest,
) -> Result<PageResponse<Note>, Error> {
    Ok(NOTES
        .range_of(ctx, &(page, thread), list)?
        .map(|(_, note)| note))
}
