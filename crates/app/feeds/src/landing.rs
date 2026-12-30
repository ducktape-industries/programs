//! What becomes of a page: each entry nobody has seen before is kept under the next number of its feed's
//! name, and is news unless it stood there as the feed was first read.
use ::program::{Error, ExecCtx};

use crate::fetching::Page;
use crate::reading::{self, Item};
use crate::state::{COUNTED, ENTRIES, FeedRow, KNOWN, Known};
use crate::{ENTRIES_KEPT, Entry, Headline, Why, telling};

/// Says what the look came to, or why there is nothing to read in the page it brought.
pub(crate) fn landed(
    ctx: &ExecCtx,
    row: &mut FeedRow,
    page: Option<Page>,
) -> Result<Result<String, Why>, Error> {
    let nothing_new = format!("{} was read: nothing new", row.name);
    let Some(page) = page else {
        return Ok(Ok(nothing_new));
    };
    let items = match reading::read(row.how, &page.text) {
        Ok(items) => items,
        Err(said) => return Ok(Err(Why::NoFeed { said })),
    };
    let on_the_page = items.len();
    let unseen = unseen(ctx, row, items)?;
    let came = unseen.len();
    row.tag = page.tag;
    if row.read.is_none() {
        return Ok(Ok(format!(
            "{} is followed: {came} entries stand there, and what comes after them is news",
            row.name
        )));
    }
    if came == 0 {
        return Ok(Ok(nothing_new));
    }
    if came == on_the_page {
        row.overflowed = Some(ctx.env().time);
    }
    Ok(Ok(telling::came(ctx, row, &unseen)))
}

/// Keeps the entries that were not seen before, and answers them.
fn unseen(ctx: &ExecCtx, row: &FeedRow, items: Vec<Item>) -> Result<Vec<Entry>, Error> {
    let mut counted = COUNTED.get(ctx, &row.name)?.unwrap_or_default();
    let mut unseen = Vec::new();
    for item in items {
        let known = (row.id, item.id);
        if KNOWN.has(ctx, &known) {
            continue;
        }
        counted.entries += 1;
        let n = counted.entries;
        KNOWN.put(ctx, &known, &Known { n });
        unseen.push(Entry {
            head: Headline {
                n,
                title: item.title,
                author: item.author,
                link: item.link,
                written: item.written,
                came: ctx.env().time,
            },
            id: known.1,
            text: item.text,
        });
    }
    let last_let_go = counted.entries.saturating_sub(ENTRIES_KEPT);
    for entry in &unseen {
        let n = entry.head.n;
        if n > last_let_go {
            ENTRIES.put(ctx, &(row.id, n), entry);
        }
        ENTRIES.remove(ctx, &(row.id, n.saturating_sub(ENTRIES_KEPT)));
    }
    if row.read.is_some() {
        counted.came += unseen.len() as u64;
    }
    COUNTED.put(ctx, &row.name, &counted);
    Ok(unseen)
}
