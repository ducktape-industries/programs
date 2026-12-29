//! What a carrier says and the mails it brings, kept once under their threads: the thread a letter
//! of ours named, else the one that holds a mail it refers to, else a new one.
use std::collections::BTreeMap;

use ::program::{BlobId, Error, ExecCtx, QueryCtx, Scheme, invalid, not_found};
use ::program::{unauthorized, wrong_state};
use abi::open::{Later, Open};

use crate::closing::{is_closed, known_by, nothing};
use crate::later::{self, PAGE};
use crate::mailboxes::{carrier_of, found, now, read_by_the_sender, row, takes_mail_under};
use crate::state::{
    DELETED, KEPT, LISTED, MAILS, NEXT_MAIL, ON_THEIR_WAY, READING, SEEN, TAGGED, THREAD_OF,
    THREADS, ThreadRow,
};
use crate::{
    AccountNumber, BODY, ENVELOPE, ID, LARGEST, Mail, MailId, MailboxId, PART, PageRequest,
    PageResponse, Place, REFERS, SAID, Said, Sealed, Signed, Statement, Tag, Thread, ThreadId, Way,
};
use crate::{address, ending, letters, mailboxes, names, notices};

const SEAL: u64 = 16;
/// A content key wrapped with HPKE over X-Wing: the encapsulated key, 32 bytes and their tag.
pub(crate) const WRAPPED: usize = 1120 + 32 + 16;

fn shelf(archived: bool) -> u8 {
    u8::from(archived)
}

pub(crate) fn newest_first(mail: MailId) -> u64 {
    u64::MAX - mail
}

/// A thread by its number: none once it was deleted or its address closed, whose mails are cleared over
/// later runs.
pub(crate) fn standing(ctx: &QueryCtx, thread: ThreadId) -> Result<Option<ThreadRow>, Error> {
    let Some(row) = THREADS.get(ctx, &thread)? else {
        return Ok(None);
    };
    Ok((!is_closed(ctx, row.mailbox)?).then_some(row))
}

/// A mail by its number, while its thread stands.
pub(crate) fn mail(ctx: &QueryCtx, mail: MailId) -> Result<Option<Mail>, Error> {
    let Some(thread) = THREAD_OF.get(ctx, &mail)? else {
        return Ok(None);
    };
    match standing(ctx, thread)?.is_some() {
        true => MAILS.get(ctx, &(thread, mail)),
        false => Ok(None),
    }
}

pub(crate) fn kept(ctx: &QueryCtx, id: MailId) -> Result<Mail, Error> {
    mail(ctx, id)?.ok_or_else(|| not_found(format!("there is no mail {id}")))
}

pub(crate) fn thread(ctx: &QueryCtx, thread: ThreadId) -> Result<ThreadRow, Error> {
    standing(ctx, thread)?.ok_or_else(|| not_found(format!("there is no thread {thread}")))
}

/// Where a thread is listed: under its mailbox, and under the ending's that one appeared under.
fn listed_at(ctx: &QueryCtx, row: &ThreadRow) -> Result<Vec<(MailboxId, u8, u64)>, Error> {
    let under = [Some(row.mailbox), names::within(ctx, row.mailbox)?];
    let at = |mailbox| (mailbox, shelf(row.archived), newest_first(row.newest));
    Ok(under.into_iter().flatten().map(at).collect())
}

fn put_thread(
    ctx: &ExecCtx,
    id: ThreadId,
    before: Option<&ThreadRow>,
    now: &ThreadRow,
) -> Result<(), Error> {
    if let Some(before) = before {
        unlist(ctx, before)?;
    }
    THREADS.put(ctx, &id, now);
    list(ctx, id)
}

pub(crate) fn list(ctx: &ExecCtx, id: ThreadId) -> Result<(), Error> {
    let Some(row) = THREADS.get(ctx, &id)? else {
        return Ok(());
    };
    for at in listed_at(ctx, &row)? {
        LISTED.put(ctx, &at, &id);
    }
    Ok(())
}

fn unlist(ctx: &ExecCtx, row: &ThreadRow) -> Result<(), Error> {
    for at in listed_at(ctx, row)? {
        LISTED.remove(ctx, &at);
    }
    Ok(())
}

fn line(thread: ThreadId, mail: MailId) -> Vec<u8> {
    format!("{BODY}/{thread}/{mail}/").into_bytes()
}

