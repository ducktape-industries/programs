//! Follow each session's own resource and what it waits for. A view gives `follow_owners` the
//! resources of the sessions it draws, then `follow_waits` the waits whose names it needs.
use std::collections::{BTreeMap, BTreeSet};

use agents_trait::Work;
use resource_trait::{Address, Resource};
use store::standings::Standing;
use view::labels::{Labels, Standings};
use view::prelude::*;

use crate::{Hold, Stands, Stood, Turns};

#[derive(Default)]
pub struct Waits {
    chain: String,
    labels: Labels,
    links: BTreeMap<Resource, Reread<Option<String>>>,
    owners: Standings,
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

fn held_for(row: &Work) -> Option<&Resource> {
    let held = row.held_for.as_ref()?;
    (!held.is_a_room).then_some(&held.at.resource)
}

/// The resources of the sessions shown, not the resource they are shown beside.
pub fn session_owners<'a>(rows: impl IntoIterator<Item = &'a Work>) -> BTreeSet<Resource> {
    rows.into_iter().filter_map(held_for).cloned().collect()
}

/// Follow the path each owner gives its resource, then ask each program about its paths together.
pub fn follow_owners<V: SaysWaits>(
    view: &mut V,
    chain: &str,
    owners: BTreeSet<Resource>,
    cx: &mut Context<V>,
) {
    let waits = view.waits();
    waits.on(chain);
    waits.links.retain(|resource, _| owners.contains(resource));
    for resource in owners {
        if !view.waits().links.contains_key(&resource) {
            follow_path(view, resource, cx);
        }
    }
    let waits = view.waits();
    let links: Vec<_> = waits
        .links
        .values()
        .filter_map(|read| read.ready()?.clone())
        .collect();
    let limit = links.len() as u64;
    let of: fn(&mut V) -> &mut Standings = |view| &mut view.waits().owners;
    waits.owners.show(chain, links, limit, cx, of);
}

fn follow_path<V: SaysWaits>(view: &mut V, resource: Resource, cx: &mut Context<V>) {
    let chain = view.waits().chain.clone();
    let key = resource.clone();
    let at = Address::of(resource.clone());
    cx.reread(
        view,
        move |view| view.waits().links.entry(key.clone()).or_default(),
        move |_, reading| {
            let host = reading.host();
            async move {
                let named = crate::at_work::called(&host, &chain, &at).await;
                Ok(named.and_then(|(_, link)| link))
            }
        },
        move |view, cx| follow_path(view, resource, cx),
    );
}

pub fn follow_waits<V: SaysWaits>(
    view: &mut V,
    chain: &str,
    holds: Vec<Hold>,
    cx: &mut Context<V>,
) {
    let links = holds.into_iter().filter_map(|hold| match hold {
        Hold::Link(link) => Some(link),
        Hold::Account(_) | Hold::Accounts(_) | Hold::Words(_) | Hold::Until(_) => None,
    });
    let links: Vec<String> = links.collect();
    let waits = view.waits();
    waits.on(chain);
    let limit = links.len() as u64;
    let of: fn(&mut V) -> &mut Labels = |view| &mut view.waits().labels;
    waits.labels.show(chain, links, limit, cx, of);
}

impl Waits {
    fn on(&mut self, chain: &str) {
        if self.chain != chain {
            *self = Self {
                chain: chain.to_owned(),
                ..Self::default()
            };
        }
    }

    fn owner(&self, row: &Work) -> Option<Option<&Standing>> {
        let Some(resource) = held_for(row) else {
            return Some(None);
        };
        let link = self.links.get(resource)?.ready()?.as_deref()?;
        self.owners.said(link)
    }

    /// Whether it is still on its way how the thing `row` is held for stands. An answer ends that, also one
    /// with no link or no standing in it, and so does a refusal: nothing will stand there then.
    pub fn is_reading(&self, row: &Work) -> bool {
        let Some(resource) = held_for(row) else {
            return false;
        };
        let Some(link) = self.links.get(resource) else {
            return true;
        };
        match link.ready() {
            Some(Some(link)) => self.owners.heard(link).is_none(),
            Some(None) => false,
            None => link.failed().is_none(),
        }
    }

    pub fn session(&self, row: &Work, turns: &Turns) -> Option<Stood> {
        Stood::of(self.owner(row).flatten(), Some(&[row]), turns)
    }

    /// One working session rules out inactivity. Of the owner's idle sessions a named
    /// wait comes before a stop; an unread session cannot establish a stop.
    pub fn idle<'a>(&self, agent: u64, rows: impl IntoIterator<Item = &'a Work>) -> Option<Stood> {
        let turns = Turns::default();
        let mut newest = None;
        let mut unknown = false;
        let rank = |stood: &Stood| (stood.hold().is_some(), stood.since);
        for row in rows {
            if row.is_at_work {
                return None;
            }
            if row.agent != agent {
                continue;
            }
            let Some(owner) = self.owner(row) else {
                unknown = true;
                continue;
            };
            let Some(mut stood) = Stood::of(owner, Some(&[row]), &turns) else {
                continue;
            };
            match stood.stands {
                Stands::Said { .. } | Stands::Working { .. } => continue,
                Stands::Stopped => stood.since = row.rests_since,
                Stands::Held(_) => {}
            }
            if newest.as_ref().is_none_or(|last| rank(&stood) > rank(last)) {
                newest = Some(stood);
            }
        }
        newest.filter(|stood| !unknown || stood.hold().is_some())
    }

    pub(crate) fn called(&self, link: &str) -> String {
        self.labels.shown(link)
    }
}
