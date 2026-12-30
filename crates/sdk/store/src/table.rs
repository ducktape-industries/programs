//! Typed tables over a context: `const` descriptors whose methods take the
//! context. `const ACCOUNTS: Map<AccountNumber, Account> = Map::new("a");`

use std::marker::PhantomData;

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::owns::Owns;
use program::{Entry, Error, ExecCtx, QueryCtx, Range, corrupt};

use crate::key::KeyCodec;
use crate::packed::{Packed, Packs};
use crate::page::{Listing, PageRequest, PageResponse};

/// A table of `V` rows keyed by `K`, every key under one `prefix` of this
/// program's state. Declare it once as a `const`; each method takes the
/// context. Two tables' prefixes must not be prefixes of each other
/// (`"m/"` beside `"m/x/"` would read each other's rows). A `packed` one keeps
/// its rows many to a stored row, as the README says.
pub struct Map<K, V> {
    prefix: &'static str,
    packs: Option<Packs>,
    _types: PhantomData<fn() -> (K, V)>,
}

// What a table's rows are: the value each holds, and the kind a write claims each row as (none for
// a plain value, whose rows are shared).
pub trait Row {
    type Value: BorshSerialize + BorshDeserialize;
    const KIND: Option<&'static str>;
    const READS_A_LONGER_ROW: bool = false;
}

impl<V: BorshSerialize + BorshDeserialize> Row for V {
    type Value = V;
    const KIND: Option<&'static str> = None;
}

// A resource kind: the stable name a user's defaults and policies know a table's rows by
// (`chat.message`).
pub trait Kind {
    const KIND: &'static str;
}

// The rows of a table of owned `T`s: `Map<K, Owned<T>>` reads and writes `T` itself, the same
// bytes, and each put claims its row as `T`'s kind, so the row a put creates is its writer's. A row type another crate defines (an abi
// role's) names its kind through a marker of the program's own: `Owned<ServiceRow, Service>`.
pub struct Owned<T, K = T>(PhantomData<fn() -> (T, K)>);

impl<T: BorshSerialize + BorshDeserialize, K: Kind> Row for Owned<T, K> {
    type Value = T;
    const KIND: Option<&'static str> = Some(K::KIND);
}

/// A row type read by its head: a longer row reads, its tail unread. A type that dropped fields from
/// its end is one, for its older rows, and so is a row another program's node code reads as it is
/// stored, for the fields its owner adds at its end later.
pub struct Shrunk<R>(PhantomData<fn() -> R>);

impl<R: Row> Row for Shrunk<R> {
    type Value = R::Value;
    const KIND: Option<&'static str> = R::KIND;
    const READS_A_LONGER_ROW: bool = true;
}

const fn owned<V: Row>(
    table: &'static str,
    called: &'static [(&'static str, &'static str)],
) -> Owns {
    match V::KIND {
        Some(kind) => Owns {
            kind,
            table,
            called,
        },
        None => panic!("a table whose rows no account owns"),
    }
}

impl<K: KeyCodec, V: Row> Map<K, V> {
    pub const fn new(prefix: &'static str) -> Self {
        Map {
            prefix,
            packs: None,
            _types: PhantomData,
        }
    }

    pub const fn packed(prefix: &'static str, packs: &'static str) -> Self {
        assert!(V::KIND.is_none(), "an owned row is stored by itself");
        Map {
            prefix,
            packs: Some(Packs {
                rows: prefix,
                packs,
                walk: None,
            }),
            _types: PhantomData,
        }
    }

    pub const fn brought_by(self, walk: &'static str) -> Self {
        match self.packs {
            Some(Packs { rows, packs, .. }) => Map {
                prefix: self.prefix,
                packs: Some(Packs {
                    rows,
                    packs,
                    walk: Some(walk),
                }),
                _types: PhantomData,
            },
            None => panic!("a table that is not packed has no walk"),
        }
    }

