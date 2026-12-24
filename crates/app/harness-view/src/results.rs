//! A read tool's result as a transcript draws it: the words of the blob harness kept it as, each
//! blob read with `blob.get` once and kept while its frame is held, and a read that failed asked
//! again only when its thread moves.
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use harness_contract::BlobId;
use view::methods::BlobGet;
use view::pictures::blob_get_id;
use view::prelude::*;

use crate::talk::Talk;

const READING: &str = "Reading this result from the network";
const GONE: &str = "The network no longer holds this result";
const NO_RESULT: &str = "This result's blob holds no read result";

#[derive(Default)]
pub(crate) struct Results {
    held: BTreeMap<BlobId, Kept>,
    unread: BTreeMap<BlobId, Arc<str>>,
    reading: BTreeMap<BlobId, Task<()>>,
}

#[derive(Clone, PartialEq)]
pub(crate) enum Kept {
    Reading,
    Gone,
    Unread(Arc<str>),
    Text(Arc<str>),
}

impl Kept {
    pub(crate) fn words(&self) -> &str {
        match self {
            Kept::Reading => READING,
            Kept::Gone => GONE,
            Kept::Unread(words) | Kept::Text(words) => words,
        }
    }

    pub(crate) fn failed(&self) -> bool {
        matches!(self, Kept::Gone | Kept::Unread(_))
    }

    pub(crate) fn landed(&self) -> bool {
        matches!(self, Kept::Text(_))
    }
}

fn kept(body: Option<Vec<u8>>) -> Kept {
    let Some(body) = body else {
        return Kept::Gone;
    };
    match harness_contract::result_text(&body) {
        Some(text) => Kept::Text(text.into()),
        None => Kept::Unread(NO_RESULT.into()),
    }
}

impl Results {
    pub(crate) fn get(&self, blob: &BlobId) -> Kept {
        let refused = || self.unread.get(blob).cloned().map(Kept::Unread);
        let held = self.held.get(blob).cloned();
        held.or_else(refused).unwrap_or(Kept::Reading)
    }

    fn is_asked(&self, blob: &BlobId) -> bool {
        self.held.contains_key(blob)
            || self.unread.contains_key(blob)
            || self.reading.contains_key(blob)
    }

    fn landed(&mut self, blob: BlobId, body: Result<Option<Vec<u8>>, Error>) {
        self.reading.remove(&blob);
        match body {
            Ok(body) => {
                self.held.insert(blob, kept(body));
            }
            Err(error) => {
                let why = format!("Could not read this result: {}", error.message);
                self.unread.insert(blob, why.into());
            }
        }
    }

    pub(crate) fn keep(&mut self, blobs: &BTreeSet<BlobId>) {
        self.held.retain(|blob, _| blobs.contains(blob));
        self.unread.retain(|blob, _| blobs.contains(blob));
        self.reading.retain(|blob, _| blobs.contains(blob));
    }

    /// Whether any was refused, each of which is asked for again as the next read finds it.
    pub(crate) fn forget_refused(&mut self) -> bool {
        !std::mem::take(&mut self.unread).is_empty()
    }
}

impl Talk {
    pub(crate) fn read_result(&mut self, blob: BlobId, cx: &mut Context<Self>) {
        if self.results.is_asked(&blob) {
            return;
        }
        let ask = cx.host().ask::<BlobGet>(blob_get_id(&blob));
        let reading = cx.land(ask, move |talk, body, cx| {
            talk.results.landed(blob, body);
            cx.notify();
        });
        self.results.reading.insert(blob, reading);
    }
}
