//! Page current objects by index, or replay complete commits through a fixed head in one stream.
use crate::{state::*, *};
use program::{Range, invalid, not_found};
use std::cmp::Ordering;
use std::collections::BTreeSet;

pub(crate) fn board(ctx: &QueryCtx, id: u64) -> Result<Board, Error> {
    BOARDS.get(ctx, &id)?.ok_or_else(|| {
        not_found(format!(
            "there is no sketch {id}: Boards lists the ones there are"
        ))
    })
}
pub(crate) fn change(ctx: &QueryCtx, id: u64, number: u64) -> Result<Change, Error> {
    CHANGES.get(ctx, &(id, number))?.ok_or_else(|| {
        not_found(format!(
            "sketch {id} has no change {number}: Changes lists the ones it has"
        ))
    })
}
pub(crate) fn delta(ctx: &QueryCtx, id: u64, n: u64, index: u64) -> Result<Delta, Error> {
    DELTAS.get(ctx, &(id, n, index))?.ok_or_else(|| {
        not_found(format!(
            "change {n} of sketch {id} keeps no object at {index}"
        ))
    })
}
/// What change `n` did to `object`; a change keeps its objects in the order of their numbers.
pub(crate) fn delta_of(ctx: &QueryCtx, id: u64, n: u64, object: u64) -> Result<Delta, Error> {
    let (mut low, mut high) = (0, change(ctx, id, n)?.objects);
    while low < high {
        let middle = low + (high - low) / 2;
        let row = delta(ctx, id, n, middle)?;
        match row.after.id.cmp(&object) {
            Ordering::Equal => return Ok(row),
            Ordering::Less => low = middle + 1,
            Ordering::Greater => high = middle,
        }
    }
    Err(not_found(format!(
        "change {n} of sketch {id} did nothing to object {object}"
    )))
}

fn another_listing() -> Error {
    invalid(
        "after is no cursor of this listing: start with after null, then pass the next it answers",
    )
}

fn snapshot(ctx: &QueryCtx, id: u64, object: Object, ink: bool) -> Result<Snapshot, Error> {
    let mut detached = Vec::new();
    for target in object.ends().filter_map(End::bound) {
        let anchor = edit::object(ctx, id, target)?;
        if !anchor.alive() {
            let area = anchor
                .area()
                .ok_or_else(|| invalid("missing anchor geometry"))?;
            detached.push((target, area));
        }
    }
    let with_points = ink && object.points != 0;
    let ink = if with_points {
        INK.get(ctx, &(id, object.id))?.unwrap_or_default()
    } else {
        Vec::new()
    };
    Ok(Snapshot {
        object,
        detached,
        ink,
    })
}

fn objects(
    ctx: &QueryCtx,
    id: u64,
    find: Find,
    guards: &[Guard],
    ink: bool,
    page: &PageRequest,
) -> Result<PageResponse<Snapshot>, Error> {
    let head = board(ctx, id)?;
    edit::guards(ctx, &head, guards, &Default::default())?;
    let list = page.listing(
        ctx,
        PageRequest::scope_of(&("objects", id, &find, guards, ink)),
    )?;
    let keys = match find {
        Find::Drawing { through } => {
            let mut batch = VISIBLE.page_of(ctx, &id, &list)?.map(|(_, key)| key);
            if batch.items.last().is_some_and(|n| *n >= through) {
                batch.items.retain(|key| *key <= through);
                batch.next = None;
            }
            batch
        }
        Find::Objects(ids) => list.slice(&ids)?,
        Find::Word(word) => WORDS
            .page_of(ctx, &(id, word.to_lowercase()), &list)?
            .map(|(_, _, key)| key),
        Find::Group(group) => GROUPS
            .page_of(ctx, &(id, group), &list)?
            .map(|(_, _, key)| key),
        Find::Attached(key) => ATTACHED
            .page_of(ctx, &(id, key), &list)?
            .map(|(_, _, key)| key),
        Find::Changed(n) => {
            return DELTAS
                .page_of(ctx, &(id, n), &list)?
                .try_map(|(_, d)| snapshot(ctx, id, d.after, ink));
        }
    };
    keys.try_map(|key| snapshot(ctx, id, edit::object(ctx, id, key)?, ink))
}

