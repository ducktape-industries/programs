//! The rows a query read of one program, as a node keeps them for a question that stands: a scan that
//! filled its limit read no further than the last row it took.

use std::collections::BTreeSet;

use abi::Entry;

use crate::{Order, Range};

#[derive(Clone, Debug, Default)]
pub(crate) struct RowsRead {
    keys: BTreeSet<Vec<u8>>,
    ranges: Vec<Range>,
}

impl RowsRead {
    pub(crate) fn key(&mut self, key: Vec<u8>) {
        self.keys.insert(key);
    }

    pub(crate) fn range(&mut self, mut range: Range, entries: &[Entry]) {
        let full = range
            .limit
            .is_some_and(|limit| entries.len() as u64 >= limit);
        if let Some(last) = entries.last().filter(|_| full) {
            match range.order {
                Order::Ascending => range.end = Some([last.key.as_slice(), &[0]].concat()),
                Order::Descending => range.start = last.key.clone(),
            }
        }
        self.ranges.push(range);
    }

    pub(crate) fn holds(&self, key: &[u8]) -> bool {
        self.keys.contains(key) || self.ranges.iter().any(|range| range.admits(key))
    }
}