    pub const fn walk(&self) -> &'static str {
        match self.packs {
            Some(Packs {
                walk: Some(walk), ..
            }) => walk,
            _ => panic!("no walk brings this table's rows"),
        }
    }

    /// This table as its program's `Program::OWNS` states it: with what a person calls many of its rows, by the language.
    pub const fn owned(&self, called: &'static [(&'static str, &'static str)]) -> Owns {
        owned::<V>(self.prefix, called)
    }

    // The kind each put claims its row as: `Owned<T>`'s, none for a plain value.
    pub const fn kind(&self) -> Option<&'static str> {
        V::KIND
    }

    pub const fn table(&self) -> program::schema::Table
    where
        V::Value: BorshSchema,
    {
        if V::READS_A_LONGER_ROW {
            program::schema::longer_table::<V::Value>(self.prefix)
        } else {
            program::schema::table::<V::Value>(self.prefix)
        }
    }

    pub const fn packs_table(&self) -> program::schema::Table
    where
        V::Value: BorshSchema,
    {
        match self.packs {
            Some(Packs { packs, .. }) => program::schema::table::<Packed<V::Value>>(packs),
            None => panic!("a table that is not packed has no packs"),
        }
    }

    pub const fn table_of<T: BorshSchema>(&self) -> program::schema::Table {
        program::schema::table::<T>(self.prefix)
    }

    /// The table's prefix followed by `head`: a full key, or the leading
    /// elements of a tuple key.
    pub fn key<H: KeyCodec>(&self, head: &H) -> Vec<u8> {
        let mut bytes = self.prefix.as_bytes().to_vec();
        head.encode_key(&mut bytes);
        bytes
    }

    /// Every key whose leading elements are `head` (a tuple key's prefix).
    pub fn prefix_of<H: KeyCodec>(&self, head: &H) -> Range {
        Range::prefix(self.key(head))
    }

    /// How every key begins whose first element is a text that begins so.
    pub fn starting(&self, text: &str) -> Vec<u8> {
        let mut whole = self.key(&text.to_owned());
        whole.truncate(whole.len() - crate::key::TEXT_END.len());
        whole
    }

    /// Every key whose leading elements sort before `head`.
    pub fn below<H: KeyCodec>(&self, head: &H) -> Range {
        let mut hi = self.prefix.as_bytes().to_vec();
        head.encode_key(&mut hi);
        Range::new(self.prefix.as_bytes().to_vec(), Some(hi))
    }

    fn stored(&self, ctx: &QueryCtx, key: &[u8]) -> Result<Option<Vec<u8>>, Error> {
        match self.packs {
            Some(packs) => packs.get(ctx, key),
            None => Ok(ctx.get(key)),
        }
    }

    /// The row at `key`; a row that does not decode is `code::CORRUPT`.
    pub fn get(&self, ctx: &QueryCtx, key: &K) -> Result<Option<V::Value>, Error> {
        let bytes = self.key(key);
        self.stored(ctx, &bytes)?
            .map(|value| decode_value::<V>(self.prefix, &bytes, &value))
            .transpose()
    }

    /// Whether a row is at `key`, without decoding it.
    pub fn has(&self, ctx: &QueryCtx, key: &K) -> bool {
        readable(self.stored(ctx, &self.key(key))).is_some()
    }

    /// Writes the row at `key`, replacing any.
    pub fn put(&self, ctx: &ExecCtx, key: &K, value: &V::Value) {
        self.put_all(ctx, [(key, value)]);
    }

    pub fn put_all<'r>(&self, ctx: &ExecCtx, rows: impl IntoIterator<Item = (&'r K, &'r V::Value)>)
    where
        K: 'r,
        V::Value: 'r,
    {
        let rows = rows.into_iter().map(|(key, value)| Entry {
            key: self.key(key),
            value: abi::encode(value),
        });
        match self.packs {
            Some(packs) => readable(packs.put(ctx, rows)),
            None => rows.for_each(|row| ctx.set_with(row.key, row.value, V::KIND)),
        }
    }

    fn put_some(
        &self,
        ctx: &ExecCtx,
        rows: impl IntoIterator<Item = (K, V::Value)>,
        writes: u64,
    ) -> Result<Option<K>, Error> {
        let mut rows = rows.into_iter().map(|(key, value)| Entry {
            key: self.key(&key),
            value: abi::encode(&value),
        });
        let left = match self.packs {
            Some(packs) => packs.put_some(ctx, rows, writes)?,
            None => {
                for _ in 0..writes {
                    let Some(row) = rows.next() else {
                        return Ok(None);
                    };
                    ctx.set_with(row.key, row.value, V::KIND);
                }
                rows.next()
            }
        };
        left.map(|row| self.key_of(&row.key)).transpose()
    }

    /// Removes the row at `key` (a missing row is no error).
    pub fn remove(&self, ctx: &ExecCtx, key: &K) {
        let key = self.key(key);
        match self.packs {
            Some(packs) => readable(packs.remove(ctx, key)),
            None => ctx.delete(key),
        }
    }

    pub fn bring(&self, ctx: &ExecCtx, after: Option<Vec<u8>>) -> Result<Option<Vec<u8>>, Error> {
        match self.packs {
            Some(packs) => packs.bring(ctx, after),
            None => Ok(None),
        }
    }

    pub fn entries(&self, ctx: &QueryCtx, scan: Range) -> Result<Vec<Entry>, Error> {
        match self.packs {
            Some(packs) => packs.scan(ctx, scan),
            None => Ok(ctx.scan(scan)),
        }
    }

    /// The rows a scan admits, keys decoded back. The scan comes from
    /// `prefix_of`, `below`, or `PageRequest::scan` over `self.prefix()`.
    pub fn scan(&self, ctx: &QueryCtx, scan: Range) -> Result<Vec<(K, V::Value)>, Error> {
        self.entries(ctx, scan)?
            .into_iter()
            .map(|entry| {
                let key = decode_key(self.prefix, &entry.key)?;
                let value = decode_value::<V>(self.prefix, &entry.key, &entry.value)?;
                Ok((key, value))
            })
            .collect()
    }

    pub fn rows_of(
        &self,
        ctx: &QueryCtx,
        placed: &str,
        scan: Range,
    ) -> Result<Vec<(K, V::Value)>, Error> {
        if self.packs.is_some() {
            let packed = format!("{}: a packed table is read by its own program", self.prefix);
            return Err(Error::new(program::code::UNSUPPORTED, packed));
        }
        placed_rows(ctx, placed, scan)?
            .into_iter()
            .map(|row| {
                let key = decode_key(self.prefix, &row.key)?;
                let value = decode_value::<V>(self.prefix, &row.key, &row.value)?;
                Ok((key, value))
            })
            .collect()
    }

    pub fn row_of(
        &self,
        ctx: &QueryCtx,
        program: &str,
        key: &K,
    ) -> Result<Option<V::Value>, Error> {
        let rows = self.rows_of(ctx, program, exactly(self.key(key)))?;
        Ok(rows.into_iter().next().map(|(_, value)| value))
    }

    /// Every row, in key order. Unbounded: a query a client asks answers a
    /// page instead ([`Map::range`]).
    pub fn all(&self, ctx: &QueryCtx) -> Result<Vec<(K, V::Value)>, Error> {
        self.scan(ctx, Range::prefix(self.prefix))
    }

    /// One page of the table in key order, resumable through
    /// `PageResponse::next`, answered at the ctx's height.
    pub fn range(
        &self,
        ctx: &QueryCtx,
        page: &PageRequest,
    ) -> Result<PageResponse<(K, V::Value)>, Error> {
        self.range_of(ctx, &(), page)
    }

    /// One page of the keys whose leading elements are `head`.
    pub fn range_of<H: KeyCodec>(
        &self,
        ctx: &QueryCtx,
        head: &H,
        page: &PageRequest,
    ) -> Result<PageResponse<(K, V::Value)>, Error> {
        let listing = page.listing(ctx, self.key(head))?;
        self.page_of(ctx, head, &listing)
    }

    /// One page of the keys whose leading elements are `head`, over a
    /// listing the program opened itself (one whose cursors are bound to
    /// more than the prefix: the whole query, a height).
    pub fn page_of<H: KeyCodec>(
        &self,
        ctx: &QueryCtx,
        head: &H,
        listing: &Listing,
    ) -> Result<PageResponse<(K, V::Value)>, Error> {
        let rows = self
            .entries(ctx, listing.scan_ahead(&self.key(head)))?
            .into_iter()
            .map(|entry| {
                let key = decode_key(self.prefix, &entry.key)?;
                let value = decode_value::<V>(self.prefix, &entry.key, &entry.value)?;
                Ok((entry.key, (key, value)))
            })
            .collect::<Result<Vec<_>, Error>>()?;
        Ok(listing.reply(rows))
    }

    pub const fn prefix(&self) -> &'static str {
        self.prefix
    }

    pub fn batch(
        &self,
        ctx: &QueryCtx,
        after: Option<&[u8]>,
        limit: u64,
    ) -> Result<Batch<K, V::Value>, Error> {
        let mut range = Range::prefix(self.prefix);
        if let Some(after) = after {
            range = range.after(after);
        }
        let rows = self.scan(ctx, range.limit(limit))?;
        let full = limit > 0 && rows.len() as u64 == limit;
        let next = rows.last().filter(|_| full).map(|(key, _)| self.key(key));
        Ok(Batch { rows, next })
    }

    /// Whether `key`, as a block's writes list it, is a row of this table.
    pub fn owns(&self, key: &[u8]) -> bool {
        key.starts_with(self.prefix.as_bytes())
    }

    /// Refused for the key of another table, so a reader of several tables' writes may try each.
    pub fn key_of(&self, raw: &[u8]) -> Result<K, Error> {
        decode_key(self.prefix, raw)
    }
}