fn part_length(ctx: &QueryCtx, part: BlobId) -> Result<u64, Error> {
    let named = || abi::hex(part.digest());
    let held = ctx.blob_stat(part);
    let held = held.ok_or_else(|| not_found(format!("the network holds no blob {}", named())))?;
    match held.kind == BODY {
        true => Ok(held.len),
        false => Err(invalid(format!(
            "blob {} is of kind {}, not {BODY}",
            named(),
            held.kind
        ))),
    }
}

fn well_sealed(ctx: &QueryCtx, sealed: &Sealed) -> Result<(), Error> {
    if sealed.content.len() != WRAPPED {
        return Err(invalid(format!("a wrapped content key is {WRAPPED} bytes")));
    }
    if sealed.envelope.len() > ENVELOPE {
        return Err(invalid(format!(
            "a sealed envelope takes at most {ENVELOPE} bytes: name fewer of those it went to"
        )));
    }
    if sealed.size > LARGEST {
        return Err(invalid(format!(
            "a mail of {} bytes is larger than mail servers outside take: {LARGEST} at most",
            sealed.size
        )));
    }
    let mut left = sealed.size;
    for part in &sealed.body {
        let holds = left.min(PART as u64);
        let is_whole = holds > 0 && part_length(ctx, *part)? == holds + SEAL;
        if !is_whole {
            return Err(invalid(format!(
                "blob {} is no part of a body of {} bytes: each part but the last holds {PART}",
                abi::hex(part.digest()),
                sealed.size
            )));
        }
        left -= holds;
    }
    match left == 0 {
        true => Ok(()),
        false => Err(invalid(format!("the body lacks its last {left} bytes"))),
    }
}

/// Keeps a mail whose id was not kept before.
pub(crate) fn keep(
    ctx: &ExecCtx,
    address: &str,
    mailbox: MailboxId,
    thread: Option<ThreadId>,
    way: Way,
    sealed: Sealed,
) -> Result<Mail, Error> {
    well_sealed(ctx, &sealed)?;
    let id = NEXT_MAIL.get(ctx)?.unwrap_or(1);
    NEXT_MAIL.put(ctx, &(id + 1));
    KEPT.put(ctx, &(known_by(ctx, address, mailbox)?, sealed.id), &id);
    let thread = thread.unwrap_or(id);
    for (at, part) in sealed.body.iter().enumerate() {
        let mut line = line(thread, id);
        line.extend(at.to_string().into_bytes());
        ctx.blob_hold_on(*part, line)?;
    }
    let came = way == Way::In;
    let mail = Mail {
        id,
        mailbox,
        thread,
        way,
        kept: now(ctx),
        sealed,
    };
    THREAD_OF.put(ctx, &id, &thread);
    MAILS.put(ctx, &(thread, id), &mail);
    let before = THREADS.get(ctx, &thread)?;
    let mut row = before.clone().unwrap_or(ThreadRow {
        mailbox,
        mails: 0,
        archived: false,
        newest: id,
        newest_in: None,
        newest_out: None,
        reported: 0,
    });
    row.mails += 1;
    row.archived = false;
    row.newest = id;
    match came {
        true => row.newest_in = Some(id),
        false => row.newest_out = Some(id),
    }
    put_thread(ctx, thread, before.as_ref(), &row)?;
    names::moved(ctx, &mail)?;
    Ok(mail)
}

fn standing_thread(
    ctx: &QueryCtx,
    mailbox: MailboxId,
    named: Option<ThreadId>,
) -> Result<Option<ThreadId>, Error> {
    let Some(thread) = named else {
        return Ok(None);
    };
    let row = THREADS.get(ctx, &thread)?;
    Ok(row.filter(|row| row.mailbox == mailbox).map(|_| thread))
}

fn placed(ctx: &QueryCtx, mailbox: MailboxId, place: &Place) -> Result<Option<ThreadId>, Error> {
    if let Some(thread) = standing_thread(ctx, mailbox, place.thread)? {
        return Ok(Some(thread));
    }
    for tag in place.refers.iter().take(REFERS) {
        let named = TAGGED.get(ctx, &(mailbox, *tag))?;
        if let Some(thread) = standing_thread(ctx, mailbox, named)? {
            return Ok(Some(thread));
        }
    }
    Ok(None)
}

pub(crate) fn tag(
    ctx: &ExecCtx,
    mailbox: MailboxId,
    tag: Option<Tag>,
    thread: ThreadId,
) -> Result<(), Error> {
    let Some(tag) = tag else {
        return Ok(());
    };
    let at = (mailbox, tag);
    let named = TAGGED.get(ctx, &at)?;
    if standing_thread(ctx, mailbox, named)?.is_none() {
        TAGGED.put(ctx, &at, &thread);
    }
    Ok(())
}

