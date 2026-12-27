//! A page of a folder on the bytes its blob holds, its rows in the order of their names: entries and
//! who made each (`objects::Tree`), or an index of the pages beneath it, each by its first name. A
//! page past `FULL` bytes is cut into more; a row is sought and written there, the rest never built.
use std::cell::OnceCell;
use std::collections::BTreeMap;
use std::io;
use std::ops::{AddAssign, Range, SubAssign};

use ::program::{Blob, BlobId, Error, corrupt};
use borsh::{BorshDeserialize, BorshSerialize};

use crate::Node;
use crate::objects::{Access, Tree};

pub(crate) const TREE: &str = "tree";
pub(crate) const INDEX: &str = "tree-index";

pub(crate) const FULL: usize = 16 << 10;
const CUT_TO: usize = FULL / 4 * 3;
const SCANT: usize = FULL / 4;

const COUNT: usize = size_of::<u32>();

/// How many entries stand somewhere, and how many of them are folders.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub(crate) struct Count {
    pub(crate) entries: u64,
    pub(crate) folders: u64,
}

impl AddAssign for Count {
    fn add_assign(&mut self, more: Count) {
        self.entries += more.entries;
        self.folders += more.folders;
    }
}

impl SubAssign for Count {
    fn sub_assign(&mut self, less: Count) {
        self.entries -= less.entries;
        self.folders -= less.folders;
    }
}

/// A page as the index above it holds it, by its first name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub(crate) struct Held {
    pub(crate) id: BlobId,
    pub(crate) count: Count,
}

/// What a row holds, and how many of a folder's entries it stands for.
trait Holds: BorshSerialize + BorshDeserialize {
    fn count(&self) -> Count;
}

impl Holds for Node {
    fn count(&self) -> Count {
        Count {
            entries: 1,
            folders: u64::from(matches!(self, Node::Dir { .. })),
        }
    }
}

impl Holds for Held {
    fn count(&self) -> Count {
        self.count
    }
}

impl Holds for Access {
    fn count(&self) -> Count {
        Count::default()
    }
}

/// Where one row stands: its name's length and its name from `at`, and what it holds from `named`.
#[derive(Clone, Copy)]
struct Row {
    at: usize,
    named: usize,
}

impl Row {
    fn name<'b>(&self, bytes: &'b [u8]) -> &'b [u8] {
        &bytes[self.at + COUNT..self.named]
    }

    fn read<'b, T: BorshDeserialize>(&self, bytes: &'b [u8]) -> io::Result<(&'b str, T)> {
        let name = std::str::from_utf8(self.name(bytes)).map_err(io::Error::other)?;
        Ok((name, T::deserialize(&mut &bytes[self.named..])?))
    }

    fn moved(&self, from: usize, to: usize) -> Row {
        Row {
            at: self.at - from + to,
            named: self.named - from + to,
        }
    }
}

/// The rows of one of a page's maps, where the last one ends, and the entries they stand for.
struct Rows {
    rows: Vec<Row>,
    end: usize,
    count: Count,
}

impl Rows {
    fn none(end: usize) -> Rows {
        Rows {
            rows: Vec::new(),
            end,
            count: Count::default(),
        }
    }

    fn of<T: Holds>(bytes: &[u8], from: usize) -> io::Result<Rows> {
        let mut rest = bytes.get(from..).ok_or(io::ErrorKind::UnexpectedEof)?;
        let written = u32::deserialize(&mut rest)?;
        let mut rows = Vec::new();
        let mut count = Count::default();
        for _ in 0..written {
            let at = bytes.len() - rest.len();
            let length = u32::deserialize(&mut rest)? as usize;
            let (_, past_its_name) = rest
                .split_at_checked(length)
                .ok_or(io::ErrorKind::UnexpectedEof)?;
            rest = past_its_name;
            let named = bytes.len() - rest.len();
            count += T::deserialize(&mut rest)?.count();
            rows.push(Row { at, named });
        }
        let end = bytes.len() - rest.len();
        Ok(Rows { rows, end, count })
    }

