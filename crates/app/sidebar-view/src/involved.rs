//! The places the reader is involved in that hold something past where this device read them: each
//! place the centre keeps a read position of (`host.read_places`), asked of conversations' `Unread`
//! a page of places at a time, and filed under the item its label names.
use std::collections::BTreeMap;

use conversations_contract::{Address, ReadPosition};
use futures::future::try_join_all;
use view::Task;
use view::host::unanswered;
use view::methods::{ReadPlaces, WatchReadPlaces, refusal};
use view::prelude::*;

use crate::Sidebar;
use crate::model::Lit;

/// Each rail program's read positions followed, in the order they were first told: a page asked
/// again holds the places it held, so one position moving asks one page again. And those lit.
#[derive(Default)]
pub(crate) struct Involved {
    following: BTreeMap<String, Task<()>>,
    positions: Vec<(String, ReadPosition)>,
    lit: Reread<Vec<Lit>>,
}

const PLACES_A_PAGE: usize = 20;

impl Sidebar {
    pub(crate) fn follow_read_places(&mut self, cx: &mut Context<Self>) {
        let programs: Vec<String> = (self.slot.rail.rows.iter())
            .map(|row| row.program.clone())
            .filter(|program| !self.involved.following.contains_key(program))
            .collect();
        for program in programs {
            let follow =
                cx.follow::<WatchReadPlaces>(program.clone(), |view, places, cx| match places {
                    Ok(places) => view.places_read(places, cx),
                    Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => {}
                    Err(refused) => cx.log_refused("where each place was read", &refused),
                });
            self.involved.following.insert(program, follow);
        }
    }

    fn places_read(&mut self, places: ReadPlaces, cx: &mut Context<Self>) {
        for place in places.places {
            let position = ReadPosition {
                since: place.since,
                timeline: place.read_to,
                threads: place.threads.into_iter().collect(),
            };
            let positions = &mut self.involved.positions;
            match (positions.iter_mut()).find(|(held, _)| *held == place.conversation) {
                Some((_, held)) => *held = position,
                None => positions.push((place.conversation, position)),
            }
        }
        self.read_involved(cx);
    }

    fn read_involved(&mut self, cx: &mut Context<Self>) {
        cx.reread_then(
            self,
            |view| &mut view.involved.lit,
            |view, reading| lit_of(reading.host(), view.asked_places()),
            Self::read_involved,
            Self::involved_landed,
        );
    }

    fn asked_places(&self) -> Vec<(Address, ReadPosition)> {
        (self.involved.positions.iter())
            .filter_map(|(conversation, position)| {
                Some((address_of(conversation)?, position.clone()))
            })
            .collect()
    }

    fn involved_landed(&mut self, cx: &mut Context<Self>) {
        let lit = &self.involved.lit;
        if let Some(refused) = lit.failed().or(lit.refused()) {
            let asked = "which places the reader is involved in hold something unread";
            return cx.log_refused(asked, refused);
        }
        let lit = lit.ready().cloned().unwrap_or_default();
        self.desk.rows.heard_involved(lit);
        cx.notify();
    }
}

async fn lit_of(host: Host, places: Vec<(Address, ReadPosition)>) -> Result<Vec<Lit>, Error> {
    let pages = places.chunks(PLACES_A_PAGE).map(|page| unread(&host, page));
    let unread = try_join_all(pages).await?.into_iter().flatten();
    let lit = try_join_all(unread.map(|at| filed(&host, at))).await?;
    Ok(lit.into_iter().flatten().collect())
}

async fn unread(host: &Host, places: &[(Address, ReadPosition)]) -> Result<Vec<Address>, Error> {
    let asked = conversations_contract::ask::Unread {
        places: places.to_vec(),
    };
    let unread = host.query(asked).await?;
    let unread = places.iter().zip(unread).filter(|(_, unread)| *unread);
    Ok(unread.map(|((at, _), _)| at.clone()).collect())
}

async fn filed(host: &Host, at: Address) -> Result<Option<Lit>, Error> {
    let resource = at.resource.clone();
    let label = host
        .query(conversations_contract::ask::Label { resource })
        .await;
    let label = match label {
        Ok(label) => label,
        Err(unread) if unanswered(&unread) => return Err(unread),
        Err(refused) => {
            let place = conversations_contract::link::path(&at, None).join("/");
            host.log(format!("Sidebar: the label of {place} refused: {refused}"));
            None
        }
    };
    Ok(label.map(|label| Lit {
        program: at.resource.program.clone(),
        item: label.path.join("/"),
        at,
    }))
}

fn address_of(conversation: &str) -> Option<Address> {
    let path: Vec<&str> = conversation.split('/').collect();
    conversations_contract::link::of(&path).map(|(at, _)| at)
}
