//! Rows of one table kept many to a stored row. A pack holds the rows from its own key up to the next
//! pack's, in key order and compressed; the first stands at the packs' bare prefix, so every key has
//! a pack to go to. A full pack is cut in two, and the keys between the parts go to the one the new
//! row is in, so rows that come in order fill it. A row no pack has taken lies under its own key.
use std::ops::Range as Span;

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use lz4_flex::block::{compress, decompress};
use program::{Entry, Error, ExecCtx, Order, QueryCtx, Range, corrupt};

use crate::reached::{MoveReached, REACHED};

#[cfg(test)]
mod tests;

const FULL: usize = 2048;
const BROUGHT: u64 = 100;

/// A pack as it is stored: its rows compressed, the bytes they are, and which row came last.
#[derive(BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct Packed<V> {
    landed: u32,
    size: u32,
    rows: Vec<u8>,
    each: [V; 0],
}

struct Row {
    key: Span<usize>,
    value: Span<usize>,
}

struct Pack {
    from: Vec<u8>,
    plain: Vec<u8>,
    rows: Vec<Row>,
    landed: usize,
}

struct Cut {
    at: usize,
    from: Vec<u8>,
}

fn put_bytes(out: &mut Vec<u8>, bytes: &[u8]) {
    let mut len = bytes.len();
    while len > 0x7F {
        out.push(len as u8 | 0x80);
        len >>= 7;
    }
    out.push(len as u8);
    out.extend_from_slice(bytes);
}

fn bytes_at(plain: &[u8], from: usize) -> Option<Span<usize>> {
    let mut len = 0;
    for (place, byte) in plain.get(from..)?.iter().take(5).enumerate() {
        len |= usize::from(byte & 0x7F) << (7 * place);
        if byte & 0x80 == 0 {
            let start = from + place + 1;
            let end = start.checked_add(len)?;
            return (end <= plain.len()).then_some(start..end);
        }
    }
    None
}

fn rows_in(plain: &[u8]) -> Option<Vec<Row>> {
    let mut rows = Vec::new();
    let mut at = 0;
    while at < plain.len() {
        let key = bytes_at(plain, at)?;
        let value = bytes_at(plain, key.end)?;
        at = value.end;
        rows.push(Row { key, value });
    }
    Some(rows)
}

impl Pack {
    fn first(packs: &str) -> Pack {
        Pack {
            from: packs.as_bytes().to_vec(),
            plain: Vec::new(),
            rows: Vec::new(),
            landed: 0,
        }
    }

    fn read(packs: &str, stored: Entry) -> Result<Pack, Error> {
        let unread = |what: String| corrupt(packs, &stored.key, what);
        let pack: Packed<()> =
            borsh::from_slice(&stored.value).map_err(|fault| unread(fault.to_string()))?;
        let plain = decompress(&pack.rows, pack.size as usize)
            .map_err(|fault| unread(fault.to_string()))?;
        let rows = rows_in(&plain).ok_or_else(|| unread("a pack ends inside a row".into()))?;
        Ok(Pack {
            from: stored.key,
            plain,
            rows,
            landed: pack.landed as usize,
        })
    }

    fn place(&self, key: &[u8]) -> Result<usize, usize> {
        (self.rows).binary_search_by(|row| self.plain[row.key.clone()].cmp(key))
    }

    fn start(&self, at: usize) -> usize {
        match at {
            0 => 0,
            _ => self.rows[at - 1].value.end,
        }
    }

    fn relaid(&mut self) {
        self.rows = rows_in(&self.plain).unwrap_or_default();
    }

    fn hold(&mut self, key: &[u8], value: &[u8]) -> Option<Cut> {
        let mut row = Vec::with_capacity(key.len() + value.len() + 4);
        put_bytes(&mut row, key);
        put_bytes(&mut row, value);
        let (at, replaced) = match self.place(key) {
            Ok(at) => (at, self.start(at)..self.rows[at].value.end),
            Err(at) => (at, self.start(at)..self.start(at)),
        };
        self.plain.splice(replaced, row);
        self.relaid();
        let before = std::mem::replace(&mut self.landed, at);
        let last = self.rows.len() - 1;
        let is_full = self.plain.len() > FULL && last > 0;
        let (rising, falling) = (at == before + 1, at == before && at < last);
        is_full.then(|| match (rising, falling) {
            _ if at == last => self.cut_beside(at, at),
            (true, _) => self.cut_beside(at, at + 1),
            (_, true) => self.cut_beside(at, at.max(1)),
            _ => self.cut_beside(at, self.rows.len() / 2),
        })
    }

