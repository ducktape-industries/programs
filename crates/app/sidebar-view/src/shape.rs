//! What the sidebar keeps of its own shape in the view's store, apart per device, network and
//! account: the way picked, each Workspace folder or entry and Resources list left unfolded, Desk's
//! fold and height, and the apps last opened. Read once as the view starts or a new account is seated.
use std::collections::BTreeSet;

use borsh::BorshSerialize;
use view::store::Store;

use crate::recent::Recent;
use crate::workspace::Holder;
use crate::{Mode, Node, kept_under};

const MODE: &str = "shape/mode";
const DESK_FOLDED: &str = "shape/desk-folded";
const DESK_HEIGHT: &str = "shape/desk-height";
const RECENT: &str = "shape/recent";
const HELD: &str = "shape/held/";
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
    pub(crate) unfolded: BTreeSet<Node>,
    pub(crate) desk_folded: bool,
    pub(crate) desk_height: Option<f32>,
    pub(crate) recent: Recent,
}

impl Shape {
    pub(crate) async fn read(store: &Store) -> Read {
        let mode = match store.get::<Mode>(MODE).await {
            Ok(Some(mode)) => mode,
            Ok(None) => return Read::Nothing,
            Err(_) => return Read::Refused,
        };
        let desk_folded = store.get::<bool>(DESK_FOLDED).await.ok().flatten();
        Read::Kept(Shape {
            mode,
            opened: kept_under::<Holder>(store, HELD)
                .await
                .into_values()
                .collect(),
            unfolded: kept_under::<Node>(store, NODE)
                .await
                .into_values()
                .collect(),
            desk_folded: desk_folded.unwrap_or_default(),
            desk_height: store.get::<f32>(DESK_HEIGHT).await.ok().flatten(),
            recent: (store.get::<Recent>(RECENT).await.ok().flatten()).unwrap_or_default(),
        })
    }

    pub(crate) fn keep(&self, store: &Store) {
        keep_mode(store, self.mode);
        for holder in &self.opened {
            keep_held(store, holder, true);
        }
        for node in &self.unfolded {
            keep_node(store, node, true);
        }
        keep_desk_folded(store, self.desk_folded);
        if let Some(height) = self.desk_height {
            keep_desk_height(store, height);
        }
        if self.recent != Recent::default() {
            keep_recent(store, &self.recent);
        }
    }
}

pub(crate) fn keep_mode(store: &Store, mode: Mode) {
    store.set(MODE, &mode);
}

pub(crate) fn keep_held(store: &Store, holder: &Holder, unfolded: bool) {
    keep_one(store, HELD, holder, unfolded);
}

pub(crate) fn keep_node(store: &Store, node: &Node, unfolded: bool) {
    keep_one(store, NODE, node, unfolded);
}

pub(crate) fn keep_desk_folded(store: &Store, folded: bool) {
    match folded {
        true => store.set(DESK_FOLDED, &true),
        false => store.remove(DESK_FOLDED),
    }
}

pub(crate) fn keep_desk_height(store: &Store, height: f32) {
    store.set(DESK_HEIGHT, &height);
}

pub(crate) fn keep_recent(store: &Store, recent: &Recent) {
    store.set(RECENT, recent);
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
