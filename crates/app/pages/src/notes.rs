//! Each page's comment threads: one discussion on a block with its notes in order, the accounts
//! that follow a page's discussions, and every account a note, a version or a block tells through
//! attribution.
use std::collections::BTreeSet;

use ::program::{AccountNumber, Error, ExecCtx, QueryCtx, Reply, corrupt, not_found, wrong_state};
use attribution::{Actor, Object, Placed, Reason, Relation, Update};
use store::{PageRequest, PageResponse};

use crate::rules::{editor, misfit};
use crate::state::{
    ANSWERED, BLOCKS, FOLLOWERS, KEPT_NOTES, NOTES, ON_BLOCK, RESOLVABLE_THREADS, RESOLVED, THREADS,
};
use crate::{BlockId, Marked, Note, PageId, Style, Thread, Threaded, attributed, text};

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

pub fn mentioned_in_order(marks: &[Marked]) -> Vec<AccountNumber> {
    let mut by_start: Vec<&Marked> = marks.iter().collect();
    by_start.sort_by_key(|marked| marked.start);
    let mut order = Vec::new();
    for marked in by_start {
        let Style::Mention(id) = &marked.style else {
            continue;
        };
        let Some(account) = account_of(id) else {
            continue;
        };
        if !order.contains(&account) {
            order.push(account);
        }
    }
    order
}

fn mentions(recipients: impl IntoIterator<Item = AccountNumber>) -> Vec<Relation> {
    recipients
        .into_iter()
        .map(|recipient| Relation {
            recipient,
            reason: Reason::Mention,
            detail: Vec::new(),
        })
        .collect()
}

fn attribute(
    ctx: &ExecCtx,
    sender: AccountNumber,
    object: Object,
    revision: u64,
    relations: Vec<Relation>,
) {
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
    attribute(ctx, sender, object, 1, mentions(recipients));
}

/// Why a note tells an account.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Told {
    /// The note mentions it.
    Mentioned,
    /// The note answers it.
    Answered,
    /// It follows the page's discussions.
    Following,
}

/// The note before a new one in its thread: its writer, and whom it was said to when pages kept it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Previous {
    pub by: AccountNumber,
    pub said_to: Option<Vec<AccountNumber>>,
}

pub fn thread_key(page: PageId, thread: u64) -> String {
    format!("{page}.{thread}")
}

pub fn said_to(
    creator: AccountNumber,
    sender: AccountNumber,
    mentioned: &[AccountNumber],
    previous: Option<&Previous>,
) -> Vec<AccountNumber> {
    let others: Vec<AccountNumber> = mentioned
        .iter()
        .copied()
        .filter(|account| *account != sender)
        .collect();
    if !others.is_empty() {
        return others;
    }
    let answered = match previous {
        None => vec![creator],
        Some(previous) if previous.by != sender => vec![previous.by],
        Some(previous) => previous.said_to.clone().unwrap_or_else(|| vec![creator]),
    };
    answered
        .into_iter()
        .filter(|account| *account != sender)
        .collect()
}

pub fn told_of_note(
    creator: AccountNumber,
    sender: AccountNumber,
    marks: &[Marked],
    previous: Option<&Previous>,
    followers: &[AccountNumber],
) -> Vec<(AccountNumber, Told)> {
    let mentioned = mentioned_in_order(marks);
    let answered = said_to(creator, sender, &mentioned, previous);
    let everyone = mentioned
        .iter()
        .chain(&answered)
        .chain(std::iter::once(&creator))
        .chain(followers)
        .copied();
    let mut told: Vec<(AccountNumber, Told)> = Vec::new();
    for account in everyone {
        let already = told.iter().any(|(earlier, _)| *earlier == account);
        let left_out = account == sender || already;
        if left_out {
            continue;
        }
        let why = match (mentioned.contains(&account), answered.contains(&account)) {
            (true, _) => Told::Mentioned,
            (false, true) => Told::Answered,
            (false, false) => Told::Following,
        };
        told.push((account, why));
    }
    told
}

