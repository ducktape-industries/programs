//! What is said at a place, in short: how many messages were started there, who wrote last and what
//! the newest begins with, read off the index of what was started and no message beyond the last writers.
use ::program::{Error, QueryCtx};
use messaging_trait::{FirstLine, Gist, naming_mentions};

use crate::MsgRow;
use crate::blocked::Blocker;
use crate::reader::Reader;
use crate::state::stored;

pub(crate) fn of(
    ctx: &QueryCtx,
    reader: &Reader,
    root_key: &str,
    (count, writers): (u64, u64),
) -> Result<Gist, Error> {
    crate::carried::read(ctx, root_key, |ctx| {
        let started = crate::started::between(ctx, root_key, (0, None), count)?;
        let mut gist = Gist {
            count: started.len() as u64,
            ..Gist::default()
        };
        let mut blocker = Blocker::of(ctx, reader)?;
        for seq in started {
            let has_all_writers = gist.writers.len() as u64 >= writers;
            if has_all_writers & gist.newest.is_some() {
                break;
            }
            let Some(said) = stored(ctx, &(root_key.to_owned(), seq))? else {
                continue;
            };
            let is_blocked = match &mut blocker {
                Some(blocker) => blocker.blocks(ctx, said.author.account())?,
                None => false,
            };
            if is_blocked {
                continue;
            }
            let is_another = !gist.writers.contains(&said.author);
            if is_another & !has_all_writers {
                gist.writers.push(said.author.clone());
            }
            if gist.newest.is_none() {
                gist.newest = Some(first_line(ctx, said.row())?);
            }
        }
        Ok(gist)
    })
}

fn first_line(ctx: &QueryCtx, row: MsgRow) -> Result<FirstLine, Error> {
    let row = crate::voices::in_its_words(ctx, row)?;
    let opening = row.blocks.get(..1).unwrap_or_default();
    Ok(FirstLine {
        seq: row.seq,
        author: row.author,
        words: crate::previews::first_line(&naming_mentions(ctx, opening)?),
    })
}