    fn starts(&self, row: usize) -> usize {
        self.rows.get(row).map_or(self.end, |row| row.at)
    }

    fn find(&self, bytes: &[u8], name: &[u8]) -> Result<usize, usize> {
        self.rows.binary_search_by(|row| row.name(bytes).cmp(name))
    }

    fn first_from(&self, bytes: &[u8], name: &[u8]) -> usize {
        let (Ok(row) | Err(row)) = self.find(bytes, name);
        row
    }

    fn at<T: BorshDeserialize>(&self, bytes: &[u8], name: &str) -> io::Result<Option<T>> {
        let Ok(found) = self.find(bytes, name.as_bytes()) else {
            return Ok(None);
        };
        let (_, held) = self.rows[found].read(bytes)?;
        Ok(Some(held))
    }

    fn write<T: Holds>(
        &self,
        bytes: &[u8],
        changes: &BTreeMap<String, Option<T>>,
        out: &mut Vec<u8>,
    ) -> io::Result<Rows> {
        let counted = out.len();
        out.extend_from_slice(&[0; COUNT]);
        let mut now = Rows::none(0);
        now.count = self.count;
        let mut unwritten = 0;
        for (name, change) in changes {
            let (row, past) = match self.find(bytes, name.as_bytes()) {
                Ok(found) => (found, found + 1),
                Err(before) => (before, before),
            };
            self.copy(bytes, unwritten..row, &mut now, out);
            unwritten = past;
            if past > row {
                now.count -= self.rows[row].read::<T>(bytes)?.1.count();
            }
            if let Some(held) = change {
                let at = out.len();
                out.extend(abi::encode(name));
                let named = out.len();
                out.extend(abi::encode(held));
                now.rows.push(Row { at, named });
                now.count += held.count();
            }
        }
        self.copy(bytes, unwritten..self.rows.len(), &mut now, out);
        now.end = out.len();
        out[counted..counted + COUNT].copy_from_slice(&(now.rows.len() as u32).to_le_bytes());
        Ok(now)
    }

    fn copy(&self, bytes: &[u8], rows: Range<usize>, now: &mut Rows, out: &mut Vec<u8>) {
        let (from, to) = (self.starts(rows.start), out.len());
        out.extend_from_slice(&bytes[from..self.starts(rows.end)]);
        let copied = self.rows[rows].iter().map(|row| row.moved(from, to));
        now.rows.extend(copied);
    }
}

/// Rows of one map of a page.
struct Span<'p> {
    rows: &'p Rows,
    bytes: &'p [u8],
    range: Range<usize>,
}

fn one_after_another(spans: &[Span], out: &mut Vec<u8>) {
    let rows: usize = spans.iter().map(|span| span.range.len()).sum();
    out.extend_from_slice(&(rows as u32).to_le_bytes());
    for Span { rows, bytes, range } in spans {
        out.extend_from_slice(&bytes[rows.starts(range.start)..rows.starts(range.end)]);
    }
}

pub(crate) struct Page {
    digest: Vec<u8>,
    bytes: Vec<u8>,
    height: u8,
    rows: Rows,
    access: OnceCell<Rows>,
    beneath: Vec<OnceCell<Page>>,
}

impl Default for Page {
    fn default() -> Page {
        Page {
            digest: Vec::new(),
            bytes: abi::encode(&Tree::default()),
            height: 0,
            rows: Rows::none(COUNT),
            access: OnceCell::new(),
            beneath: Vec::new(),
        }
    }
}

impl Page {
    pub(crate) fn read(id: &BlobId, blob: Blob) -> Result<Page, Error> {
        let digest = id.digest().to_vec();
        match blob.kind.as_str() {
            TREE => Page::of_entries(digest, blob.body),
            INDEX => Page::of_pages(digest, blob.body),
            other => Err(corrupt(TREE, &digest, format!("the blob is a {other}"))),
        }
    }

