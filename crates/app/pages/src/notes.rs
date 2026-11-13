//! Each page's comment threads: one discussion on a block with its notes in order, and every account
//! a note, a version or a block mentions told through attribution.
use std::collections::BTreeSet;

use ::program::{AccountNumber, Error, ExecCtx, QueryCtx, Reply, corrupt, not_found};
use attribution::{Actor, Object, Reason, Relation, Update};
use store::{PageRequest, PageResponse};

use crate::rules::{editor, misfit};
use crate::state::{BLOCKS, NOTES, ON_BLOCK, THREADS};
use crate::{BlockId, Marked, Note, PageId, Style, Thread, Threaded, text};

pub(crate) const NOTE: &str = "note";
pub(crate) const VERSION: &str = "version";
pub(crate) const BLOCK: &str = "block";

fn account_of(id: &str) -> Option<AccountNumber> {
    id.strip_prefix("<@")?.strip_suffix('>')?.parse().ok()
}

pub(crate) fn mentioned(marks: &[Marked]) -> BTreeSet<AccountNumber> {
    marks
        .iter()
        .filter_map(|marked| match &marked.style {
            Style::Mention(id) => account_of(id),
            _ => None,
        })
        .collect()
}

fn attribute(
    ctx: &ExecCtx,
    sender: AccountNumber,
    object: Object,
    revision: u64,
    recipients: impl IntoIterator<Item = AccountNumber>,
) {
    let relations = recipients
        .into_iter()
        .map(|recipient| Relation {
            recipient,
            reason: Reason::Mention,
            detail: Vec::new(),
        })
        .collect();
    let update = Update {
        object,
        revision,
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

pub(crate) fn tell_mentioned(
    ctx: &ExecCtx,
    sender: AccountNumber,
    kind: &str,
    id: String,
    marks: &[Marked],
) {
    let recipients: Vec<AccountNumber> = mentioned(marks)
        .into_iter()
        .filter(|account| *account != sender)
        .collect();
    if recipients.is_empty() {
        return;
    }
    let object = Object {
        kind: kind.into(),
        id,
    };
    attribute(ctx, sender, object, 1, recipients);
}

pub(crate) fn tell_block_mentions(
    ctx: &ExecCtx,
    sender: AccountNumber,
    (page, block): (PageId, BlockId),
    seq: u64,
    before: &BTreeSet<AccountNumber>,
    after: &BTreeSet<AccountNumber>,
) {
    let relations: BTreeSet<AccountNumber> = after
        .iter()
        .copied()
        .filter(|account| (*account != sender) | before.contains(account))
        .collect();
    if relations == *before {
        return;
    }
    let object = Object {
        kind: BLOCK.into(),
        id: format!("{page}.{block}"),
    };
    attribute(ctx, sender, object, seq, relations);
}

fn thread_row(ctx: &QueryCtx, page: PageId, thread: u64) -> Result<Thread, Error> {
    THREADS
        .get(ctx, &(page, !thread))?
        .ok_or_else(|| not_found(format!("page {page} has no thread {thread}")))
}

fn add_note(
    ctx: &ExecCtx,
    page: PageId,
    mut row: Thread,
    sender: AccountNumber,
    text: String,
    marks: Vec<Marked>,
) -> u64 {
    let n = row.notes;
    let note = Note {
        n,
        by: sender,
        height: ctx.env().height,
        text,
        marks,
    };
    NOTES.put(ctx, &(page, row.thread, n), &note);
    row.notes += 1;
    row.resolved = false;
    THREADS.put(ctx, &(page, !row.thread), &row);
    let id = format!("{page}.{}.{n}", row.thread);
    tell_mentioned(ctx, sender, NOTE, id, &note.marks);
    n
}

fn discussion_of(ctx: &QueryCtx, page: PageId, block: BlockId) -> Result<Option<u64>, Error> {
    Ok(ON_BLOCK
        .range_of(ctx, &(page, block), &PageRequest::first(1))?
        .items
        .first()
        .map(|(_, _, newest)| !newest))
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
    let thread = match discussion_of(ctx, page, block)? {
        Some(thread) => {
            let row = thread_row(ctx, page, thread)?;
            add_note(ctx, page, row, sender, text, marks);
            thread
        }
        None => open_discussion(ctx, page, block, sender, text, marks)?,
    };
    ctx.set_return_data(abi::encode(&thread));
    Ok(())
}

fn open_discussion(
    ctx: &ExecCtx,
    page: PageId,
    block: BlockId,
    sender: AccountNumber,
    text: String,
    marks: Vec<Marked>,
) -> Result<u64, Error> {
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
    Ok(thread)
}

pub(crate) fn reply(
    ctx: &ExecCtx,
    page: PageId,
    thread: u64,
    text: String,
    marks: Vec<Marked>,
) -> Result<(), Error> {
    let (sender, _) = editor(ctx, page)?;
    let row = thread_row(ctx, page, thread)?;
    text::marks_fit(&text, &marks).map_err(misfit)?;
    let n = add_note(ctx, page, row, sender, text, marks);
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