/// The mail that a sealed id was kept as at an address, as long ago as any was.
pub(crate) fn kept_as(
    ctx: &QueryCtx,
    address: &str,
    mailbox: MailboxId,
    id: [u8; ID],
) -> Result<Option<MailId>, Error> {
    KEPT.get(ctx, &(known_by(ctx, address, mailbox)?, id))
}

/// The same of a mailbox by its number, which a closed one has no mail under.
pub(crate) fn kept_under(
    ctx: &QueryCtx,
    mailbox: MailboxId,
    id: [u8; ID],
) -> Result<Option<MailId>, Error> {
    match found(ctx, mailbox)? {
        Some(row) => kept_as(ctx, &row.address, mailbox, id),
        None => Ok(None),
    }
}

/// Whether a mail that came was not kept yet, and is sealed to the key of the mailbox that takes it.
fn is_new(ctx: &QueryCtx, address: &str, taker: MailboxId, sealed: &Sealed) -> Result<bool, Error> {
    if kept_as(ctx, address, taker, sealed.id)?.is_some() {
        return Ok(false);
    }
    takes_mail_under(ctx, &row(ctx, taker)?, sealed.key)?;
    Ok(true)
}

fn taker_of(ctx: &QueryCtx, written: &str) -> Result<MailboxId, Error> {
    if address(written).as_deref() != Some(written) {
        return Err(invalid(format!(
            "{written:?} is no address as its mail is sealed: write it in lower case"
        )));
    }
    names::taker(ctx, written)?.ok_or_else(|| not_found(format!("nobody takes mail to {written}")))
}

/// The address of the mailbox a `Came` names. One that takes mail to every address with its ending refuses it: the mail is
/// sealed to one of those, `Came` does not say which, and nobody could open it.
fn named(ctx: &QueryCtx, mailbox: MailboxId) -> Result<String, Error> {
    let address = row(ctx, mailbox)?.address;
    match ending(&address) == Some(address.as_str()) {
        true => Err(wrong_state(format!(
            "the carrier of {address} is from before endings and does not say which address a mail came to: put it up again"
        ))),
        false => Ok(address),
    }
}

fn came(
    ctx: &ExecCtx,
    address: &str,
    mailbox: MailboxId,
    sealed: Sealed,
    place: &Place,
) -> Result<(), Error> {
    let thread = placed(ctx, mailbox, place)?;
    let mail = keep(ctx, address, mailbox, thread, Way::In, sealed)?;
    tag(ctx, mailbox, place.own, mail.thread)?;
    notices::told(ctx, mail.thread, notices::Moved::NewMail)
}

fn address_of(ctx: &QueryCtx, said: &Said) -> Result<String, Error> {
    let mailbox = match said {
        Said::CameTo { address, .. } => return Ok(address.clone()),
        Said::Came { mailbox, .. } => *mailbox,
        Said::Took { mail, .. } | Said::Went { mail, .. } => kept(ctx, *mail)?.mailbox,
    };
    Ok(row(ctx, mailbox)?.address)
}

fn said_by_its_carrier(ctx: &QueryCtx, signed: &Signed) -> Result<Said, Error> {
    let statement: Statement = abi::decode(&signed.statement)
        .map_err(|fault| invalid(format!("a carrier's statement: {}", fault.sentence)))?;
    let env = ctx.env();
    let is_to_us = statement.network == env.chain_id && statement.program == env.program.as_str();
    if !is_to_us {
        return Err(invalid("the statement is to another network or program"));
    }
    let address = address_of(ctx, &statement.said)?;
    let carrier = carrier_of(ctx, &address)?;
    let is_the_carriers = ctx.verify(
        Scheme::Ed25519,
        carrier.signs,
        SAID,
        signed.statement.clone(),
        signed.signature.clone(),
    )?;
    match is_the_carriers {
        true => Ok(statement.said),
        false => Err(unauthorized(format!(
            "the carrier of {} did not sign this",
            carrier.domain
        ))),
    }
}

