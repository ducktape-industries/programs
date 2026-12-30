//! What the words of a wait need beside the wait itself, kept current for one view: what the program of
//! each link waited on calls it. The view hands `follow_waits` exactly the waits it draws.
use view::labels::Labels;
use view::prelude::*;

use crate::Hold;

#[derive(Default)]
pub struct Waits {
    chain: String,
    labels: Labels,
}

/// What says waits, a view or an entity it draws, and where it keeps what their words need.
pub trait SaysWaits: 'static {
    fn waits(&mut self) -> &mut Waits;
}

impl SaysWaits for Waits {
    fn waits(&mut self) -> &mut Waits {
        self
    }
}

pub fn follow_waits<V: SaysWaits>(
    view: &mut V,
    chain: &str,
    holds: Vec<Hold>,
    cx: &mut Context<V>,
) {
    let links = holds.into_iter().filter_map(|hold| match hold {
        Hold::Link(link) => Some(link),
        Hold::Account(_) | Hold::Accounts(_) | Hold::Words(_) => None,
    });
    let links: Vec<String> = links.collect();
    let waits = view.waits();
    if waits.chain != chain {
        *waits = Waits {
            chain: chain.to_owned(),
            ..Waits::default()
        };
    }
    let limit = links.len() as u64;
    let of: fn(&mut V) -> &mut Labels = |view| &mut view.waits().labels;
    waits.labels.show(chain, links, limit, cx, of);
}

impl Waits {
    pub(crate) fn called(&self, link: &str) -> String {
        self.labels.shown(link)
    }
}