// One batch of a table's rows in key order after the raw key `after`, at most `limit` of them, and
// where the next batch starts: the last row's raw key when this one is full.
pub struct Batch<K, V> {
    pub rows: Vec<(K, V)>,
    pub next: Option<Vec<u8>>,
}

/// A [`Map`] with no values: which keys are present.
pub struct Set<K> {
    map: Map<K, ()>,
}

impl<K: KeyCodec> Set<K> {
    pub const fn new(prefix: &'static str) -> Self {
        Set {
            map: Map::new(prefix),
        }
    }

    pub const fn packed(prefix: &'static str, packs: &'static str) -> Self {
        Set {
            map: Map::packed(prefix, packs),
        }
    }

    pub const fn brought_by(self, walk: &'static str) -> Self {
        Set {
            map: self.map.brought_by(walk),
        }
    }

    pub const fn walk(&self) -> &'static str {
        self.map.walk()
    }

    pub const fn table(&self) -> program::schema::Table {
        self.map.table()
    }

    pub const fn packs_table(&self) -> program::schema::Table {
        self.map.packs_table()
    }

    pub fn key<H: KeyCodec>(&self, head: &H) -> Vec<u8> {
        self.map.key(head)
    }

    pub fn prefix_of<H: KeyCodec>(&self, head: &H) -> Range {
        self.map.prefix_of(head)
    }

    pub fn has(&self, ctx: &QueryCtx, key: &K) -> bool {
        self.map.has(ctx, key)
    }

    pub fn insert(&self, ctx: &ExecCtx, key: &K) {
        self.map.put(ctx, key, &());
    }

    pub fn insert_all<'k>(&self, ctx: &ExecCtx, keys: impl IntoIterator<Item = &'k K>)
    where
        K: 'k,
    {
        (self.map).put_all(ctx, keys.into_iter().map(|key| (key, &())));
    }

    /// Inserts `keys`, which come in ascending order, until about `writes` rows or packs are written,
    /// and answers the first one left.
    pub fn insert_some(
        &self,
        ctx: &ExecCtx,
        keys: impl IntoIterator<Item = K>,
        writes: u64,
    ) -> Result<Option<K>, Error> {
        (self.map).put_some(ctx, keys.into_iter().map(|key| (key, ())), writes)
    }

    pub fn remove(&self, ctx: &ExecCtx, key: &K) {
        self.map.remove(ctx, key);
    }

    pub fn bring(&self, ctx: &ExecCtx, after: Option<Vec<u8>>) -> Result<Option<Vec<u8>>, Error> {
        self.map.bring(ctx, after)
    }

    pub fn entries(&self, ctx: &QueryCtx, scan: Range) -> Result<Vec<Entry>, Error> {
        self.map.entries(ctx, scan)
    }

    pub fn scan(&self, ctx: &QueryCtx, scan: Range) -> Result<Vec<K>, Error> {
        Ok(self
            .map
            .scan(ctx, scan)?
            .into_iter()
            .map(|(k, ())| k)
            .collect())
    }

    pub fn batch(
        &self,
        ctx: &QueryCtx,
        after: Option<&[u8]>,
        limit: u64,
    ) -> Result<Batch<K, ()>, Error> {
        self.map.batch(ctx, after, limit)
    }

    pub fn all(&self, ctx: &QueryCtx) -> Result<Vec<K>, Error> {
        self.scan(ctx, Range::prefix(self.map.prefix))
    }

    pub fn starting(&self, text: &str) -> Vec<u8> {
        self.map.starting(text)
    }

    pub fn row_of(&self, ctx: &QueryCtx, program: &str, key: &K) -> Result<bool, Error> {
        Ok(self.map.row_of(ctx, program, key)?.is_some())
    }

    pub fn rows_of(&self, ctx: &QueryCtx, program: &str, scan: Range) -> Result<Vec<K>, Error> {
        Ok(self
            .map
            .rows_of(ctx, program, scan)?
            .into_iter()
            .map(|(k, ())| k)
            .collect())
    }

    pub fn range(&self, ctx: &QueryCtx, page: &PageRequest) -> Result<PageResponse<K>, Error> {
        Ok(self.map.range(ctx, page)?.map(|(k, ())| k))
    }

    pub fn range_of<H: KeyCodec>(
        &self,
        ctx: &QueryCtx,
        head: &H,
        page: &PageRequest,
    ) -> Result<PageResponse<K>, Error> {
        Ok(self.map.range_of(ctx, head, page)?.map(|(k, ())| k))
    }

    pub fn page_of<H: KeyCodec>(
        &self,
        ctx: &QueryCtx,
        head: &H,
        listing: &Listing,
    ) -> Result<PageResponse<K>, Error> {
        Ok(self.map.page_of(ctx, head, listing)?.map(|(k, ())| k))
    }

    pub const fn prefix(&self) -> &'static str {
        self.map.prefix
    }

    /// Whether `key`, as a block's writes list it, is a row of this set.
    pub fn owns(&self, key: &[u8]) -> bool {
        self.map.owns(key)
    }

    pub fn key_of(&self, raw: &[u8]) -> Result<K, Error> {
        self.map.key_of(raw)
    }
}