pub(crate) fn wanted(ctx: &QueryCtx, signed: &Signed) -> Result<bool, Error> {
    match said_by_its_carrier(ctx, signed)? {
        Said::Came {
            mailbox, sealed, ..
        } => is_new(ctx, &named(ctx, mailbox)?, mailbox, &sealed),
        Said::CameTo {
            address, sealed, ..
        } => is_new(ctx, &address, taker_of(ctx, &address)?, &sealed),
        Said::Took { mail, attempt } => letters::taken_next(ctx, mail, attempt).map(|_| true),
        Said::Went { mail, attempt, .. } => letters::ends_next(ctx, mail, attempt).map(|_| true),
    }
}

pub(crate) fn said(ctx: &ExecCtx, signed: &Signed) -> Result<(), Error> {
    match said_by_its_carrier(ctx, signed)? {
        Said::Came {
            mailbox,
            sealed,
            place,
        } => {
            let address = named(ctx, mailbox)?;
            match is_new(ctx, &address, mailbox, &sealed)? {
                true => came(ctx, &address, mailbox, sealed, &place),
                false => Ok(()),
            }
        }
        Said::CameTo {
            address,
            sealed,
            place,
        } => {
            let taker = taker_of(ctx, &address)?;
            match is_new(ctx, &address, taker, &sealed)? {
                true => {
                    let mailbox = names::of(ctx, &address, taker)?;
                    came(ctx, &address, mailbox, sealed, &place)
                }
                false => Ok(()),
            }
        }
        Said::Took { mail, attempt } => letters::took(ctx, mail, attempt),
        Said::Went { mail, attempt, how } => letters::went(ctx, mail, attempt, how),
    }
}

pub(crate) fn archive(ctx: &ExecCtx, id: ThreadId, archived: bool) -> Result<(), Error> {
    let before = thread(ctx, id)?;
    read_by_the_sender(ctx, before.mailbox)?;
    let row = ThreadRow {
        archived,
        ..before.clone()
    };
    put_thread(ctx, id, Some(&before), &row)?;
    notices::told(ctx, id, notices::Moved::Same)
}

pub(crate) fn delete(ctx: &ExecCtx, id: ThreadId) -> Result<(), Error> {
    let row = thread(ctx, id)?;
    read_by_the_sender(ctx, row.mailbox)?;
    take_out(ctx, id, &row)?;
    later::go_on(ctx)
}

/// Takes a thread out of its mailbox with the first page of its mails; the others go in later runs.
pub(crate) fn take_out(ctx: &ExecCtx, id: ThreadId, row: &ThreadRow) -> Result<(), Error> {
    notices::withdrawn(ctx, id, row)?;
    unlist(ctx, row)?;
    THREADS.remove(ctx, &id);
    DELETED.insert(ctx, &id);
    clear(ctx, id)
}

/// Clears a page of a deleted thread's mails, whose sealed bodies go with them.
pub(crate) fn clear(ctx: &ExecCtx, id: ThreadId) -> Result<(), Error> {
    let page = MAILS.scan(ctx, MAILS.prefix_of(&id).limit(PAGE))?;
    for ((_, mail), _) in &page {
        MAILS.remove(ctx, &(id, *mail));
        THREAD_OF.remove(ctx, mail);
        ON_THEIR_WAY.remove(ctx, mail);
        ctx.blob_release_lines(line(id, *mail));
    }
    let has_more = page.len() as u64 == PAGE;
    if has_more {
        return Ok(());
    }
    for (seen, _) in SEEN.scan(ctx, SEEN.prefix_of(&id))? {
        SEEN.remove(ctx, &seen);
    }
    DELETED.remove(ctx, &id);
    Ok(())
}

pub(crate) fn seen(ctx: &ExecCtx, id: ThreadId, mail: MailId) -> Result<(), Error> {
    let row = thread(ctx, id)?;
    let (account, _) = read_by_the_sender(ctx, row.mailbox)?;
    if !MAILS.has(ctx, &(id, mail)) {
        return Err(not_found(format!("thread {id} holds no mail {mail}")));
    }
    let at = (id, account);
    let already = SEEN.get(ctx, &at)?;
    if already >= Some(mail) {
        return Ok(());
    }
    SEEN.put(ctx, &at, &mail);
    notices::told(ctx, id, notices::Moved::Same)
}

pub(crate) fn seen_by(
    ctx: &QueryCtx,
    mailbox: MailboxId,
    thread: ThreadId,
    reader: AccountNumber,
) -> Result<Option<MailId>, Error> {
    let before = READING.get(ctx, &(reader, names::home(ctx, mailbox)?))?;
    Ok(SEEN.get(ctx, &(thread, reader))?.max(before))
}

