//! A read tool's result as a transcript draws it: the words of the blob harness kept it as, each
//! blob read with `blob.get` once and kept while its frame is held, and a read that failed asked
//! again only when its thread moves.
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use harness_contract::BlobId;
use view::Task;
use view::methods::BlobGet;
use view::pictures::blob_get_id;
use view::prelude::*;

const READING: &str = "Reading this result from the network";
const GONE: &str = "The network no longer holds this result";
const NO_RESULT: &str = "This result's blob holds no read result";

#[derive(Default)]
pub(crate) struct Results {
    held: BTreeMap<BlobId, Kept>,
    unread: BTreeMap<BlobId, Arc<str>>,
    reading: BTreeMap<BlobId, Task<()>>,
}

#[derive(Clone)]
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
    pub(crate) fn get(&mut self, blob: &BlobId, cx: &mut Context<Self>) -> Kept {
        if let Some(kept) = self.held.get(blob) {
            return kept.clone();
        }
        if let Some(why) = self.unread.get(blob) {
            return Kept::Unread(why.clone());
        }
        if self.reading.contains_key(blob) {
            return Kept::Reading;
        }
        let ask = cx.host().ask::<BlobGet>(blob_get_id(blob));
        let id = *blob;
        let task = cx.spawn(async move |this, cx| {
            let landed = ask.await;
            let _ = this.update(cx, |results, cx| {
                results.reading.remove(&id);
                match landed {
                    Ok(body) => {
                        results.held.insert(id, kept(body));
                    }
                    Err(error) => {
                        let why = format!("Could not read this result: {}", error.message);
                        results.unread.insert(id, why.into());
                    }
                }
                cx.notify();
            });
        });
        self.reading.insert(id, task);
        Kept::Reading
    }

    pub(crate) fn keep(&mut self, blobs: &BTreeSet<BlobId>) {
        self.held.retain(|blob, _| blobs.contains(blob));
        self.unread.retain(|blob, _| blobs.contains(blob));
        self.reading.retain(|blob, _| blobs.contains(blob));
    }

    pub(crate) fn read_again(&mut self, cx: &mut Context<Self>) {
        if !self.unread.is_empty() {
            self.unread.clear();
            cx.notify();
        }
    }
}