    fn cut_beside(&self, landed: usize, at: usize) -> Cut {
        let key = |row: usize| self.plain[self.rows[row].key.clone()].to_vec();
        let from = match at == landed {
            true => [key(at - 1), vec![0]].concat(),
            false => key(at),
        };
        Cut { at, from }
    }

    fn let_go(&mut self, at: usize) {
        self.plain.drain(self.start(at)..self.rows[at].value.end);
        self.relaid();
    }

    fn cut(&mut self, packs: &str, Cut { at, from }: Cut) -> Pack {
        let plain = self.plain.split_off(self.start(at));
        self.relaid();
        let mut upper = Pack {
            from: [packs.as_bytes(), &from].concat(),
            plain,
            rows: Vec::new(),
            landed: self.landed.saturating_sub(at),
        };
        upper.relaid();
        upper
    }

    fn keep(&self, ctx: &ExecCtx) {
        let stored = Packed::<()> {
            landed: self.landed as u32,
            size: self.plain.len() as u32,
            rows: compress(&self.plain),
            each: [],
        };
        ctx.set(self.from.clone(), abi::encode(&stored));
    }

    fn entry(&self, prefix: &str, row: &Row) -> Entry {
        Entry {
            key: [prefix.as_bytes(), &self.plain[row.key.clone()]].concat(),
            value: self.plain[row.value.clone()].to_vec(),
        }
    }
}

/// A packed table's two prefixes, the one its rows' keys have and the one its packs stand under, and
/// the walk that takes the rows an older build stored alone.
#[derive(Clone, Copy)]
pub(crate) struct Packs {
    pub(crate) rows: &'static str,
    pub(crate) packs: &'static str,
    pub(crate) walk: Option<&'static str>,
}

