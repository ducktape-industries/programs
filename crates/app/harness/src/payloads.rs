//! Payloads of a transcript and the prompts kept with it: a small one is its row, a large one a held
//! blob its row names, so the commitment never copies a large text to keep a row current.
use ::program::{BlobId, Error, ExecCtx, HashKind, QueryCtx, Range, corrupt};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use store::{KeyCodec, Map, PageRequest, PageResponse};

const SMALL: usize = 1024;

pub(crate) struct Payloads<K, V> {
    rows: Map<K, BlobId>,
    inline: Map<K, V>,
}

/// A payload as its row has it: whole, or the blob it names, still to be read.
pub(crate) enum Unread<V> {
    Whole(V),
    Blob(BlobId),
}

impl<V> Unread<V> {
    pub(crate) fn blob_longer_than(&self, ctx: &QueryCtx, bytes: u64) -> Option<BlobId> {
        let Unread::Blob(id) = self else {
            return None;
        };
        let header = ctx.blob_stat(*id)?;
        (header.len > bytes).then_some(*id)
    }
}

impl<K, V> Payloads<K, V>
where
    K: KeyCodec + Ord,
    V: BorshSerialize + BorshDeserialize,
{
    pub(crate) const fn new(prefix: &'static str, inline: &'static str) -> Self {
        Self {
            rows: Map::new(prefix),
            inline: Map::new(inline),
        }
    }

    pub(crate) const fn blob_ids_table(&self) -> ::program::schema::Table {
        self.rows.table()
    }

    pub(crate) const fn inline_table(&self) -> ::program::schema::Table
    where
        V: BorshSchema,
    {
        self.inline.table()
    }

    pub(crate) fn key<H: KeyCodec>(&self, head: &H) -> Vec<u8> {
        self.rows.key(head)
    }

    pub(crate) fn prefix_of<H: KeyCodec>(&self, head: &H) -> Range {
        self.rows.prefix_of(head)
    }

    pub(crate) fn get(&self, ctx: &QueryCtx, key: &K) -> Result<Option<V>, Error> {
        match self.rows.get(ctx, key)? {
            Some(id) => self.read(ctx, key, id).map(Some),
            None => self.inline.get(ctx, key),
        }
    }

    fn blob(&self, ctx: &QueryCtx, key: &K, id: BlobId) -> Result<Vec<u8>, Error> {
        let missing = || corrupt("transcript", &self.key(key), "payload blob is missing");
        Ok(ctx.blob_get(id).ok_or_else(missing)?.body)
    }

    fn read(&self, ctx: &QueryCtx, key: &K, id: BlobId) -> Result<V, Error> {
        abi::decode(&self.blob(ctx, key, id)?)
            .map_err(|error| corrupt("transcript", &self.key(key), error.to_string()))
    }

    pub(crate) fn put(&self, ctx: &ExecCtx, key: &K, value: &V) -> Result<(), Error> {
        let bytes = abi::encode(value);
        if bytes.len() <= SMALL {
            self.let_blob_go(ctx, key);
            self.inline.put(ctx, key, value);
            return Ok(());
        }
        let line = self.rows.key(key);
        let id = ctx.blob_put_on(HashKind::Sha256, "transcript", bytes, line)?;
        self.rows.put(ctx, key, &id);
        self.inline.remove(ctx, key);
        Ok(())
    }

    pub(crate) fn remove(&self, ctx: &ExecCtx, key: &K) {
        self.let_blob_go(ctx, key);
        self.inline.remove(ctx, key);
    }

    fn let_blob_go(&self, ctx: &ExecCtx, key: &K) {
        if self.rows.has(ctx, key) {
            self.rows.remove(ctx, key);
            ctx.blob_release_lines(self.rows.key(key));
        }
    }

    pub(crate) fn scan(&self, ctx: &QueryCtx, scan: Range) -> Result<Vec<(K, V)>, Error> {
        self.read_each(ctx, self.unread(ctx, scan)?)
    }

    fn read_each(&self, ctx: &QueryCtx, rows: Vec<(K, Unread<V>)>) -> Result<Vec<(K, V)>, Error> {
        let read = |(key, payload)| Ok((self.whole(ctx, &key, payload)?, key));
        let rows = rows.into_iter().map(read);
        rows.map(|read| read.map(|(value, key)| (key, value)))
            .collect()
    }

    pub(crate) fn whole(&self, ctx: &QueryCtx, key: &K, payload: Unread<V>) -> Result<V, Error> {
        match payload {
            Unread::Whole(value) => Ok(value),
            Unread::Blob(id) => self.read(ctx, key, id),
        }
    }

    pub(crate) fn encoded(
        &self,
        ctx: &QueryCtx,
        key: &K,
        payload: &Unread<V>,
    ) -> Result<Vec<u8>, Error> {
        match payload {
            Unread::Whole(value) => Ok(abi::encode(value)),
            Unread::Blob(id) => self.blob(ctx, key, *id),
        }
    }

    /// The rows of a range with no blob read, for a reader that answers only some of them.
    pub(crate) fn unread(&self, ctx: &QueryCtx, scan: Range) -> Result<Vec<(K, Unread<V>)>, Error> {
        let prefix = self.rows.prefix().as_bytes();
        let old = self.inline.prefix().as_bytes();
        let remap = |bytes: &[u8]| match bytes.strip_prefix(prefix) {
            Some(tail) => [old, tail].concat(),
            None => abi::prefix_end(old).unwrap(),
        };
        let inline = Range {
            start: remap(&scan.start),
            end: scan.end.as_deref().map(remap),
            order: scan.order,
            limit: scan.limit,
        };
        let mut values = std::collections::BTreeMap::new();
        for (key, value) in self.inline.scan(ctx, inline)? {
            values.insert(key, Unread::Whole(value));
        }
        for (key, id) in self.rows.scan(ctx, scan.clone())? {
            values.insert(key, Unread::Blob(id));
        }
        let mut rows: Vec<_> = values.into_iter().collect();
        if scan.order == ::program::Order::Descending {
            rows.reverse();
        }
        if let Some(limit) = scan.limit {
            rows.truncate(usize::try_from(limit).unwrap_or(usize::MAX));
        }
        Ok(rows)
    }

    /// The first key under `head`, whose payload stays unread.
    pub(crate) fn first_of<H: KeyCodec>(
        &self,
        ctx: &QueryCtx,
        head: &H,
    ) -> Result<Option<K>, Error> {
        let of_a_blob = ctx.scan(self.rows.prefix_of(head).limit(1));
        let of_a_row = ctx.scan(self.inline.prefix_of(head).limit(1));
        let of_a_blob = of_a_blob.first().map(|row| self.rows.key_of(&row.key));
        let of_a_row = of_a_row.first().map(|row| self.inline.key_of(&row.key));
        let firsts = [of_a_blob.transpose()?, of_a_row.transpose()?];
        Ok(firsts.into_iter().flatten().min())
    }

    pub(crate) fn range_of<H: KeyCodec>(
        &self,
        ctx: &QueryCtx,
        head: &H,
        page: &PageRequest,
    ) -> Result<PageResponse<(K, V)>, Error> {
        let key = |key: &K| self.key(key);
        listed(ctx, self.key(head), page, key, |range| {
            self.scan(ctx, range)
        })
    }
}