fn reason_of(told: Told) -> Reason {
    match told {
        Told::Mentioned => Reason::Mention,
        Told::Answered => Reason::Defined(attributed::ANSWER.into()),
        Told::Following => Reason::Defined(attributed::FOLLOW.into()),
    }
}

fn previous_note(ctx: &QueryCtx, page: PageId, row: &Thread) -> Result<Option<Previous>, Error> {
    let Some(n) = row.notes.checked_sub(1) else {
        return Ok(None);
    };
    let Some(note) = NOTES.get(ctx, &(page, row.thread, n))? else {
        return Ok(None);
    };
    let said_to = ANSWERED.get(ctx, &(page, row.thread))?;
    Ok(Some(Previous {
        by: note.by,
        said_to,
    }))
}

fn tell_note(
    ctx: &ExecCtx,
    (sender, creator): (AccountNumber, AccountNumber),
    (page, thread, n): (PageId, u64, u64),
    marks: &[Marked],
    previous: Option<&Previous>,
) -> Result<(), Error> {
    let followers: Vec<AccountNumber> = FOLLOWERS
        .scan(ctx, FOLLOWERS.prefix_of(&page))?
        .into_iter()
        .map(|(_, account)| account)
        .collect();
    let mentioned = mentioned_in_order(marks);
    ANSWERED.put(
        ctx,
        &(page, thread),
        &said_to(creator, sender, &mentioned, previous),
    );
    FOLLOWERS.insert(ctx, &(page, sender));
    for account in &mentioned {
        FOLLOWERS.insert(ctx, &(page, *account));
    }
    let told = told_of_note(creator, sender, marks, previous, &followers);
    if told.is_empty() {
        return Ok(());
    }
    let detail = abi::encode(&Placed {
        key: thread_key(page, thread),
        mentioned,
    });
    let relations = told
        .into_iter()
        .map(|(recipient, why)| Relation {
            recipient,
            reason: reason_of(why),
            detail: detail.clone(),
        })
        .collect();
    let object = Object {
        kind: NOTE.into(),
        id: format!("{page}.{thread}.{n}"),
    };
    attribute(ctx, sender, object, 1, relations);
    Ok(())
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
    attribute(ctx, sender, object, seq, mentions(relations));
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
    (sender, creator): (AccountNumber, AccountNumber),
    text: String,
    marks: Vec<Marked>,
) -> Result<u64, Error> {
    let previous = previous_note(ctx, page, &row)?;
    let n = row.notes;
    let note = Note {
        n,
        by: sender,
        height: ctx.env().height,
        time: Some(ctx.env().time),
        text,
        marks,
    };
    NOTES.put(ctx, &(page, row.thread, n), &note);
    row.notes += 1;
    THREADS.put(ctx, &(page, !row.thread), &row);
    RESOLVED.remove(ctx, &(page, row.thread));
    tell_note(
        ctx,
        (sender, creator),
        (page, row.thread, n),
        &note.marks,
        previous.as_ref(),
    )?;
    Ok(n)
}

fn threads_moved(ctx: &QueryCtx, page: PageId) -> Result<(), Error> {
    let unmoved = RESOLVABLE_THREADS.scan(ctx, RESOLVABLE_THREADS.prefix_of(&page).limit(1))?;
    match unmoved.is_empty() {
        true => Ok(()),
        false => Err(wrong_state(format!(
            "page {page}'s comment threads are not moved yet: MoveThreads moves them"
        ))),
    }
}

fn notes_moved(ctx: &QueryCtx, page: PageId) -> Result<(), Error> {
    let unmoved = KEPT_NOTES.scan(ctx, KEPT_NOTES.prefix_of(&page).limit(1))?;
    match unmoved.is_empty() {
        true => Ok(()),
        false => Err(wrong_state(format!(
            "page {page}'s comment notes are not moved yet: MoveNotes moves them"
        ))),
    }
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
    let (sender, page_row) = editor(ctx, page)?;
    threads_moved(ctx, page)?;
    notes_moved(ctx, page)?;
    if !BLOCKS.has(ctx, &(page, block)) {
        return Err(not_found(format!("page {page} has no block {block}")));
    }
    text::marks_fit(&text, &marks).map_err(misfit)?;
    let writers = (sender, page_row.by);
    let thread = match discussion_of(ctx, page, block)? {
        Some(thread) => {
            let row = thread_row(ctx, page, thread)?;
            add_note(ctx, page, row, writers, text, marks)?;
            thread
        }
        None => open_discussion(ctx, page, block, writers, text, marks)?,
    };
    ctx.set_return_data(abi::encode(&thread));
    Ok(())
}