impl Packs {
    fn tail<'k>(&self, key: &'k [u8]) -> &'k [u8] {
        &key[self.rows.len()..]
    }

    fn at(&self, key: &[u8]) -> Option<Vec<u8>> {
        let tail = key.strip_prefix(self.rows.as_bytes())?;
        Some([self.packs.as_bytes(), tail].concat())
    }

    fn holding(&self, ctx: &QueryCtx, key: &[u8]) -> Result<Option<Pack>, Error> {
        let up_to = [self.packs.as_bytes(), self.tail(key), &[0]].concat();
        let back = Range::new(self.packs, Some(up_to)).reverse().limit(1);
        let stored = ctx.scan(back).pop();
        stored
            .map(|entry| Pack::read(self.packs, entry))
            .transpose()
    }

    fn next_from(&self, ctx: &QueryCtx, pack: &Pack) -> Option<Vec<u8>> {
        let ahead = Range::prefix(self.packs).after(&pack.from).limit(1);
        ctx.scan(ahead).pop().map(|entry| entry.key)
    }

    pub(crate) fn get(&self, ctx: &QueryCtx, key: &[u8]) -> Result<Option<Vec<u8>>, Error> {
        let pack = self.holding(ctx, key)?;
        let packed = pack.and_then(|pack| {
            let at = pack.place(self.tail(key)).ok()?;
            Some(pack.plain[pack.rows[at].value.clone()].to_vec())
        });
        Ok(packed.or_else(|| ctx.get(key)))
    }

    pub(crate) fn put(
        &self,
        ctx: &ExecCtx,
        rows: impl IntoIterator<Item = Entry>,
    ) -> Result<(), Error> {
        self.put_some(ctx, rows, u64::MAX).map(|_| ())
    }

    pub(crate) fn put_some(
        &self,
        ctx: &ExecCtx,
        rows: impl IntoIterator<Item = Entry>,
        packs: u64,
    ) -> Result<Option<Entry>, Error> {
        let mut rows = rows.into_iter().peekable();
        for _ in 0..packs {
            let Some(row) = rows.next() else {
                return Ok(None);
            };
            let pack = self.holding(ctx, &row.key)?;
            let mut pack = pack.unwrap_or_else(|| Pack::first(self.packs));
            let next_from = rows.peek().and_then(|_| self.next_from(ctx, &pack));
            let mut full = pack.hold(self.tail(&row.key), &row.value);
            alone_no_more(ctx, row.key);
            while full.is_none() {
                let in_pack = |next: &Entry| {
                    let at = [self.packs.as_bytes(), self.tail(&next.key)].concat();
                    at >= pack.from && next_from.as_ref().is_none_or(|from| at < *from)
                };
                let Some(row) = rows.next_if(in_pack) else {
                    break;
                };
                full = pack.hold(self.tail(&row.key), &row.value);
                alone_no_more(ctx, row.key);
            }
            if let Some(cut) = full {
                pack.cut(self.packs, cut).keep(ctx);
            }
            pack.keep(ctx);
        }
        Ok(rows.next())
    }

    pub(crate) fn remove(&self, ctx: &ExecCtx, key: Vec<u8>) -> Result<(), Error> {
        let held = self.holding(ctx, &key)?;
        let placed = held.and_then(|pack| Some((pack.place(self.tail(&key)).ok()?, pack)));
        alone_no_more(ctx, key);
        let Some((at, mut pack)) = placed else {
            return Ok(());
        };
        pack.let_go(at);
        match pack.rows.is_empty() {
            true => ctx.delete(pack.from),
            false => pack.keep(ctx),
        }
        Ok(())
    }

    pub(crate) fn scan(&self, ctx: &QueryCtx, range: Range) -> Result<Vec<Entry>, Error> {
        let mut found = self.packed(ctx, &range)?;
        let alone = self.unwalked(ctx, &range)?;
        let alone = alone.map_or_else(Vec::new, |left| ctx.scan(left));
        if alone.is_empty() {
            return Ok(found);
        }
        found.extend(alone);
        found.sort_by(|a, b| match range.order {
            Order::Ascending => a.key.cmp(&b.key),
            Order::Descending => b.key.cmp(&a.key),
        });
        found.truncate(limit_of(&range));
        Ok(found)
    }

    fn unwalked(&self, ctx: &QueryCtx, range: &Range) -> Result<Option<Range>, Error> {
        let reached = match self.walk {
            Some(walk) => REACHED.get(ctx, &walk.to_owned())?,
            None => None,
        };
        let left = match reached {
            Some(MoveReached::End) => return Ok(None),
            Some(MoveReached::Cursor(place)) if place >= range.start => range.clone().after(place),
            _ => return Ok(Some(range.clone())),
        };
        let ends_behind = left.end.as_ref().is_some_and(|end| *end <= left.start);
        Ok((!ends_behind).then_some(left))
    }

    fn packed(&self, ctx: &QueryCtx, range: &Range) -> Result<Vec<Entry>, Error> {
        let wanted = limit_of(range);
        let mut found = Vec::new();
        let every = Range::prefix(self.packs);
        let start = self.at(&range.start).unwrap_or(every.start);
        let mut packs = Range {
            start: self.packs.into(),
            end: range
                .end
                .as_ref()
                .and_then(|end| self.at(end))
                .or(every.end),
            order: range.order,
            limit: None,
        };
        let mut stored = Vec::new();
        if range.order == Order::Ascending {
            let up_to = [start.as_slice(), &[0]].concat();
            let back = Range::new(self.packs, Some(up_to)).reverse().limit(1);
            stored = ctx.scan(back);
            if let Some(holding) = stored.first() {
                packs = packs.after(&holding.key);
            }
        }
        let mut at_once = range.limit.map_or(u64::MAX, |_| 1);
        loop {
            for entry in stored {
                let is_lowest = entry.key <= start;
                let pack = Pack::read(self.packs, entry)?;
                let entries = pack.rows.iter().map(|row| pack.entry(self.rows, row));
                let admitted = entries.filter(|entry| range.admits(&entry.key));
                match range.order {
                    Order::Ascending => found.extend(admitted),
                    Order::Descending => found.extend(admitted.rev()),
                }
                let is_last = range.order == Order::Descending && is_lowest;
                let is_done = is_last || found.len() >= wanted;
                if is_done {
                    found.truncate(wanted);
                    return Ok(found);
                }
            }
            stored = ctx.scan(packs.clone().limit(at_once));
            let Some(last) = stored.last() else {
                return Ok(found);
            };
            match range.order {
                Order::Ascending => packs = packs.after(&last.key),
                Order::Descending => packs.end = Some(last.key.clone()),
            }
            at_once = at_once.saturating_mul(2);
        }
    }

    pub(crate) fn bring(
        &self,
        ctx: &ExecCtx,
        after: Option<Vec<u8>>,
    ) -> Result<Option<Vec<u8>>, Error> {
        let mut left = Range::prefix(self.rows);
        if let Some(after) = after {
            left = left.after(after);
        }
        let rows = ctx.scan(left.limit(BROUGHT));
        let is_more = rows.len() as u64 == BROUGHT;
        let next = rows.last().filter(|_| is_more).map(|row| row.key.clone());
        self.put(ctx, rows)?;
        Ok(next)
    }
}

fn alone_no_more(ctx: &ExecCtx, key: Vec<u8>) {
    if ctx.get(&key).is_some() {
        ctx.delete(key);
    }
}

fn limit_of(range: &Range) -> usize {
    let limit = range.limit.unwrap_or(u64::MAX);
    usize::try_from(limit).unwrap_or(usize::MAX)
}
