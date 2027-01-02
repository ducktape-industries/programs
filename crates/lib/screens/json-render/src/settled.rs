//! The ops a reader settled on a view's screens, each held as its mark: a digest of the screen that
//! asked and the words it would send. A mark knows the op again and says nothing of it, so what a
//! private place asked is not on the device to read.
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::future::Future;

use borsh::{BorshDeserialize, BorshSerialize};
use sha2::{Digest, Sha256};
use view::prelude::Error;
use view::{Host, store};

/// What became of an op held for approval, shown in place of the press that asked for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Settled {
    /// approved, and how it ended is not known yet
    Sending,
    /// approved and sent
    Approved,
    /// the reader cancelled or rejected it
    Cancelled,
    /// approved, and whether it ran cannot be told
    InDoubt,
}

pub(crate) type Mark = [u8; 32];

/// A settled op as the device keeps it. Its first two were a `bool` that said whether it was sent,
/// in the same bytes; a kept record holds each by its place here, so a new one goes last.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub(crate) enum Kept {
    Cancelled,
    Approved,
    InDoubt,
}

impl From<Kept> for Settled {
    fn from(kept: Kept) -> Self {
        match kept {
            Kept::Cancelled => Self::Cancelled,
            Kept::Approved => Self::Approved,
            Kept::InDoubt => Self::InDoubt,
        }
    }
}

impl From<Settled> for Kept {
    fn from(settled: Settled) -> Self {
        match settled {
            Settled::Cancelled => Self::Cancelled,
            Settled::Approved => Self::Approved,
            Settled::Sending | Settled::InDoubt => Self::InDoubt,
        }
    }
}

type Marks = BTreeMap<Mark, Kept>;

/// The record a view kept before marks: each screen's key, and each op in its own words.
type Words = BTreeMap<String, BTreeMap<String, bool>>;

/// What one reader settled on every screen of a view, and where their device keeps it: an op is on
/// it from the moment it is approved, so one whose view closed before its answer is not offered
/// again.
#[derive(Default)]
pub(crate) struct Record {
    key: Option<String>,
    ops: RefCell<BTreeMap<Mark, Settled>>,
    is_read: Cell<bool>,
    is_unsaved: Cell<bool>,
}

impl Record {
    pub(crate) fn at(key: Option<String>) -> Self {
        Self {
            key,
            ..Self::default()
        }
    }

    pub(crate) fn key(&self) -> Option<&str> {
        self.key.as_deref()
    }

    pub(crate) fn of(&self, mark: &Mark) -> Option<Settled> {
        self.ops.borrow().get(mark).copied()
    }

    pub(crate) fn settle(&self, mark: Mark, settled: Settled) {
        self.ops.borrow_mut().insert(mark, settled);
        self.is_unsaved.set(true);
    }

    pub(crate) fn forget(&self, mark: &Mark) {
        self.ops.borrow_mut().remove(mark);
        self.is_unsaved.set(true);
    }

    pub(crate) fn take(&self, kept: BTreeMap<Mark, Settled>) {
        let mut ops = self.ops.borrow_mut();
        for (mark, settled) in kept {
            ops.entry(mark).or_insert(settled);
        }
        self.is_read.set(true);
    }

    pub(crate) fn save(&self, host: &Host) {
        let Some(key) = self.key().filter(|_| self.is_read.get()) else {
            return;
        };
        if !self.is_unsaved.replace(false) {
            return;
        }
        let ops = self.ops.borrow();
        let marks = ops.iter().map(|(mark, settled)| (*mark, (*settled).into()));
        store::set(host, &marks_key(key), Some(&marks.collect::<Marks>()));
    }
}

pub(crate) fn mark(screen: &str, words: &str) -> Mark {
    let screen = Sha256::digest(screen);
    let digest = Sha256::new().chain_update(screen).chain_update(words);
    digest.finalize().into()
}

fn marks_key(key: &str) -> String {
    format!("{key}/marks")
}

pub(crate) fn read(
    host: &Host,
    key: &str,
) -> impl Future<Output = Result<BTreeMap<Mark, Settled>, Error>> + 'static + use<> {
    let marks = store::get::<Marks>(host, &marks_key(key));
    let words = store::get::<Words>(host, key);
    let (host, key) = (host.clone(), key.to_owned());
    async move {
        let mut marks = marks.await?.unwrap_or_default();
        if let Some(words) = words.await? {
            let ops = words.iter().flat_map(|(screen, ops)| {
                let marked = ops.iter();
                marked.map(move |(words, sent)| {
                    let kept = match sent {
                        true => Kept::Approved,
                        false => Kept::Cancelled,
                    };
                    (mark(screen, words), kept)
                })
            });
            marks.extend(ops);
            store::set(&host, &marks_key(&key), Some(&marks));
            store::remove(&host, &key);
        }
        let settled = marks.into_iter().map(|(mark, kept)| (mark, kept.into()));
        Ok(settled.collect())
    }
}
