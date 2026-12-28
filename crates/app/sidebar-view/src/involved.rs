//! The places the reader is involved in that hold something past where this device read them: each
//! place the centre keeps a read position of (`host.read_places`), asked of conversations' `Unread`
//! a page of places at a time, and filed under the item its label names. A page stands by itself, so
//! a place read here, or a post in one, asks its own page again and no other.
use std::collections::{BTreeMap, BTreeSet};

use conversations_contract::{Address, Label, ReadPosition};
use futures::future::try_join_all;
use view::Task;
use view::host::unanswered;
use view::methods::{ReadPlaces, WatchReadPlaces, refusal};
use view::prelude::*;

use crate::Sidebar;
use crate::model::Lit;

/// Each rail program's read positions followed, a page of places at a time in the order they were
/// first told, so a page holds the same places from then on; which programs told theirs, or were
/// refused them; and at which page each place stands.
#[derive(Default)]
pub(crate) struct Involved {
    following: BTreeMap<String, Task<()>>,
    told: BTreeSet<String>,
    pages: BTreeMap<usize, Page>,
    page_of: BTreeMap<String, usize>,
}

/// One page of places with where each was read, and those of them that hold something unread.
#[derive(Default)]
struct Page {
    positions: BTreeMap<String, ReadPosition>,
    lit: Reread<Vec<Lit>>,
}

impl Involved {
    /// Files where a place was read, and names its page if that moved.
    fn read(&mut self, conversation: String, position: ReadPosition) -> Option<usize> {
        let at = match self.page_of.get(&conversation) {
            Some(at) => *at,
            None => {
                let at = match self.pages.last_key_value() {
                    Some((last, page)) if page.positions.len() < PLACES_A_PAGE => *last,
                    Some((last, _)) => last + 1,
                    None => 0,
                };
                self.page_of.insert(conversation.clone(), at);
                at
            }
        };
        let positions = &mut self.page(at).positions;
        let before = positions.insert(conversation, position.clone());
        (before != Some(position)).then_some(at)
    }

    fn page(&mut self, at: usize) -> &mut Page {
        self.pages.entry(at).or_default()
    }

    /// The places lit, of which `stood` were: a page that has yet to answer this code, and a program that
    /// has yet to tell it its places, leave their own as they stood.
    fn lit(&self, stood: &[Lit]) -> Vec<Lit> {
        let untold = stood.iter().filter(|lit| self.is_yet_to_tell(&lit.program));
        let mut lit: Vec<Lit> = untold.cloned().collect();
        for page in self.pages.values() {
            match page.lit.ready() {
                Some(answered) => lit.extend(answered.iter().cloned()),
                None => lit.extend(stood.iter().filter(|lit| page.holds(&lit.at)).cloned()),
            }
        }
        lit
    }

    fn is_yet_to_tell(&self, program: &str) -> bool {
        self.following.contains_key(program) & !self.told.contains(program)
    }
}

impl Page {
    fn holds(&self, at: &Address) -> bool {
        let mut places = self.positions.keys();
        places.any(|place| address_of(place).as_ref() == Some(at))
    }
}

const PLACES_A_PAGE: usize = 20;

impl Sidebar {
    pub(crate) fn follow_read_places(&mut self, cx: &mut Context<Self>) {
        let programs: Vec<String> = (self.slot.rail.rows.iter())
            .map(|row| row.program.clone())
            .filter(|program| !self.involved.following.contains_key(program))
            .collect();
        for program in programs {
            let of = program.clone();
            let follow = cx.follow::<WatchReadPlaces>(program.clone(), move |view, places, cx| {
                view.involved.told.insert(of.clone());
                match places {
                    Ok(places) => view.places_read(places, cx),
                    Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => {}
                    Err(refused) => cx.log_refused("where each place was read", &refused),
                }
                view.light_involved(cx);
            });
            self.involved.following.insert(program, follow);
        }
    }

    fn places_read(&mut self, places: ReadPlaces, cx: &mut Context<Self>) {
        let mut moved = BTreeSet::new();
        for place in places.places {
            let position = ReadPosition {
                since: place.since,
                timeline: place.read_to,
                threads: place.threads.into_iter().collect(),
            };
            moved.extend(self.involved.read(place.conversation, position));
        }
        for page in moved {
            self.read_page(page, cx);
        }
    }

    fn read_page(&mut self, page: usize, cx: &mut Context<Self>) {
        cx.reread_then(
            self,
            move |view| &mut view.involved.page(page).lit,
            move |view, reading| lit_of(reading.host(), view.asked_places(page)),
            move |view, cx| view.read_page(page, cx),
            move |view, cx| view.page_landed(page, cx),
        );
    }

    fn asked_places(&self, page: usize) -> Vec<(Address, ReadPosition)> {
        let page = self.involved.pages.get(&page);
        (page.into_iter().flat_map(|page| &page.positions))
            .filter_map(|(conversation, position)| {
                Some((address_of(conversation)?, position.clone()))
            })
            .collect()
    }

    fn page_landed(&mut self, page: usize, cx: &mut Context<Self>) {
        let lit = &self.involved.page(page).lit;
        if let Some(refused) = lit.failed().or(lit.refused()) {
            return cx.log_refused(
                "which places the reader is involved in hold something unread",
                refused,
            );
        }
        self.light_involved(cx);
    }

    fn light_involved(&mut self, cx: &mut Context<Self>) {
        let lit = self.involved.lit(&self.desk.rows.involved);
        if self.desk.rows.heard_involved(lit) {
            cx.notify();
        }
    }
}

async fn lit_of(host: Host, places: Vec<(Address, ReadPosition)>) -> Result<Vec<Lit>, Error> {
    let asked = conversations_contract::ask::Unread {
        places: places.clone(),
    };
    let unread = host.query(asked).await?;
    let unread = places.into_iter().zip(unread).filter(|(_, unread)| *unread);
    let lit = try_join_all(unread.map(|((at, _), _)| filed(&host, at))).await?;
    Ok(lit.into_iter().flatten().collect())
}

pub(crate) async fn label_of(host: &Host, at: &Address) -> Result<Option<Label>, Error> {
    let resource = at.resource.clone();
    let label = host
        .query(conversations_contract::ask::Label { resource })
        .await;
    match label {
        Ok(label) => Ok(label),
        Err(unread) if unanswered(&unread) => Err(unread),
        Err(refused) => {
            let place = conversations_contract::link::path(at, None).join("/");
            host.log(format!("Sidebar: the label of {place} refused: {refused}"));
            Ok(None)
        }
    }
}

async fn filed(host: &Host, at: Address) -> Result<Option<Lit>, Error> {
    let label = label_of(host, &at).await?;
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
