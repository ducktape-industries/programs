//! A streaming reply as rows that grow with it: the thread's [`Partial`] keeps each said block
//! without its text, and the text each event adds is a piece of its own, written once. An event
//! folds into that head alone unless it changes more than the forming block's text.
use ::program::{Error, ExecCtx, QueryCtx};

use crate::state::{PARTIALS, PIECES};
use crate::{Event, Flow, Forming, Partial, Said};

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
) -> Result<(), Error> {
    let whole = PARTIALS
        .get(ctx, &thread)?
        .is_some_and(|head| head.said.iter().any(|said| !text(said).is_empty()));
    let mut head = after.clone();
    for (at, said) in head.said.iter_mut().enumerate() {
        let now = std::mem::take(text_mut(said));
        let block = at as u64;
        let was = before.said.get(at).map(text).filter(|_| !whole);
        match was.and_then(|was| now.strip_prefix(was)) {
            Some("") => {}
            Some(grown) => PIECES.put(ctx, &(thread, block, seq), &grown.to_owned()),
            None => {
                forget(ctx, thread, block)?;
                if !now.is_empty() {
                    PIECES.put(ctx, &(thread, block, seq), &now);
                }
            }
        }
    }
    for at in head.said.len()..before.said.len() {
        forget(ctx, thread, at as u64)?;
    }
    PARTIALS.put(ctx, &thread, &head);
    Ok(())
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
