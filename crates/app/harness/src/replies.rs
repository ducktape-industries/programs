//! A streaming reply as rows that grow with it: the thread's [`Partial`] keeps each said block
//! without its text, and the text each event adds is a piece of its own, written once. An event
//! folds into that head alone unless it changes more than the forming block's text.
use ::program::{Error, ExecCtx, QueryCtx};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use store::KeyCodec;

use crate::state::{PARTIALS, PIECES, REPLIES};
use crate::{Event, Flow, Forming, PageRequest, PageResponse, Partial, Said};

pub(crate) fn text(said: &Said) -> &str {
    match said {
        Said::Text(text)
        | Said::Thinking { text, .. }
        | Said::RedactedThinking(text)
        | Said::ServerToolResult(text)
        | Said::Cited { text, .. }
        | Said::ToolUse { input: text, .. }
        | Said::ServerToolUse { input: text, .. } => text,
    }
}

pub(crate) fn text_mut(said: &mut Said) -> &mut String {
    match said {
        Said::Text(text)
        | Said::Thinking { text, .. }
        | Said::RedactedThinking(text)
        | Said::ServerToolResult(text)
        | Said::Cited { text, .. }
        | Said::ToolUse { input: text, .. }
        | Said::ServerToolUse { input: text, .. } => text,
    }
}

pub(crate) fn read(ctx: &QueryCtx, thread: u64) -> Result<Option<Partial>, Error> {
    let Some(mut partial) = PARTIALS.get(ctx, &thread)? else {
        return Ok(None);
    };
    for ((_, block, _), piece) in PIECES.scan(ctx, PIECES.prefix_of(&thread))? {
        let at = usize::try_from(block).ok();
        if let Some(said) = at.and_then(|at| partial.said.get_mut(at)) {
            text_mut(said).push_str(&piece);
        }
    }
    Ok(Some(partial))
}

pub(crate) fn folded(
    ctx: &QueryCtx,
    thread: u64,
    events: &[Event],
) -> Result<Option<(Partial, Partial, usize)>, Error> {
    let event = &events[0];
    let Some(head) = PARTIALS.get(ctx, &thread)? else {
        return Ok(None);
    };
    let mut lean = crate::streams::fold(head.clone(), event);
    let mut used = 1;
    let head_holds_no_text = head.said.iter().all(|said| text(said).is_empty());
    let folds_into_the_head = head_holds_no_text && only_forming_grew(&head, &lean);
    if folds_into_the_head {
        let same_block = event.seq == head.next_seq
            && matches!(head.forming, Forming::Kept { .. })
            && lean.forming == head.forming
            && lean.said.len() == head.said.len();
        if same_block {
            for event in &events[1..] {
                if event.seq != lean.next_seq {
                    break;
                }
                let next = crate::streams::fold(lean.clone(), event);
                let keeps_block = next.forming == head.forming
                    && next.said.len() == head.said.len()
                    && only_forming_grew(&head, &next);
                if !keeps_block {
                    break;
                }
                lean = next;
                used += 1;
            }
        }
        return forming_text(ctx, thread, head, lean)
            .map(|(before, after)| Some((before, after, used)));
    }
    let Some(whole) = read(ctx, thread)? else {
        return Ok(None);
    };
    let after = crate::streams::fold(whole.clone(), event);
    Ok(Some((whole, after, used)))
}

pub(crate) fn only_forming_grew(before: &Partial, after: &Partial) -> bool {
    let open = after.flow == Flow::Open && after.stop == before.stop;
    let still_forming = match before.forming {
        Forming::Kept { .. } => after.forming == before.forming,
        Forming::Nothing | Forming::Skipped { .. } => true,
    };
    let last = before.said.len().checked_sub(1);
    let held = before.said.iter().enumerate().all(|(at, said)| {
        after.said.get(at).is_some_and(|now| {
            let mut shape = now.clone();
            text_mut(&mut shape).clear();
            &shape == said && (Some(at) == last || text(now).is_empty())
        })
    });
    open && still_forming && held
}