/// One value at one key of this program's state: a counter, the params
/// genesis gave.
pub struct Item<T> {
    key: &'static str,
    _type: PhantomData<fn() -> T>,
}

impl<T: Row> Item<T> {
    pub const fn new(key: &'static str) -> Self {
        Item {
            key,
            _type: PhantomData,
        }
    }

    /// As [`Map::owned`].
    pub const fn owned(&self, called: &'static [(&'static str, &'static str)]) -> Owns {
        owned::<T>(self.key, called)
    }

    pub const fn table(&self) -> program::schema::Table
    where
        T::Value: BorshSchema,
    {
        if T::READS_A_LONGER_ROW {
            program::schema::longer_table::<T::Value>(self.key)
        } else {
            program::schema::table::<T::Value>(self.key)
        }
    }

    /// The value, if one was put.
    pub fn get(&self, ctx: &QueryCtx) -> Result<Option<T::Value>, Error> {
        ctx.get(self.key)
            .map(|value| decode_value::<T>(self.key, b"", &value))
            .transpose()
    }

    pub fn row_of(&self, ctx: &QueryCtx, program: &str) -> Result<Option<T::Value>, Error> {
        let rows = placed_rows(ctx, program, exactly(self.key()))?;
        rows.first()
            .map(|row| decode_value::<T>(self.key, b"", &row.value))
            .transpose()
    }