pub(crate) fn threads(
    ctx: &QueryCtx,
    mailbox: MailboxId,
    archived: bool,
    reader: AccountNumber,
    page: &PageRequest,
) -> Result<PageResponse<Open<Thread>>, Error> {
    if is_closed(ctx, mailbox)? {
        return Ok(nothing(ctx));
    }
    let listed = LISTED.range_of(ctx, &(mailbox, shelf(archived)), page)?;
    those_standing(ctx, listed.map(|(_, id)| id), reader)
}

/// An ending's list holds the threads of an address closed under it until they are cleared.
fn those_standing(
    ctx: &QueryCtx,
    listed: PageResponse<ThreadId>,
    reader: AccountNumber,
) -> Result<PageResponse<Open<Thread>>, Error> {
    let read = listed.try_map(|id| shown(ctx, id, reader))?;
    Ok(read.filter_map(|thread| thread))
}

/// The first thread of a mailbox's inbox or archive after `after`, with where it is listed.
fn listed_after(
    ctx: &QueryCtx,
    mailbox: MailboxId,
    shelf: u8,
    after: Option<u64>,
) -> Result<Option<(u64, ThreadId)>, Error> {
    let mut rest = LISTED.prefix_of(&(mailbox, shelf)).limit(1);
    if let Some(after) = after {
        rest = rest.after(LISTED.key(&(mailbox, shelf, after)));
    }
    let first = LISTED.scan(ctx, rest)?.pop();
    Ok(first.map(|((_, _, at), thread)| (at, thread)))
}

/// The threads of every address an account reads as one list. A thread's place in its own list is its
/// newest mail, which no other thread has, so it is its place in this one too.
pub(crate) fn threads_of_all(
    ctx: &QueryCtx,
    archived: bool,
    reader: AccountNumber,
    page: &PageRequest,
) -> Result<PageResponse<Open<Thread>>, Error> {
    let shelf = shelf(archived);
    let listing = page.listing(ctx, PageRequest::scope_of(&(READING.key(&reader), shelf)))?;
    let after = listing.after().map(|after| {
        <[u8; 8]>::try_from(after)
            .map(u64::from_be_bytes)
            .map_err(|_| invalid("a cursor of this list is 8 bytes"))
    });
    let after = after.transpose()?;
    let mut firsts = BTreeMap::new();
    for ((_, mailbox), _) in READING.scan(ctx, READING.prefix_of(&reader))? {
        if let Some((at, thread)) = listed_after(ctx, mailbox, shelf, after)? {
            firsts.insert(at, (mailbox, thread));
        }
    }
    let mut listed = Vec::new();
    while let Some((at, (mailbox, thread))) = firsts.pop_first() {
        listed.push((at.to_be_bytes().to_vec(), thread));
        if listed.len() as u64 > listing.limit() {
            break;
        }
        if let Some((next, thread)) = listed_after(ctx, mailbox, shelf, Some(at))? {
            firsts.insert(next, (mailbox, thread));
        }
    }
    those_standing(ctx, listing.reply(listed), reader)
}

pub(crate) fn shown(
    ctx: &QueryCtx,
    id: ThreadId,
    reader: AccountNumber,
) -> Result<Option<Open<Thread>>, Error> {
    let row = standing(ctx, id)?;
    row.map(|row| read_by(ctx, id, row, reader)).transpose()
}

fn read_by(
    ctx: &QueryCtx,
    id: ThreadId,
    row: ThreadRow,
    reader: AccountNumber,
) -> Result<Open<Thread>, Error> {
    Ok(Open::from(Thread {
        id,
        mailbox: row.mailbox,
        mails: row.mails,
        archived: row.archived,
        newest: kept(ctx, row.newest)?,
        newest_in: row.newest_in,
        seen: seen_by(ctx, row.mailbox, id, reader)?,
        address: Later(mailboxes::row(ctx, row.mailbox)?.address),
        within: Later(names::within(ctx, row.mailbox)?),
    }))
}

pub(crate) fn of_thread(
    ctx: &QueryCtx,
    thread: ThreadId,
    page: &PageRequest,
) -> Result<PageResponse<Open<Mail>>, Error> {
    self::thread(ctx, thread)?;
    let mails = MAILS.range_of(ctx, &thread, page)?;
    Ok(mails.map(|(_, mail)| Open::from(mail)))
}

pub(crate) const fn is_wrapped(content_key: &[u8]) -> bool {
    content_key.len() == WRAPPED
}
