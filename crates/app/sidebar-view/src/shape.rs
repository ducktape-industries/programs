//! The sidebar's own shape in the view's store, apart per device, network and account: the way picked,
//! what was unfolded or folded in Workspace and Resources, Desk's fold and height and what it stood as,
//! whether something waited on the reader and whether that is unfolded, the apps last opened and what
//! Workspace's entries were called. Read once as the view starts or a new account is seated.
use std::collections::BTreeSet;

use borsh::BorshSerialize;
use view::store::Store;

use crate::coming::Stood;
use crate::recent::Recent;
use crate::titles::Known;
use crate::workspace::Holder;
use crate::{Mode, Node, kept_under};

const MODE: &str = "shape/mode";
const DESK_FOLDED: &str = "shape/desk-folded";
const DESK_HEIGHT: &str = "shape/desk-height";
const WAITS_UNFOLDED: &str = "shape/waits-unfolded";
const WAITED: &str = "shape/waited";
const STOOD: &str = "shape/stood";
const RECENT: &str = "shape/recent";
const KNOWN: &str = "shape/known";
const HELD: &str = "shape/held/";
const CLOSED: &str = "shape/closed/";
const NODE: &str = "shape/node/";

/// What the store answered for the shape: the shape it keeps, no shape kept yet, or no answer.
pub(crate) enum Read {
    Kept(Shape),
    Nothing,
    Refused,
}

/// The sidebar's shape as the store keeps it.
#[derive(Default)]
pub(crate) struct Shape {
    pub(crate) mode: Mode,
    pub(crate) opened: BTreeSet<Holder>,
    pub(crate) closed: BTreeSet<Holder>,
    pub(crate) unfolded: BTreeSet<Node>,
    pub(crate) desk_folded: bool,
    pub(crate) desk_height: Option<f32>,
    pub(crate) waits_unfolded: bool,
    pub(crate) waited: bool,
    pub(crate) stood: Option<Stood>,
    pub(crate) recent: Recent,
    pub(crate) known: Known,
}

impl Shape {
    pub(crate) async fn read(store: &Store) -> Read {
        let mode = match store.get::<Mode>(MODE).await {
            Ok(Some(mode)) => mode,
            Ok(None) => return Read::Nothing,
            Err(_) => return Read::Refused,
        };
        let desk_folded = store.get::<bool>(DESK_FOLDED).await.ok().flatten();
        let waits_unfolded = store.get::<bool>(WAITS_UNFOLDED).await.ok().flatten();
        let waited = store.get::<bool>(WAITED).await.ok().flatten();
        Read::Kept(Shape {
            mode,
            opened: kept_under::<Holder>(store, HELD)
                .await
                .into_values()
                .collect(),
            closed: kept_under::<Holder>(store, CLOSED)
                .await
                .into_values()
                .collect(),
            unfolded: kept_under::<Node>(store, NODE)
                .await
                .into_values()
                .collect(),
            desk_folded: desk_folded.unwrap_or_default(),
            desk_height: store.get::<f32>(DESK_HEIGHT).await.ok().flatten(),
            waits_unfolded: waits_unfolded.unwrap_or_default(),
            waited: waited.unwrap_or_default(),
            stood: store.get::<Stood>(STOOD).await.ok().flatten(),
            recent: (store.get::<Recent>(RECENT).await.ok().flatten()).unwrap_or_default(),
            known: (store.get::<Known>(KNOWN).await.ok().flatten()).unwrap_or_default(),
        })
    }

    pub(crate) fn keep(&self, store: &Store) {
        keep_mode(store, self.mode);
        for holder in &self.opened {
            keep_held(store, holder, true);
        }
        for holder in &self.closed {
            keep_held(store, holder, false);
        }
        for node in &self.unfolded {
            keep_node(store, node, true);
        }
        keep_desk_folded(store, self.desk_folded);
        if let Some(height) = self.desk_height {
            keep_desk_height(store, height);
        }
        keep_waits_unfolded(store, self.waits_unfolded);
        keep_waited(store, self.waited);
        if let Some(stood) = &self.stood {
            keep_stood(store, stood);
        }
        if self.recent != Recent::default() {
            keep_recent(store, &self.recent);
        }
        if self.known != Known::default() {
            keep_known(store, &self.known);
        }
    }
}

pub(crate) fn keep_mode(store: &Store, mode: Mode) {
    store.set(MODE, &mode);
}

pub(crate) fn keep_held(store: &Store, holder: &Holder, unfolded: bool) {
    keep_one(store, HELD, holder, unfolded);
    keep_one(store, CLOSED, holder, !unfolded);
}

pub(crate) fn keep_node(store: &Store, node: &Node, unfolded: bool) {
    keep_one(store, NODE, node, unfolded);
}

pub(crate) fn keep_desk_folded(store: &Store, folded: bool) {
    keep_true(store, DESK_FOLDED, folded);
}

pub(crate) fn keep_waits_unfolded(store: &Store, unfolded: bool) {
    keep_true(store, WAITS_UNFOLDED, unfolded);
}

pub(crate) fn keep_waited(store: &Store, waited: bool) {
    keep_true(store, WAITED, waited);
}

pub(crate) fn keep_desk_height(store: &Store, height: f32) {
    store.set(DESK_HEIGHT, &height);
}

pub(crate) fn keep_stood(store: &Store, stood: &Stood) {
    store.set(STOOD, stood);
}

pub(crate) fn keep_recent(store: &Store, recent: &Recent) {
    store.set(RECENT, recent);
}

pub(crate) fn keep_known(store: &Store, known: &Known) {
    store.set(KNOWN, known);
}

fn keep_true(store: &Store, key: &str, is_so: bool) {
    match is_so {
        true => store.set(key, &true),
        false => store.remove(key),
    }
}

fn keep_one<T: BorshSerialize>(store: &Store, prefix: &str, value: &T, kept: bool) {
    let hex: String = (view::methods::encode(value).iter())
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let key = format!("{prefix}{hex}");
    match kept {
        true => store.set(&key, value),
        false => store.remove(&key),
    }
}