fn forming_text(
    ctx: &QueryCtx,
    thread: u64,
    mut before: Partial,
    mut after: Partial,
) -> Result<(Partial, Partial), Error> {
    let Forming::Kept { .. } = after.forming else {
        return Ok((before, after));
    };
    let Some(at) = after.said.len().checked_sub(1) else {
        return Ok((before, after));
    };
    let block = at as u64;
    let reads_forming_input = after.said.get(at).is_some_and(|said| {
        matches!(said, Said::ToolUse { name, .. } if crate::tools::find(name).is_some_and(|entry| entry.reads_forming_input))
    });
    let was_said = at < before.said.len();
    let reads_its_text = reads_forming_input && was_said;
    if !reads_its_text {
        return Ok((before, after));
    }
    let mut kept = String::new();
    for (_, piece) in PIECES.scan(ctx, PIECES.prefix_of(&(thread, block)))? {
        kept.push_str(&piece);
    }
    if let Some(said) = before.said.get_mut(at) {
        text_mut(said).push_str(&kept);
    }
    if let Some(said) = after.said.get_mut(at) {
        text_mut(said).insert_str(0, &kept);
    }
    Ok((before, after))
}

pub(crate) fn keep(
    ctx: &ExecCtx,
    thread: u64,
    seq: u64,
    before: &Partial,
    after: &Partial,
    restarted: bool,
) -> Result<(), Error> {
    if restarted {
        crate::public_activity::unformed(ctx, thread)?;
        begun(ctx, thread)?;
    }
    let whole = PARTIALS
        .get(ctx, &thread)?
        .is_some_and(|head| head.said.iter().any(|said| !text(said).is_empty()));
    let mut head = after.clone();
    let mut changed = Vec::new();
    for (at, said) in head.said.iter_mut().enumerate() {
        let now = std::mem::take(text_mut(said));
        let block = at as u64;
        let was = before.said.get(at).map(text).filter(|_| !whole);
        match was.and_then(|was| now.strip_prefix(was)) {
            Some("") => {}
            Some(grown) => {
                PIECES.put(ctx, &(thread, block, seq), &grown.to_owned());
                changed.push(block);
            }
            None => {
                forget(ctx, thread, block)?;
                if !now.is_empty() {
                    PIECES.put(ctx, &(thread, block, seq), &now);
                    changed.push(block);
                }
            }
        }
    }
    for at in head.said.len()..before.said.len() {
        forget(ctx, thread, at as u64)?;
    }
    PARTIALS.put(ctx, &thread, &head);
    crate::public_activity::wrote(ctx, thread, after, &changed)
}

fn forget(ctx: &ExecCtx, thread: u64, block: u64) -> Result<(), Error> {
    for (key, _) in PIECES.scan(ctx, PIECES.prefix_of(&(thread, block)))? {
        PIECES.remove(ctx, &key);
    }
    Ok(())
}

pub(crate) fn clear(ctx: &ExecCtx, thread: u64) -> Result<(), Error> {
    PARTIALS.remove(ctx, &thread);
    for (key, _) in PIECES.scan(ctx, PIECES.prefix_of(&thread))? {
        PIECES.remove(ctx, &key);
    }
    Ok(())
}

pub(crate) fn fresh(ctx: &ExecCtx, thread: u64, partial: &Partial) -> Result<(), Error> {
    clear(ctx, thread)?;
    crate::public_activity::unformed(ctx, thread)?;
    begun(ctx, thread)?;
    let empty = Partial {
        said: Vec::new(),
        ..partial.clone()
    };
    keep(
        ctx,
        thread,
        partial.next_seq.saturating_sub(1),
        &empty,
        partial,
        false,
    )
}

