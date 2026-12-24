//! Each author's newest message in a timeline and in a thread, one row an author: what is newest
//! for a reader who blocks someone is found past one row for each account they block, and who last
//! spoke somewhere is read with none of its messages.
use ::program::{Error, ExecCtx, QueryCtx};
use store::PageRequest;

use crate::blocked::Blocker;
use crate::state::{ROOTS, SPOKEN, SPOKEN_BY_TIP, newest_first, stored};
use crate::{AccountNumber, MsgRow, Speaker, Speakers};

/// The newest message its reader is shown, and who said it.
pub(crate) struct Newest {
    pub(crate) seq: u64,
    pub(crate) author: Option<AccountNumber>,
}

pub(crate) fn noted(ctx: &ExecCtx, row: &MsgRow, in_timeline: bool) -> Result<(), Error> {
    let timeline = (row.thread.is_none() || in_timeline).then_some(None);
    let thread = row.thread.map(Some);
    let author = row.author.account();
    for discussion in timeline.into_iter().chain(thread) {
        let key = (row.root_key.clone(), discussion, author);
        let was = SPOKEN.get(ctx, &key)?;
        if was.is_some_and(|was| was >= row.seq) {
            continue;
        }
        let by_tip = |seq| (row.root_key.clone(), discussion, newest_first(seq), author);
        if let Some(was) = was {
            SPOKEN_BY_TIP.remove(ctx, &by_tip(was));
        }
        SPOKEN.put(ctx, &key, &row.seq);
        SPOKEN_BY_TIP.insert(ctx, &by_tip(row.seq));
    }
    Ok(())
}

pub(crate) fn speakers(
    ctx: &QueryCtx,
    (root_key, thread): (&str, Option<u64>),
    page: &PageRequest,
) -> Result<Speakers, Error> {
    let opened = match thread {
        Some(root) => Some(root),
        None => {
            let said = ROOTS.prefix_of(&root_key.to_owned());
            let oldest = ROOTS.scan(ctx, said.reverse().limit(1))?;
            oldest.first().map(|(_, tip)| newest_first(*tip))
        }
    };
    let speakers = SPOKEN_BY_TIP.range_of(ctx, &(root_key.to_owned(), thread), page)?;
    Ok(Speakers {
        opened,
        speakers: speakers.map(|(_, _, tip, account)| Speaker {
            account,
            seq: newest_first(tip),
        }),
    })
}

/// The message a thread opens with, for a reader shown no reply in it: it is said in the timeline
/// and counts as unread in its own thread.
pub(crate) fn first_shown(
    ctx: &QueryCtx,
    blocker: Option<&mut Blocker>,
    (root_key, thread): (&str, Option<u64>),
) -> Result<Option<Newest>, Error> {
    let Some(first) = thread else {
        return Ok(None);
    };
    let Some(row) = stored(ctx, &(root_key.to_owned(), first))? else {
        return Ok(None);
    };
    let author = row.author.account();
    let hidden = match blocker {
        Some(blocker) => blocker.blocks(ctx, author)?,
        None => false,
    };
    Ok((!hidden).then_some(Newest { seq: first, author }))
}

pub(crate) fn newest_shown(
    ctx: &QueryCtx,
    blocker: Option<&mut Blocker>,
    (root_key, thread): (&str, Option<u64>),
    newest: u64,
) -> Result<Option<Newest>, Error> {
    let Some(row) = stored(ctx, &(root_key.to_owned(), newest))? else {
        return Ok(None);
    };
    let author = row.author.account();
    let newest = Newest {
        seq: newest,
        author,
    };
    let Some(blocker) = blocker else {
        return Ok(Some(newest));
    };
    if !blocker.blocks(ctx, author)? {
        return Ok(Some(newest));
    }
    let head = (root_key.to_owned(), thread);
    let mut page = PageRequest::default();
    loop {
        let spoken = SPOKEN_BY_TIP.range_of(ctx, &head, &page)?;
        blocker.judge(ctx, spoken.items.iter().filter_map(|row| row.3))?;
        for (_, _, tip, author) in spoken.items {
            if !blocker.blocks(ctx, author)? {
                let seq = newest_first(tip);
                return Ok(Some(Newest { seq, author }));
            }
        }
        match spoken.next {
            Some(next) => page.after = Some(next),
            None => return Ok(None),
        }
    }
}
