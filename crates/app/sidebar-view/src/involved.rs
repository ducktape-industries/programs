//! For each place the centre says was read, activity begins after both the device's start and
//! what the reader passed. Only messaging's `Heads` sees that combined position, a page of places
//! at a time. When it moves, its page stops listening for the answer at the old position.
use std::collections::{BTreeMap, BTreeSet};

use futures::future::try_join_all;
use messaging_trait::{Address, Label, Places, ReadTo};
use view::Task;
use view::host::unanswered;
use view::methods::{PartRead, ReadPart, ReadPlaces, WatchReadParts, WatchReadPlaces, refusal};
use view::prelude::*;
use view::talk;

use crate::Sidebar;
use crate::model::Lit;

/// Each rail program's read positions followed, a page of places at a time in the order they were
/// first told, so a page holds the same places from then on; which programs told theirs, or were
/// refused them; and at which page each place stands, by the conversation's name and by its address.
/// A reader takes part in thousands of places on hundreds of pages, and every page that lands lights
/// them anew: a place is looked up here, and no page is searched for it.
#[derive(Default)]
pub(crate) struct Involved {
    following: BTreeMap<String, Task<()>>,
    told: BTreeSet<String>,
    pages: BTreeMap<usize, Page>,
    page_of: BTreeMap<String, usize>,
    page_at: BTreeMap<Address, usize>,
}

/// One page of places with where each was read, and those of them that hold something unread.
#[derive(Default)]
struct Page {
    positions: BTreeMap<String, ReadTo>,
    needs_origins: bool,
    origins: Option<Task<()>>,
    lit: Reread<Vec<Lit>>,
}

impl Involved {
    fn read(&mut self, conversation: String, mut position: ReadTo) -> Option<usize> {
        let at = match self.page_of.get(&conversation) {
            Some(at) => *at,
            None => {
                let at = match self.pages.last_key_value() {
                    Some((last, page)) if page.positions.len() < PLACES_A_PAGE => *last,
                    Some((last, _)) => last + 1,
                    None => 0,
                };
                self.page_of.insert(conversation.clone(), at);
                if let Some(address) = address_of(&conversation) {
                    self.page_at.insert(address, at);
                }
                at
            }
        };
        let page = self.page(at);
        match page.positions.get(&conversation) {
            Some(before) => {
                position.since = position.since.max(before.since);
                if *before == position {
                    return None;
                }
            }
            None => {
                page.needs_origins = true;
                page.origins = None;
            }
        }
        page.positions.insert(conversation, position);
        Some(at)
    }

    fn page(&mut self, at: usize) -> &mut Page {
        self.pages.entry(at).or_default()
    }

    /// The places lit, of which `stood` were: a page that has yet to answer this code, and a program that
    /// has yet to tell it its places, leave their own as they stood.
    fn lit(&self, stood: &[Lit]) -> Vec<Lit> {
        let untold = stood.iter().filter(|lit| self.is_yet_to_tell(&lit.program));
        let mut lit: Vec<Lit> = untold.cloned().collect();
        let mut stood_on: BTreeMap<usize, Vec<&Lit>> = BTreeMap::new();
        for lit in stood {
            if let Some(at) = self.page_at.get(&lit.at) {
                stood_on.entry(*at).or_default().push(lit);
            }
        }
        for (at, page) in &self.pages {
            match page.lit.ready() {
                Some(answered) => lit.extend(answered.iter().cloned()),
                None => lit.extend(stood_on.remove(at).into_iter().flatten().cloned()),
            }
        }
        lit
    }

    fn is_yet_to_tell(&self, program: &str) -> bool {
        self.following.contains_key(program) & !self.told.contains(program)
    }
}

impl Page {
    fn began(&mut self, parts: Vec<PartRead>) -> bool {
        let mut changed = std::mem::take(&mut self.needs_origins);
        let mut complete = parts.len() == self.positions.len();
        for (position, part) in self.positions.values_mut().zip(parts) {
            let Some(start) = part.display_after else {
                complete = false;
                continue;
            };
            if start > position.since {
                position.since = start;
                changed = true;
            }
        }
        if complete {
            self.origins = None;
        }
        changed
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
            let position = ReadTo {
                since: place.since,
                timeline: place.read_to,
                threads: place.threads.into_iter().collect(),
            };
            moved.extend(self.involved.read(place.conversation, position));
        }
        for page in moved {
            self.position_moved(page, cx);
        }
    }

    fn position_moved(&mut self, at: usize, cx: &mut Context<Self>) {
        let page = self.involved.page(at);
        page.lit = Reread::default();
        if !page.needs_origins {
            return self.read_page(at, cx);
        }
        if page.origins.is_some() {
            return;
        }
        let parts = page.positions.keys().map(|conversation| ReadPart {
            conversation: conversation.clone(),
            thread: None,
        });
        let parts = parts.collect();
        let watch = cx.follow::<WatchReadParts>(parts, move |view, answer, cx| {
            let page = view.involved.page(at);
            let moved = match answer {
                Ok(parts) => page.began(parts),
                Err(refused) => {
                    if refused.code != refusal::UNKNOWN_REQUEST {
                        cx.log_refused("where this device began showing activity", &refused);
                    }
                    page.origins = None;
                    std::mem::take(&mut page.needs_origins)
                }
            };
            if moved {
                view.position_moved(at, cx);
            }
        });
        page.origins = Some(watch);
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

    fn asked_places(&self, page: usize) -> Vec<(Address, ReadTo)> {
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

async fn lit_of(host: Host, places: Vec<(Address, ReadTo)>) -> Result<Vec<Lit>, Error> {
    let unread = host.query_all(|page| messaging_trait::ask::Heads {
        of: Places::Unread(places.clone()),
        page,
    });
    let unread = unread.await?;
    let unread = unread.iter().filter_map(|head| head.read());
    let lit = try_join_all(unread.map(|head| filed(&host, head.at))).await?;
    Ok(lit.into_iter().flatten().collect())
}

pub(crate) async fn label_of(host: &Host, at: &Address) -> Result<Option<Label>, Error> {
    let whole = Address::of(at.resource.clone());
    match talk::label(host, &whole).await {
        Ok(label) => Ok(label),
        Err(unread) if unanswered(&unread) => Err(unread),
        Err(refused) => {
            let place = messaging_trait::link::path(at, None).join("/");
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
    #[cfg(test)]
    reads::READ.set(reads::READ.get() + 1);
    let path: Vec<&str> = conversation.split('/').collect();
    messaging_trait::link::of(&path).map(|(at, _)| at)
}

#[cfg(test)]
pub(crate) mod reads {
    use std::cell::Cell;

    thread_local! {
        /// How many names of conversations were read as addresses.
        pub(crate) static READ: Cell<usize> = const { Cell::new(0) };
    }
}