fn listed<K, V>(
    ctx: &QueryCtx,
    head: Vec<u8>,
    page: &PageRequest,
    key: impl Fn(&K) -> Vec<u8>,
    scan: impl FnOnce(Range) -> Result<Vec<(K, V)>, Error>,
) -> Result<PageResponse<(K, V)>, Error> {
    let listing = page.listing(ctx, head.clone())?;
    let rows = scan(listing.scan_ahead(&head))?;
    Ok(listing.reply(rows.into_iter().map(|row| (key(&row.0), row))))
}

pub(crate) fn store_transcripts_page(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
    limit: u64,
) -> Result<Option<Vec<u8>>, Error> {
    if limit == 0 {
        return Err(::program::invalid(
            "transcript storage needs a nonzero page limit",
        ));
    }
    let mut remaining = limit;
    let mut last = None;
    for (inline, stored) in [
        ("frame/", "frame-blob/"),
        ("held/", "held-blob/"),
        ("live/", "live-blob/"),
    ] {
        let mut scan = Range::prefix(inline).limit(remaining);
        if let Some(after) = &after {
            let end = scan.end.as_ref().unwrap();
            if after >= end {
                continue;
            }
            if after >= &scan.start {
                scan = scan.after(after);
            }
        }
        for entry in ctx.scan(scan) {
            remaining -= 1;
            last = Some(entry.key.clone());
            if entry.value.len() <= SMALL {
                continue;
            }
            let suffix = &entry.key[inline.len()..];
            let line = [stored.as_bytes(), suffix].concat();
            let id =
                ctx.blob_put_on(HashKind::Sha256, "transcript", entry.value, line.as_slice())?;
            ctx.put(line.as_slice(), &id);
            ctx.delete(entry.key.as_slice());
        }
        if remaining == 0 {
            break;
        }
    }
    let next = if remaining == 0 { last } else { None };
    Ok(next)
}