fn begun(ctx: &ExecCtx, thread: u64) -> Result<(), Error> {
    let number = REPLIES.get(ctx, &thread)?.unwrap_or(0);
    REPLIES.put(ctx, &thread, &(number + 1));
    Ok(())
}

pub(crate) fn block_text(ctx: &QueryCtx, thread: u64, block: u64) -> Result<String, Error> {
    let mut text = String::new();
    for (_, piece) in PIECES.scan(ctx, PIECES.prefix_of(&(thread, block)))? {
        text.push_str(&piece);
    }
    Ok(text)
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct PieceAt {
    pub reply: u64,
    pub seq: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Piece {
    pub block: u64,
    pub seq: u64,
    pub text: String,
    pub starts: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct PartialDelta {
    pub reply: u64,
    pub head: Partial,
    pub pieces: PageResponse<Piece>,
}

pub(crate) fn since(
    ctx: &QueryCtx,
    thread: u64,
    after: Option<PieceAt>,
    asked: &PageRequest,
) -> Result<Option<PartialDelta>, Error> {
    let Some(head) = PARTIALS.get(ctx, &thread)? else {
        return Ok(None);
    };
    let reply = REPLIES.get(ctx, &thread)?.unwrap_or(0);
    let seen = after.filter(|at| at.reply == reply).map(|at| at.seq);
    let scope = PageRequest::scope_of(&("partial-since", thread, reply, seen));
    let resumed = asked
        .open(&scope)?
        .and_then(|cursor| piece_of(&cursor.after));
    let listing = asked.listing(ctx, scope)?;
    let want = listing.limit().saturating_add(1);
    let mut rows = Vec::new();
    for block in 0..head.said.len() as u64 {
        let whole = PIECES.prefix_of(&(thread, block));
        let first = (PIECES.scan(ctx, whole.clone().limit(1))?.into_iter())
            .next()
            .map(|((_, _, seq), _)| seq);
        let from = match resumed {
            Some((at, _)) if block < at => continue,
            Some((at, seq)) if block == at => Some(seq),
            _ => seen,
        };
        let range = match from {
            Some(seq) => whole.after(PIECES.key(&(thread, block, seq))),
            None => whole,
        };
        let left = want.saturating_sub(rows.len() as u64);
        for ((_, _, seq), text) in PIECES.scan(ctx, range.limit(left))? {
            let starts = Some(seq) == first;
            let piece = Piece {
                block,
                seq,
                text,
                starts,
            };
            rows.push((PIECES.key(&(thread, block, seq)), piece));
        }
        if rows.len() as u64 >= want {
            break;
        }
    }
    Ok(Some(PartialDelta {
        reply,
        head,
        pieces: listing.reply(rows),
    }))
}

fn piece_of(key: &[u8]) -> Option<(u64, u64)> {
    let mut rest = key.strip_prefix(PIECES.key(&()).as_slice())?;
    let (_, block, seq) = <(u64, u64, u64)>::decode_key(&mut rest)?;
    Some((block, seq))
}

pub fn grown_partial(held: Option<&Partial>, head: &Partial, pieces: &[Piece]) -> Partial {
    let mut partial = head.clone();
    if let Some(held) = held {
        for (at, said) in partial.said.iter_mut().enumerate() {
            let kept = held.said.get(at).filter(|before| same_block(before, said));
            if let Some(before) = kept
                && text(said).is_empty()
            {
                text_mut(said).push_str(text(before));
            }
        }
    }
    for piece in pieces {
        let at = usize::try_from(piece.block).ok();
        let Some(said) = at.and_then(|at| partial.said.get_mut(at)) else {
            continue;
        };
        let kept = text_mut(said);
        if piece.starts {
            kept.clear();
        }
        kept.push_str(&piece.text);
    }
    partial
}

fn same_block(one: &Said, two: &Said) -> bool {
    let (mut one, mut two) = (one.clone(), two.clone());
    text_mut(&mut one).clear();
    text_mut(&mut two).clear();
    one == two
}