    pub fn put(&self, ctx: &ExecCtx, value: &T::Value) {
        ctx.set_with(self.key.as_bytes().to_vec(), abi::encode(value), T::KIND);
    }

    pub fn remove(&self, ctx: &ExecCtx) {
        ctx.delete(self.key());
    }

    /// Reads the value (or its default), lets `change` alter it, stores and returns it.
    pub fn update(
        &self,
        ctx: &ExecCtx,
        change: impl FnOnce(&mut T::Value),
    ) -> Result<T::Value, Error>
    where
        T::Value: Default,
    {
        let mut value = self.get(ctx)?.unwrap_or_default();
        change(&mut value);
        self.put(ctx, &value);
        Ok(value)
    }

    /// Whether `key`, as a block's writes list it, is this item.
    pub fn owns(&self, key: &[u8]) -> bool {
        key == self.key.as_bytes()
    }

    /// The one key this item is, as a block's writes list it.
    pub fn key(&self) -> Vec<u8> {
        self.key.as_bytes().to_vec()
    }
}

fn readable<T>(read: Result<T, Error>) -> T {
    match read {
        Ok(read) => read,
        Err(fault) => panic!("{fault}"),
    }
}

fn exactly(key: Vec<u8>) -> Range {
    let end = [key.as_slice(), &[0]].concat();
    Range::new(key, Some(end)).limit(1)
}