    fn of_entries(digest: Vec<u8>, bytes: Vec<u8>) -> Result<Page, Error> {
        let rows = Rows::of::<Node>(&bytes, 0).map_err(|why| unread(TREE, &digest, why))?;
        Ok(Page {
            digest,
            bytes,
            height: 0,
            rows,
            access: OnceCell::new(),
            beneath: Vec::new(),
        })
    }

    fn of_pages(digest: Vec<u8>, bytes: Vec<u8>) -> Result<Page, Error> {
        let rows = Rows::of::<Held>(&bytes, 1).map_err(|why| unread(INDEX, &digest, why))?;
        let height = bytes[0];
        let holds_pages = height > 0 && !rows.rows.is_empty();
        if !holds_pages {
            return Err(corrupt(INDEX, &digest, "it holds no page"));
        }
        let beneath = rows.rows.iter().map(|_| OnceCell::new()).collect();
        Ok(Page {
            digest,
            bytes,
            height,
            rows,
            access: OnceCell::new(),
            beneath,
        })
    }

    fn written(height: u8, bytes: Vec<u8>) -> Result<Page, Error> {
        match height {
            0 => Page::of_entries(Vec::new(), bytes),
            _ => Page::of_pages(Vec::new(), bytes),
        }
    }

    pub(crate) fn over(height: u8, pages: &BTreeMap<String, Option<Held>>) -> Result<Page, Error> {
        let none = Page {
            bytes: vec![height, 0, 0, 0, 0],
            height,
            rows: Rows::none(1 + COUNT),
            ..Page::default()
        };
        none.with_pages(pages)
    }

    pub(crate) fn height(&self) -> u8 {
        self.height
    }

