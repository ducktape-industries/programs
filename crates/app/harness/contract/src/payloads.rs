use ::program::{BlobId, Error, ExecCtx, HashKind, QueryCtx, Range, Reads, corrupt};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use store::{KeyCodec, Map, PageRequest, PageResponse};

type PayloadRow<V> = ((u64, u64), V);

pub struct Payloads<V> {
    rows: Map<(u64, u64), BlobId>,
    pub inline: Map<(u64, u64), V>,
}

impl<V: BorshSerialize + BorshDeserialize> Payloads<V> {
    pub const fn new(prefix: &'static str, inline: &'static str) -> Self {
        Self {
            rows: Map::new(prefix),
            inline: Map::new(inline),
        }
    }

    pub const fn blob_ids_table(&self) -> ::program::schema::Table {
        self.rows.table()
    }

    pub const fn inline_table(&self) -> ::program::schema::Table
    where
        V: BorshSchema,
    {
        self.inline.table()
    }

    pub fn key<K: KeyCodec>(&self, key: &K) -> Vec<u8> {
        self.rows.key(key)
    }
    pub fn under<K: KeyCodec>(&self, key: &K) -> [Vec<u8>; 2] {
        [self.rows.key(key), self.inline.key(key)]
    }

    pub(crate) fn owns(&self, key: &[u8]) -> bool {
        self.rows.owns(key) || self.inline.owns(key)
    }

    pub fn prefix_of<K: KeyCodec>(&self, key: &K) -> Range {
        self.rows.prefix_of(key)
    }

    pub fn get(&self, ctx: &QueryCtx, key: &(u64, u64)) -> Result<Option<V>, Error> {
        match self.rows.get(ctx, key)? {
            Some(id) => self.read(ctx, key, id).map(Some),
            None => self.inline.get(ctx, key),
        }
    }

    fn read(&self, ctx: &QueryCtx, key: &(u64, u64), id: BlobId) -> Result<V, Error> {
        let bytes = self.rows.key(key);
        let blob = ctx
            .blob_get(id)
            .ok_or_else(|| corrupt("transcript", &bytes, "payload blob is missing"))?;
        abi::decode(&blob.body).map_err(|error| corrupt("transcript", &bytes, error.to_string()))
    }

    pub fn put(&self, ctx: &ExecCtx, key: &(u64, u64), value: &V) -> Result<(), Error> {
        let line = self.rows.key(key);
        let id = ctx.blob_put_on(
            HashKind::Sha256,
            "transcript",
            abi::encode(value),
            line.as_slice(),
        )?;
        self.rows.put(ctx, key, &id);
        self.inline.remove(ctx, key);
        Ok(())
    }

    pub fn remove(&self, ctx: &ExecCtx, key: &(u64, u64)) {
        self.rows.remove(ctx, key);
        self.inline.remove(ctx, key);
        ctx.blob_release_lines(self.rows.key(key));
    }

    pub fn scan(&self, ctx: &QueryCtx, scan: Range) -> Result<Vec<PayloadRow<V>>, Error> {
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
            values.insert(key, value);
        }
        for (key, id) in self.rows.scan(ctx, scan.clone())? {
            values.insert(key, self.read(ctx, &key, id)?);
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

    pub fn range_of<K: KeyCodec>(
        &self,
        ctx: &QueryCtx,
        head: &K,
        page: &PageRequest,
    ) -> Result<PageResponse<PayloadRow<V>>, Error> {
        let listing = page.listing(ctx, self.key(head))?;
        let rows = self
            .scan(ctx, listing.scan_ahead(&self.key(head)))?
            .into_iter()
            .map(|(key, value)| (self.key(&key), (key, value)));
        Ok(listing.reply(rows))
    }
}

impl<V: BorshSerialize + BorshDeserialize> Reads for Payloads<V> {
    fn touched_by(&self, _: &str, keys: &[Vec<u8>]) -> bool {
        keys.iter().any(|key| self.owns(key))
    }

    fn read_under(&self, program: &str) -> Option<Vec<Vec<u8>>> {
        let mut under = self.rows.read_under(program)?;
        under.extend(self.inline.read_under(program)?);
        Some(under)
    }
}