pub fn placed_row(ctx: &QueryCtx, program: &str, key: Vec<u8>) -> Result<Option<Vec<u8>>, Error> {
    let rows = placed_rows(ctx, program, exactly(key))?;
    Ok(rows.into_iter().next().map(|row| row.value))
}

fn placed_rows(
    ctx: &QueryCtx,
    program: &str,
    scan: Range,
) -> Result<Vec<abi::role::halo::Row>, Error> {
    let limit = scan.limit;
    let mut asked = abi::Scan::from(scan);
    let mut rows = Vec::new();
    loop {
        let page: abi::role::halo::Rows = ctx.query(program.to_owned(), &asked)?;
        rows.extend(page.rows);
        let filled = limit.is_some_and(|limit| rows.len() as u64 >= limit);
        match page.next {
            Some(next) if !filled => match asked.reverse {
                true => asked.hi = Some(next),
                false => asked.lo = next,
            },
            _ => {
                if let Some(limit) = limit {
                    rows.truncate(usize::try_from(limit).unwrap_or(usize::MAX));
                }
                return Ok(rows);
            }
        }
    }
}

fn decode_key<K: KeyCodec>(table: &str, raw: &[u8]) -> Result<K, Error> {
    let read = raw.strip_prefix(table.as_bytes()).and_then(|mut rest| {
        let key = K::decode_key(&mut rest)?;
        rest.is_empty().then_some(key)
    });
    read.ok_or_else(|| corrupt(table, raw, "the key does not decode"))
}

fn decode_value<V: Row>(table: &str, key: &[u8], value: &[u8]) -> Result<V::Value, Error> {
    if V::READS_A_LONGER_ROW {
        let mut unread = value;
        return V::Value::deserialize(&mut unread).map_err(|fault| corrupt(table, key, fault));
    }
    borsh::from_slice(value).map_err(|fault| corrupt(table, key, fault))
}

#[cfg(test)]
mod tests {
    use super::*;
    use program::MockHost;

    fn exec() -> ExecCtx {
        MockHost::default().exec(MockHost::env("test"))
    }

    const NUMBERS: Map<u64, String> = Map::new("n/");
    const PAIRS: Map<(u64, String), u8> = Map::new("p/");
    const SEEN: Set<Vec<u8>> = Set::new("s/");
    const NEXT: Item<u64> = Item::new("next");

    const LONGER: Map<u64, (u64, String)> = Map::new("shrunk/");
    const SHRUNK: Map<u64, Shrunk<u64>> = Map::new("shrunk/");
    const STRICT: Map<u64, u64> = Map::new("shrunk/");

    #[test]
    fn a_shrunk_table_reads_a_row_a_longer_shape_wrote_where_a_plain_one_refuses_it() {
        let ctx = exec();
        LONGER.put(&ctx, &1, &(7, "dropped".into()));
        assert_eq!(SHRUNK.get(&ctx, &1).unwrap(), Some(7));
        assert!(STRICT.get(&ctx, &1).is_err());
        SHRUNK.put(&ctx, &2, &8);
        assert_eq!(
            STRICT.get(&ctx, &2).unwrap(),
            Some(8),
            "what it writes is the row type alone"
        );
    }

