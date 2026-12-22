//! The ops a reader settled on a view's screens, each held as its mark: a digest of the screen that
//! asked and the words it would send. A mark knows the op again and says nothing of it, so what a
//! private place asked is not on the device to read.
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::future::Future;
use std::rc::Rc;

use sha2::{Digest, Sha256};
use view::prelude::Error;
use view::{Host, store};

/// What became of an op held for approval, shown in place of the press that asked for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Settled {
    /// approved, and the host is sending it
    Sending,
    /// approved and sent
    Approved,
    /// the reader cancelled or rejected it
    Cancelled,
}

pub(crate) type Mark = [u8; 32];

/// What every screen of a view settled, one map they share.
pub(crate) type SettledOps = Rc<RefCell<BTreeMap<Mark, Settled>>>;

/// The ops sent (true) or cancelled (false), as the device keeps them.
type Marks = BTreeMap<Mark, bool>;

/// The record a view kept before marks: each screen's key, and each op in its own words.
type Words = BTreeMap<String, BTreeMap<String, bool>>;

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
                marked.map(move |(words, sent)| (mark(screen, words), *sent))
            });
            marks.extend(ops);
            store::set(&host, &marks_key(&key), Some(&marks));
            store::remove(&host, &key);
        }
        let settled = marks.into_iter().map(|(mark, sent)| match sent {
            true => (mark, Settled::Approved),
            false => (mark, Settled::Cancelled),
        });
        Ok(settled.collect())
    }
}

pub(crate) fn keep(host: &Host, key: &str, settled: &SettledOps) {
    let settled = settled.borrow();
    let ended = settled
        .iter()
        .filter(|(_, settled)| **settled != Settled::Sending);
    let marks = ended.map(|(mark, settled)| (*mark, *settled == Settled::Approved));
    store::set(host, &marks_key(key), Some(&marks.collect::<Marks>()));
}
