//! What moved in a program, followed by the reads that show it: a view names what it reads, and of
//! each block of the program it is handed the keys that wrote it, or nothing.
use std::future::ready;

use futures::{Stream, StreamExt};
use program::{Interface, Reads};

use crate::host::{Error, Host};
use crate::methods::{Change, NamedChanges};
use crate::{Context, Task};

type Item = Result<Option<Change>, Error>;

impl Host {
    /// The blocks of `program` that wrote what `reads` read, each with those keys alone; `None`
    /// when any other may have been missed: read everything again. It stands from this call, so
    /// ask what it covers after it.
    pub fn changes(
        &self,
        program: &str,
        reads: &[&dyn Reads],
    ) -> impl Stream<Item = Item> + Unpin + 'static + use<> {
        let under: Option<Vec<_>> = reads.iter().map(|read| read.read_under(program)).collect();
        self.written_under(program, under.map(|under| under.concat()))
    }

    pub(crate) fn written_under(
        &self,
        program: &str,
        under: Option<Vec<Vec<u8>>>,
    ) -> impl Stream<Item = Item> + Unpin + 'static + use<> {
        self.subscribe::<NamedChanges>(program.to_owned())
            .filter_map(move |item| {
                ready(match (item, &under) {
                    (Ok(Some(change)), Some(under)) => wrote(change, under).map(|it| Ok(Some(it))),
                    (item, _) => Some(item),
                })
            })
    }
}

fn wrote(mut change: Change, under: &[Vec<u8>]) -> Option<Change> {
    (change.keys).retain(|key| under.iter().any(|prefix| key.starts_with(prefix)));
    (!change.keys.is_empty()).then_some(change)
}

impl<V: 'static> Context<'_, V> {
    /// Runs `each` for every block of `P` that wrote what `reads` read, with those keys alone:
    /// name each query the view reads again on a block of `P`, or its table.
    pub fn follow_reads<P: Interface>(
        &mut self,
        reads: &[&dyn Reads],
        each: impl FnMut(&mut V, Result<Option<Change>, Error>, &mut Context<V>) + 'static,
    ) -> Task<()> {
        self.follow_reads_of(P::NAME, reads, each)
    }

    /// [`follow_reads`](Self::follow_reads) of a program named when the view runs.
    pub fn follow_reads_of(
        &mut self,
        program: &str,
        reads: &[&dyn Reads],
        each: impl FnMut(&mut V, Result<Option<Change>, Error>, &mut Context<V>) + 'static,
    ) -> Task<()> {
        let changes = self.host().changes(program, reads);
        self.follow_items(changes, each, |_, _, _| {})
    }
}

#[cfg(test)]
mod tests;
