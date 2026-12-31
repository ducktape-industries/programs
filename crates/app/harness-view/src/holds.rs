//! What the open conversation holds now, read while its record shows: what harness says it owes, runs,
//! waits for and booked, and the places it is bound to, each as its program shows it.
use std::collections::BTreeMap;

use abi::open::Open;
use harness_contract::{Holding, Place};
use identity_role::PageRequest;
use view::prelude::*;

use crate::places::Opening;
use crate::read::{Rooms, name_rooms};
use crate::slot::Slot;
use crate::talk::Talk;

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Holds {
    pub held: Vec<Holding>,
    /// Where it was opened and where it was bound since.
    pub places: Vec<Place>,
    openings: BTreeMap<String, Opening>,
}

impl Holds {
    pub(crate) fn opening(&self, place: &Place) -> Option<&Opening> {
        self.openings.get(&place.key())
    }

    /// What the work it waits for is of.
    pub(crate) fn links(&self) -> impl Iterator<Item = &String> {
        self.held.iter().filter_map(|held| match held {
            Holding::Awaits { about, .. } => about.as_ref(),
            _ => None,
        })
    }

    pub(crate) fn owes(&self, id: u64) -> bool {
        self.held
            .iter()
            .any(|held| matches!(held, Holding::Owes {owed,..} if owed.id == id))
    }

    /// Whether this call of it goes on by itself, beside its turns.
    pub(crate) fn runs(&self, call: &str) -> bool {
        self.held.iter().any(|held| match held {
            Holding::Runs { call: runs, .. } => runs == call,
            _ => false,
        })
    }
}

/// Where one thing it holds lies.
fn place_of(held: &Holding) -> Option<Place> {
    match held {
        Holding::Owes { owed, .. } => Some(Place::from(owed.at.clone())),
        Holding::Handed { place, .. } => Some(place.clone()),
        Holding::Runs { .. }
        | Holding::Awaits { .. }
        | Holding::Booked { .. }
        | Holding::AsksAgain { .. } => None,
    }
}

async fn opened(host: &Host, place: Place) -> Option<(String, Opening)> {
    let opening = Opening::of(host, &place).await.ok().flatten()?;
    Some((place.key(), opening))
}

async fn holds(host: Host, rooms: Rooms, thread: u64) -> Result<Holds, Error> {
    let held = host.query_all(|page| harness_contract::ask::Holds { thread, page });
    let bound = host.query(harness_contract::ask::BoundPlaces {
        conversation: thread,
        page: PageRequest::every(),
    });
    let (held, bound) = futures::try_join!(held, bound)?;
    let held: Vec<Holding> = held.iter().filter_map(Open::read).collect();
    let bound = bound.map(|bound| bound.opened.into_iter().chain(bound.added.items));
    let places: Vec<Place> = bound.into_iter().flatten().collect();
    let named: BTreeMap<_, _> = places
        .iter()
        .cloned()
        .chain(held.iter().filter_map(place_of))
        .map(|place| (place.key(), place))
        .collect();
    name_rooms(&host, &rooms, named.values().cloned()).await?;
    let openings = named.into_values().map(|place| opened(&host, place));
    let openings = futures::future::join_all(openings).await;
    Ok(Holds {
        held,
        places,
        openings: openings.into_iter().flatten().collect(),
    })
}

impl Talk {
    pub(crate) fn follow_holds(&mut self, cx: &mut Context<Self>) {
        if self.beside.pick.is_none() {
            return self.holds.rest();
        }
        if self.holds.stands() {
            return;
        }
        let (id, rooms) = (self.id, self.rooms.clone());
        self.holds.refused = None;
        self.holds.follows = Some(cx.keep(
            move |_: &mut Self, reading| holds(reading.host(), rooms.clone(), id),
            |talk, read, cx| {
                if talk.holds.land(read) {
                    talk.name_links(cx);
                    cx.notify();
                }
            },
        ));
    }
}

pub(crate) type Held = Slot<Holds>;