    #[test]
    fn tables_round_trip_scan_in_key_order_and_refuse_corrupt_rows() {
        let ctx = exec();
        NUMBERS.put(&ctx, &10, &"ten".into());
        NUMBERS.put(&ctx, &2, &"two".into());
        assert_eq!(NUMBERS.get(&ctx, &2).unwrap().as_deref(), Some("two"));
        assert!(NUMBERS.has(&ctx, &10) && !NUMBERS.has(&ctx, &3));
        let keys: Vec<u64> = NUMBERS
            .all(&ctx)
            .unwrap()
            .into_iter()
            .map(|(k, _)| k)
            .collect();
        assert_eq!(keys, [2, 10], "numeric, not lexical");
        NUMBERS.remove(&ctx, &2);
        assert_eq!(NUMBERS.all(&ctx).unwrap().len(), 1);

        PAIRS.put(&ctx, &(1, "b".into()), &1);
        PAIRS.put(&ctx, &(1, "a".into()), &2);
        PAIRS.put(&ctx, &(2, "a".into()), &3);
        let under_one = PAIRS.scan(&ctx, PAIRS.prefix_of(&1u64)).unwrap();
        assert_eq!(under_one.len(), 2);
        let paged = PAIRS.range_of(&ctx, &1u64, &PageRequest::first(1)).unwrap();
        assert_eq!((paged.items.len(), paged.next.is_some()), (1, true));
        assert_eq!(under_one[0].0.1, "a");
        assert_eq!(PAIRS.scan(&ctx, PAIRS.below(&2u64)).unwrap().len(), 2);

        SEEN.insert(&ctx, &vec![7]);
        assert!(SEEN.has(&ctx, &vec![7]));
        assert_eq!(SEEN.all(&ctx).unwrap(), [vec![7]]);

        assert_eq!(NEXT.update(&ctx, |n| *n += 1).unwrap(), 1);
        assert_eq!(NEXT.get(&ctx).unwrap(), Some(1));

        ctx.set(b"n/short".to_vec(), abi::encode(&"x".to_string()));
        let refusal = NUMBERS.all(&ctx).unwrap_err();
        assert_eq!(refusal.code, program::code::CORRUPT);
        assert!(refusal.message.starts_with("n/["), "{refusal}");
    }

    #[test]
    fn a_key_reads_in_its_own_table_alone() {
        const TOLD: Set<(Vec<u8>, u64)> = Set::new("told/");
        const STOPPING: Set<(Vec<u8>, u64)> = Set::new("stopping/");
        const LINKS: Set<(Vec<u8>, u64)> = Set::new("link/");
        let turn = (vec![7; 32], 9);
        let told = TOLD.key(&turn);
        assert_eq!(TOLD.key_of(&told).unwrap(), turn);
        for another in [STOPPING, LINKS] {
            let refused = another.key_of(&told).unwrap_err();
            assert_eq!(refused.code, program::code::CORRUPT);
        }
    }

    #[test]
    fn string_keys_list_by_name_and_a_prefix_is_a_whole_element() {
        const NAMED: Map<(String, u64), ()> = Map::new("x/");
        let ctx = exec();
        for (name, n) in [
            ("general", 1),
            ("abc", 2),
            ("ab", 1),
            ("abc", 1),
            ("docs", 1),
            ("a\0b", 1),
        ] {
            NAMED.put(&ctx, &(name.into(), n), &());
        }
        let order = |scan| -> Vec<(String, u64)> {
            NAMED
                .scan(&ctx, scan)
                .unwrap()
                .into_iter()
                .map(|(k, ())| k)
                .collect()
        };
        let all = order(Range::prefix(NAMED.prefix()));
        let names: Vec<&str> = all.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(names, ["a\0b", "ab", "abc", "abc", "docs", "general"]);
        assert_eq!(all[2..4], [("abc".into(), 1), ("abc".into(), 2)]);
        assert_eq!(
            order(NAMED.prefix_of(&"ab".to_string())),
            [("ab".into(), 1)]
        );
        assert_eq!(order(NAMED.prefix_of(&"a".to_string())), []);
        assert_eq!(order(NAMED.below(&"abc".to_string())).len(), 2);
    }

    #[test]
    fn a_range_pages_with_lookahead() {
        let host = MockHost::default();
        let ctx = host.exec(program::Env {
            height: 3,
            ..MockHost::env("test")
        });
        for n in 0..5u64 {
            NUMBERS.put(&ctx, &n, &n.to_string());
        }
        let reply = NUMBERS.range(&ctx, &PageRequest::first(2)).unwrap();
        assert_eq!((reply.items.len(), reply.height), (2, 3));
        let page = PageRequest::resume(reply.next, 2);
        let reply = NUMBERS.range(&ctx, &page).unwrap();
        assert_eq!(reply.items[0].0, 2);
        assert!(reply.next.is_some());
        let page = PageRequest::resume(reply.next, 2);
        assert_eq!(NUMBERS.range(&ctx, &page).unwrap().next, None);
    }
}
