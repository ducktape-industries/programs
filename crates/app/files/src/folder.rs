//! A folder on the bytes its blob holds: its entries, then who made each, both in the order of
//! their names (`objects::Tree`). A name is sought there and a change written where it belongs,
//! so what else stands in the folder is counted past and never built.
use std::cell::OnceCell;
use std::collections::BTreeMap;
use std::io;

use ::program::{BlobId, Error, corrupt};
use borsh::{BorshDeserialize, BorshSerialize};

use crate::Node;
use crate::objects::{Access, TREE, Tree};

const COUNT: usize = size_of::<u32>();

/// Where one row stands: its name's length and its name from `at`, and what it holds from `named`.
struct Row {
    at: usize,
    named: usize,
}

/// The rows of one of a folder's two maps, and where the last one ends.
struct Rows {
    rows: Vec<Row>,
    end: usize,
}

impl Row {
    fn name<'b>(&self, bytes: &'b [u8]) -> &'b [u8] {
        &bytes[self.at + COUNT..self.named]
    }

    fn read<'b, T: BorshDeserialize>(&self, bytes: &'b [u8]) -> io::Result<(&'b str, T)> {
        let name = std::str::from_utf8(self.name(bytes)).map_err(io::Error::other)?;
        Ok((name, T::deserialize(&mut &bytes[self.named..])?))
    }
}

impl Rows {
    fn of<T: BorshDeserialize>(bytes: &[u8], from: usize) -> io::Result<Rows> {
        let mut rest = &bytes[from..];
        let count = u32::deserialize(&mut rest)?;
        let mut rows = Vec::new();
        for _ in 0..count {
            let at = bytes.len() - rest.len();
            let length = u32::deserialize(&mut rest)? as usize;
            let (_, past_its_name) = rest
                .split_at_checked(length)
                .ok_or(io::ErrorKind::UnexpectedEof)?;
            rest = past_its_name;
            let named = bytes.len() - rest.len();
            T::deserialize(&mut rest)?;
            rows.push(Row { at, named });
        }
        let end = bytes.len() - rest.len();
        Ok(Rows { rows, end })
    }

    fn starts(&self, row: usize) -> usize {
        self.rows.get(row).map_or(self.end, |row| row.at)
    }

    fn find(&self, bytes: &[u8], name: &str) -> Result<usize, usize> {
        self.rows
            .binary_search_by(|row| row.name(bytes).cmp(name.as_bytes()))
    }

    fn at<T: BorshDeserialize>(&self, bytes: &[u8], name: &str) -> io::Result<Option<T>> {
        let Ok(found) = self.find(bytes, name) else {
            return Ok(None);
        };
        let (_, held) = self.rows[found].read(bytes)?;
        Ok(Some(held))
    }

    fn write<T: BorshSerialize>(
        &self,
        bytes: &[u8],
        changes: &BTreeMap<String, Option<T>>,
        out: &mut Vec<u8>,
    ) -> u64 {
        let counted = out.len();
        out.extend_from_slice(&[0; COUNT]);
        let mut count = self.rows.len();
        let mut unwritten = self.starts(0);
        for (name, now) in changes {
            let (row, past) = match self.find(bytes, name) {
                Ok(found) => (found, found + 1),
                Err(before) => (before, before),
            };
            out.extend_from_slice(&bytes[unwritten..self.starts(row)]);
            unwritten = self.starts(past);
            count -= past - row;
            if let Some(now) = now {
                out.extend(abi::encode(&(name, now)));
                count += 1;
            }
        }
        out.extend_from_slice(&bytes[unwritten..self.end]);
        out[counted..counted + COUNT].copy_from_slice(&(count as u32).to_le_bytes());
        count as u64
    }
}

pub(crate) struct Folder {
    digest: Vec<u8>,
    bytes: Vec<u8>,
    entries: Rows,
    access: OnceCell<Rows>,
}

impl Default for Folder {
    fn default() -> Folder {
        Folder {
            digest: Vec::new(),
            bytes: abi::encode(&Tree::default()),
            entries: Rows {
                rows: Vec::new(),
                end: COUNT,
            },
            access: OnceCell::new(),
        }
    }
}

/// A folder's entries in the order of their names, each built as it is reached.
pub(crate) struct Nodes<'f> {
    folder: &'f Folder,
    rows: std::slice::Iter<'f, Row>,
}

impl<'f> Iterator for Nodes<'f> {
    type Item = Result<(&'f str, Node), Error>;

    fn next(&mut self) -> Option<Self::Item> {
        let read = self.rows.next()?.read(&self.folder.bytes);
        Some(read.map_err(|why| unread(&self.folder.digest, why)))
    }
}

fn unread(digest: &[u8], why: io::Error) -> Error {
    corrupt(TREE, digest, why.to_string())
}

impl Folder {
    pub(crate) fn read(id: &BlobId, bytes: Vec<u8>) -> Result<Folder, Error> {
        let digest = id.digest().to_vec();
        let entries = Rows::of::<Node>(&bytes, 0).map_err(|why| unread(&digest, why))?;
        Ok(Folder {
            digest,
            bytes,
            entries,
            access: OnceCell::new(),
        })
    }

    pub(crate) fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    pub(crate) fn count(&self) -> u64 {
        self.entries.rows.len() as u64
    }

    pub(crate) fn node(&self, name: &str) -> Result<Option<Node>, Error> {
        let found = self.entries.at(&self.bytes, name);
        found.map_err(|why| unread(&self.digest, why))
    }

    pub(crate) fn nodes(&self) -> Nodes<'_> {
        self.nodes_from("")
    }

    pub(crate) fn nodes_from(&self, name: &str) -> Nodes<'_> {
        let (Ok(first) | Err(first)) = self.entries.find(&self.bytes, name);
        self.nodes_at(first)
    }

    pub(crate) fn nodes_after(&self, name: &str) -> Nodes<'_> {
        self.nodes_at(match self.entries.find(&self.bytes, name) {
            Ok(found) => found + 1,
            Err(before) => before,
        })
    }

    fn nodes_at(&self, first: usize) -> Nodes<'_> {
        Nodes {
            folder: self,
            rows: self.entries.rows[first..].iter(),
        }
    }

    fn accesses(&self) -> Result<&Rows, Error> {
        if let Some(rows) = self.access.get() {
            return Ok(rows);
        }
        let rows = Rows::of::<Access>(&self.bytes, self.entries.end)
            .map_err(|why| unread(&self.digest, why))?;
        Ok(self.access.get_or_init(|| rows))
    }

    pub(crate) fn access(&self, name: &str) -> Result<Option<Access>, Error> {
        let found = self.accesses()?.at(&self.bytes, name);
        found.map_err(|why| unread(&self.digest, why))
    }

    pub(crate) fn with(
        &self,
        entries: &BTreeMap<String, Option<Node>>,
        access: &BTreeMap<String, Option<Access>>,
    ) -> Result<(Vec<u8>, u64), Error> {
        let mut out = Vec::with_capacity(self.bytes.len());
        let count = self.entries.write(&self.bytes, entries, &mut out);
        self.accesses()?.write(&self.bytes, access, &mut out);
        Ok((out, count))
    }
}