fn open_discussion(
    ctx: &ExecCtx,
    page: PageId,
    block: BlockId,
    (sender, creator): (AccountNumber, AccountNumber),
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
        notes: 1,
    };
    THREADS.put(ctx, &(page, !thread), &row);
    ON_BLOCK.insert(ctx, &(page, block, !thread));
    let note = Note {
        n: 0,
        by: sender,
        height,
        time: Some(ctx.env().time),
        text,
        marks,
    };
    NOTES.put(ctx, &(page, thread, 0), &note);
    tell_note(ctx, (sender, creator), (page, thread, 0), &note.marks, None)?;
    Ok(thread)
}

pub(crate) fn reply(
    ctx: &ExecCtx,
    page: PageId,
    thread: u64,
    text: String,
    marks: Vec<Marked>,
) -> Result<(), Error> {
    let (sender, page_row) = editor(ctx, page)?;
    threads_moved(ctx, page)?;
    notes_moved(ctx, page)?;
    let row = thread_row(ctx, page, thread)?;
    text::marks_fit(&text, &marks).map_err(misfit)?;
    let n = add_note(ctx, page, row, (sender, page_row.by), text, marks)?;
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
    threads_moved(ctx, page)?;
    thread_row(ctx, page, thread)?;
    match resolved {
        true => RESOLVED.insert(ctx, &(page, thread)),
        false => RESOLVED.remove(ctx, &(page, thread)),
    }
    Ok(())
}

pub(crate) fn move_threads(ctx: &ExecCtx, list: PageRequest) -> Result<(), Error> {
    let walked = RESOLVABLE_THREADS.range(ctx, &list)?;
    for (key, kept) in &walked.items {
        let row = Thread {
            thread: kept.thread,
            block: kept.block,
            by: kept.by,
            height: kept.height,
            notes: kept.notes,
        };
        THREADS.put(ctx, key, &row);
        if kept.resolved {
            RESOLVED.insert(ctx, &(key.0, kept.thread));
        }
        RESOLVABLE_THREADS.remove(ctx, key);
    }
    ctx.set_return_data(abi::encode(&walked.next));
    Ok(())
}

pub(crate) fn move_notes(ctx: &ExecCtx, list: PageRequest) -> Result<(), Error> {
    let walked = KEPT_NOTES.range(ctx, &list)?;
    for (key, kept) in walked.items {
        let note = Note {
            n: kept.n,
            by: kept.by,
            height: kept.height,
            time: None,
            text: kept.text,
            marks: kept.marks,
        };
        NOTES.put(ctx, &key, &note);
        KEPT_NOTES.remove(ctx, &key);
    }
    ctx.set_return_data(abi::encode(&walked.next));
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
    let resolved = RESOLVED.has(ctx, &(page, thread.thread));
    Ok(Threaded {
        thread,
        resolved,
        opening,
    })
}

pub(crate) fn threads(
    ctx: &QueryCtx,
    page: PageId,
    block: Option<BlockId>,
    list: &PageRequest,
) -> Result<PageResponse<Threaded>, Error> {
    notes_moved(ctx, page)?;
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
    notes_moved(ctx, page)?;
    Ok(NOTES
        .range_of(ctx, &(page, thread), list)?
        .map(|(_, note)| note))
}

pub(crate) fn followers(
    ctx: &QueryCtx,
    page: PageId,
    list: &PageRequest,
) -> Result<PageResponse<AccountNumber>, Error> {
    Ok(FOLLOWERS
        .range_of(ctx, &page, list)?
        .map(|(_, account)| account))
}