struct Replay {
    board: u64,
    since: u64,
    through: u64,
    newest: bool,
    details: bool,
}
impl Replay {
    fn read(self, ctx: &QueryCtx, page: &PageRequest) -> Result<PageResponse<Packet>, Error> {
        let Self {
            board: id,
            since,
            through,
            newest,
            details,
        } = self;
        let head = board(ctx, id)?;
        let invalid_range = since > through || through > head.change;
        if invalid_range {
            return Err(invalid(format!(
                "since {since} to through {through} is no span of sketch {id}: since is at most through, and through at most its last change, {}",
                head.change
            )));
        }
        let listing = page.listing(
            ctx,
            PageRequest::scope_of(&("changes", id, since, through, newest, details)),
        )?;
        let (mut count, mut first) = match listing.after() {
            None => (0u64, 0u64),
            Some(bytes) => abi::decode::<(u64, u64)>(bytes).map_err(|_| another_listing())?,
        };
        let total = through - since;
        let mut remaining = listing.limit();
        let mut items = Vec::new();
        while count < total && remaining > 0 {
            let number = if newest {
                through - count
            } else {
                since + count + 1
            };
            let row = change(ctx, id, number)?;
            let len = if details { row.objects } else { 0 };
            if first > len {
                return Err(another_listing());
            }
            let end = first.saturating_add(remaining).min(len);
            let mut objects = Vec::new();
            for index in first..end {
                let d = delta(ctx, id, number, index)?;
                let stroke = d.after.alive() && !d.before.as_ref().is_some_and(Object::alive);
                objects.push(snapshot(ctx, id, d.after, stroke)?);
            }
            items.push(Packet {
                change: row,
                first,
                objects,
            });
            remaining -= (end - first).max(1);
            if end == len {
                count += 1;
                first = 0;
            } else {
                first = end;
            }
        }
        let next = (count < total).then(|| abi::encode(&(count, first)));
        Ok(listing.page(items, next))
    }
}

fn standing(ctx: &QueryCtx, id: u64, account: u64, but: &[u64]) -> Result<Option<u64>, Error> {
    let but: BTreeSet<u64> = but.iter().copied().collect();
    let cursor = CURSORS.get(ctx, &(id, account))?.unwrap_or_default();
    let mut newest = cursor.undo;
    while let Some(number) = newest.filter(|number| but.contains(number)) {
        newest = history::entry(ctx, id, number)?.previous;
    }
    Ok(newest)
}

fn newest_made(ctx: &QueryCtx, page: &PageRequest) -> Result<PageResponse<Board>, Error> {
    let listing = page.listing(ctx, BOARDS.key(&()))?;
    let whole = Range::prefix(BOARDS.prefix());
    let end = listing
        .after()
        .map_or(whole.end, |after| Some(after.to_vec()));
    let scan = Range::new(whole.start, end)
        .reverse()
        .limit(listing.limit().saturating_add(1));
    let rows = BOARDS.scan(ctx, scan)?.into_iter();
    Ok(listing.reply_descending(rows.map(|(id, board)| (BOARDS.key(&id), board))))
}

fn label(ctx: &QueryCtx, path: &[String]) -> Result<Option<String>, Error> {
    let Some(address) = Address::parse(path) else {
        return Ok(None);
    };
    let id = address.board();
    let Some(row) = BOARDS.get(ctx, &id)? else {
        return Ok(None);
    };
    let made = |change: u64| (1..=row.change).contains(&change);
    if !address.change().is_none_or(made) {
        return Ok(None);
    }
    let title = match row.title.is_empty() {
        true => format!("Sketch {id}"),
        false => row.title,
    };
    Ok(Some(match address {
        Address::Board(_) => title,
        Address::Change { change, .. } => format!("{title} · {change}"),
        Address::Objects { objects, .. } => match objects.len() {
            1 => format!("{title} · 1 object"),
            many => format!("{title} · {many} objects"),
        },
    }))
}

pub(crate) fn query(ctx: &QueryCtx, q: Query) -> Result<Reply, Error> {
    Ok(match q {
        Query::Board { board: id, account } => {
            let cursor = CURSORS.get(ctx, &(id, account))?.unwrap_or_default();
            Reply::Board(BOARDS.get(ctx, &id)?.map(|board| Head { board, cursor }))
        }
        Query::Mine { account, page } => Reply::Boards(
            MINE.range_of(ctx, &account, &page)?
                .try_map(|(_, _, id)| board(ctx, id))?,
        ),
        Query::Boards { page } => Reply::Boards(newest_made(ctx, &page)?),
        Query::Receipt { account, request } => {
            Reply::Receipt(RECEIPTS.get(ctx, &(account, request))?)
        }
        Query::Objects {
            board,
            find,
            guards,
            ink,
            page,
        } => Reply::Objects(objects(ctx, board, find, &guards, ink, &page)?),
        Query::Points {
            board,
            object,
            page,
        } => {
            let points = INK.get(ctx, &(board, object))?.ok_or_else(|| {
                not_found(format!(
                    "object {object} of sketch {board} is no stroke, so it has no points: Objects answers what it is"
                ))
            })?;
            Reply::Points(
                page.listing(ctx, INK.key(&(board, object)))?
                    .slice(&points)?,
            )
        }
        Query::Changes {
            board,
            since,
            through,
            newest,
            details,
            page,
        } => Reply::Changes(
            Replay {
                board,
                since,
                through,
                newest,
                details,
            }
            .read(ctx, &page)?,
        ),
        Query::LinkPreviews(ask) => {
            Reply::LinkPreviews(store::labels::answer(ctx, ask, |path| label(ctx, path))?)
        }
        Query::Standing {
            board,
            account,
            but,
        } => Reply::Standing(standing(ctx, board, account, &but)?),
    })
}