    pub(crate) fn kind(&self) -> &'static str {
        match self.height {
            0 => TREE,
            _ => INDEX,
        }
    }

    pub(crate) fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    pub(crate) fn len(&self) -> usize {
        self.rows.rows.len()
    }

    pub(crate) fn count(&self) -> Count {
        self.rows.count
    }

    pub(crate) fn is_scant(&self) -> bool {
        self.bytes.len() < SCANT
    }

    fn unread(&self, why: io::Error) -> Error {
        unread(self.kind(), &self.digest, why)
    }

    pub(crate) fn node(&self, name: &str) -> Result<Option<Node>, Error> {
        let found = self.rows.at(&self.bytes, name);
        found.map_err(|why| self.unread(why))
    }

    pub(crate) fn name_at(&self, row: usize) -> Result<&str, Error> {
        let name = std::str::from_utf8(self.rows.rows[row].name(&self.bytes));
        name.map_err(|why| self.unread(io::Error::other(why)))
    }

    pub(crate) fn node_at(&self, row: usize) -> Result<(&str, Node), Error> {
        let read = self.rows.rows[row].read(&self.bytes);
        read.map_err(|why| self.unread(why))
    }

    pub(crate) fn page_at(&self, row: usize) -> Result<Held, Error> {
        let read = self.rows.rows[row].read(&self.bytes);
        read.map(|(_, held)| held).map_err(|why| self.unread(why))
    }

    pub(crate) fn beneath(&self, row: usize) -> &OnceCell<Page> {
        &self.beneath[row]
    }

    fn accesses(&self) -> Result<&Rows, Error> {
        if let Some(rows) = self.access.get() {
            return Ok(rows);
        }
        let rows = Rows::of::<Access>(&self.bytes, self.rows.end);
        let rows = rows.map_err(|why| self.unread(why))?;
        Ok(self.access.get_or_init(|| rows))
    }

    pub(crate) fn access(&self, name: &str) -> Result<Option<Access>, Error> {
        let found = self.accesses()?.at(&self.bytes, name);
        found.map_err(|why| self.unread(why))
    }

    pub(crate) fn first_from(&self, name: &str) -> usize {
        self.rows.first_from(&self.bytes, name.as_bytes())
    }

    pub(crate) fn first_after(&self, name: &str) -> usize {
        match self.rows.find(&self.bytes, name.as_bytes()) {
            Ok(found) => found + 1,
            Err(before) => before,
        }
    }

    pub(crate) fn reaching(&self, name: &str) -> usize {
        self.first_after(name).saturating_sub(1)
    }

    pub(crate) fn with_entries(
        &self,
        entries: &BTreeMap<String, Option<Node>>,
        access: &BTreeMap<String, Option<Access>>,
    ) -> Result<Page, Error> {
        let kept = self.accesses()?;
        let mut bytes = Vec::with_capacity(self.bytes.len());
        let rows = self.rows.write(&self.bytes, entries, &mut bytes);
        let rows = rows.map_err(|why| self.unread(why))?;
        let access = kept.write(&self.bytes, access, &mut bytes);
        let access = access.map_err(|why| self.unread(why))?;
        Ok(Page {
            bytes,
            rows,
            access: OnceCell::from(access),
            ..Page::default()
        })
    }

    pub(crate) fn with_pages(&self, pages: &BTreeMap<String, Option<Held>>) -> Result<Page, Error> {
        let mut bytes = vec![self.height];
        let rows = self.rows.write(&self.bytes, pages, &mut bytes);
        let rows = rows.map_err(|why| self.unread(why))?;
        let beneath = rows.rows.iter().map(|_| OnceCell::new()).collect();
        Ok(Page {
            bytes,
            height: self.height,
            rows,
            beneath,
            ..Page::default()
        })
    }

    pub(crate) fn joined(&self, next: &Page) -> Result<Page, Error> {
        let whole = |page: &'_ Page| 0..page.len();
        self.with_rows_of(&[(self, whole(self)), (next, whole(next))])
    }

    pub(crate) fn cut(self) -> Result<Vec<Page>, Error> {
        if self.bytes.len() <= FULL {
            return Ok(vec![self]);
        }
        let from = self.rows.starts(0);
        let whole = (self.rows.end - from).max(1) as u64;
        let pages = self.bytes.len().div_ceil(CUT_TO) as u64;
        let page_of = |row: &Row| (row.at - from) as u64 * pages / whole;
        let mut start = 0;
        (self.rows.rows)
            .chunk_by(|one, next| page_of(one) == page_of(next))
            .map(|rows| {
                let range = start..start + rows.len();
                start = range.end;
                self.with_rows_of(&[(&self, range)])
            })
            .collect()
    }

    fn with_rows_of(&self, parts: &[(&Page, Range<usize>)]) -> Result<Page, Error> {
        let mut bytes = Vec::new();
        let is_an_index = self.height > 0;
        if is_an_index {
            bytes.push(self.height);
        }
        let rows = parts.iter().map(|(page, range)| Span {
            rows: &page.rows,
            bytes: &page.bytes,
            range: range.clone(),
        });
        one_after_another(&rows.collect::<Vec<_>>(), &mut bytes);
        if !is_an_index {
            let access = parts.iter().map(|(page, range)| page.access_of(range));
            let access = access.collect::<Result<Vec<_>, Error>>()?;
            one_after_another(&access, &mut bytes);
        }
        Page::written(self.height, bytes)
    }

    fn access_of(&self, entries: &Range<usize>) -> Result<Span<'_>, Error> {
        let rows = self.accesses()?;
        let first_of = |entry: usize| match self.rows.rows.get(entry) {
            Some(row) if entry > 0 => rows.first_from(&self.bytes, row.name(&self.bytes)),
            Some(_) => 0,
            None => rows.rows.len(),
        };
        Ok(Span {
            rows,
            bytes: &self.bytes,
            range: first_of(entries.start)..first_of(entries.end),
        })
    }
}

fn unread(kind: &str, digest: &[u8], why: io::Error) -> Error {
    corrupt(kind, digest, why.to_string())
}
