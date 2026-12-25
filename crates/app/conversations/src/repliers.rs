//! Who replied in each thread: one row a person, of their first reply there, noted as each reply is
//! kept, so asking who a thread's people are reads them and not the thread. The replies kept before
//! are noted a page a run; until then the thread is read.
use std::collections::BTreeMap;

use ::program::{Error, ExecCtx, QueryCtx};
use store::{Indexed, Map, PageRequest};

use crate::reader::Reader;
use crate::state::{MESSAGES, REPLIES, RootKey, Seq, messages, place_of, seq_key};
use crate::{MsgRow, Principal};

pub const REPLIED: Map<(RootKey, Seq, Principal), Seq> = Map::new("replied/");
pub const NOTED: Indexed = Indexed::new("replied-noted");

fn root_replied_to(row: &MsgRow) -> Option<Seq> {
    row.thread.filter(|_| row.notice().is_none())
}

pub(crate) fn note(ctx: &ExecCtx, row: &MsgRow) -> Result<(), Error> {
    let Some(root) = root_replied_to(row) else {
        return Ok(());
    };
    let replier = (seq_key(&row.root_key), root, row.author.clone());
    let first = REPLIED.get(ctx, &replier)?;
    if first.is_none_or(|first| row.seq < first) {
        REPLIED.put(ctx, &replier, &row.seq);
    }
    Ok(())
}

pub(crate) fn note_page(ctx: &ExecCtx, limit: u64) -> Result<bool, Error> {
    NOTED.page(ctx, &MESSAGES, limit, |_, kept| note(ctx, &kept.row()))
}

pub(crate) fn of(
    ctx: &QueryCtx,
    reader: &Reader,
    root_key: &str,
    roots: Vec<Seq>,
) -> Result<Vec<(Seq, Vec<MsgRow>)>, Error> {
    let at = seq_key(root_key);
    let noted = NOTED.whole(ctx)?;
    let mut answered = Vec::new();
    for root in roots {
        let mut firsts = match noted {
            true => noted_firsts(ctx, &at, root)?,
            false => read_firsts(ctx, &at, root)?,
        };
        firsts.sort_unstable();
        let rows = at_their_places(ctx, &at, firsts)?;
        let rows = crate::blocked::shown(ctx, reader, rows, |row| row)?;
        answered.push((root, rows));
    }
    Ok(answered)
}

fn noted_firsts(ctx: &QueryCtx, at: &RootKey, root: Seq) -> Result<Vec<Seq>, Error> {
    let thread = REPLIED.prefix_of(&(at.clone(), root));
    let repliers = REPLIED.scan(ctx, thread)?;
    Ok(repliers.into_iter().map(|(_, first)| first).collect())
}

fn read_firsts(ctx: &QueryCtx, at: &RootKey, root: Seq) -> Result<Vec<Seq>, Error> {
    let thread = REPLIES.range_of(ctx, &(at.clone(), root), &PageRequest::every())?;
    let replies = thread.items.into_iter().map(|(_, _, seq)| seq).collect();
    let mut firsts = BTreeMap::new();
    for row in at_their_places(ctx, at, replies)? {
        if root_replied_to(&row).is_some() {
            firsts.entry(row.author).or_insert(row.seq);
        }
    }
    Ok(firsts.into_values().collect())
}

fn at_their_places(ctx: &QueryCtx, at: &str, seqs: Vec<Seq>) -> Result<Vec<MsgRow>, Error> {
    let keys = seqs
        .into_iter()
        .map(|seq| Ok((place_of(ctx, at, seq)?, seq)))
        .collect::<Result<Vec<_>, Error>>()?;
    messages(ctx, keys)
}
