//! For each place the centre says was read that has a row on the screen, activity begins after both the
//! device's start and what the reader passed. Only messaging's `Heads` sees that combined position, a
//! page of places at a time. When it moves, its page stops listening for the answer at the old position.
use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};

use futures::future::try_join_all;
use messaging_trait::{Address, Label, Places, ReadTo, Resource};
use resource_trait::What;
use view::Task;
use view::host::unanswered;
use view::methods::{PartRead, ReadPart, ReadPlaces, WatchReadParts, WatchReadPlaces, refusal};
use view::prelude::*;
use view::talk;

use crate::Sidebar;
use crate::model::Lit;
use crate::rows_shown::{RowsShown, Words};
use crate::titles::Id;

/// Each rail program's read positions followed, which programs told theirs, or were refused them, and
/// every place told, by its conversation's name. A reader takes part in thousands of places over the
/// years and the screen holds some dozens of rows, so only a place that goes with one of the rows, by its
/// name or as the row's link leads to it, is asked about: it stands on a page with others asked at once,
/// and leaves it once its row has left. The places of a program in `whole` are all asked about.
#[derive(Default)]
pub(crate) struct Involved {
    following: BTreeMap<String, Task<()>>,
    told: BTreeSet<String>,
    places: BTreeMap<String, Place>,
    rows: RowsShown,
    links: BTreeMap<Id, Link>,
    whole: BTreeSet<String>,
    pages: BTreeMap<usize, Page>,
    page_at: BTreeMap<Address, usize>,
}

/// A place the centre says was read, the words of its id, and how far it was read.
struct Place {
    at: Address,
    words: Words,
    read: ReadTo,
}

/// What the link of a row is about, as the row's program says, and none where nothing there is discussed.
struct Link {
    about: Option<Resource>,
    _asking: Task<()>,
}

/// The places asked about at once, by their conversations' names, and those of them that hold something
/// unread.
#[derive(Default)]
struct Page {
    places: BTreeSet<String>,
    needs_origins: bool,
    origins: Option<Task<()>>,
    lit: Reread<Vec<Lit>>,
}

impl Involved {
    /// Takes how far a place was read, and answers the page to ask anew.
    fn read(&mut self, conversation: String, mut read: ReadTo) -> Option<usize> {
        let place = match self.places.entry(conversation) {
            Entry::Occupied(place) => {
                let place = place.into_mut();
                read.since = read.since.max(place.read.since);
                if place.read == read {
                    return None;
                }
                place.read = read;
                place
            }
            Entry::Vacant(first_told) => {
                let at = address_of(first_told.key())?;
                let words = Words::of(&at.resource.id);
                first_told.insert(Place { at, words, read })
            }
        };
        self.page_at.get(&place.at).copied()
    }

    fn has_a_row(&self, place: &Place) -> bool {
        let by_its_name = (self.rows.named_by(&place.at, &place.words))
            .next()
            .is_some();
        let program = self.rows.runs_as(&place.at.resource.program);
        by_its_name
            || self.whole.contains(program)
            || self.links.values().any(|link| self.leads_to(link, place))
    }

    fn leads_to(&self, link: &Link, place: &Place) -> bool {
        let at = &place.at.resource;
        link.about.as_ref().is_some_and(|about| {
            (about.id == at.id)
                & (about.kind == at.kind)
                & (self.rows.runs_as(&about.program) == self.rows.runs_as(&at.program))
        })
    }

    /// A row that no place told goes with by name may still have one. Of each program, what can take fewer
    /// questions finds it: the link of each such row, or every place, which is one for its page and one
    /// for its label where it is unread. Answers the rows whose link is to be asked.
    fn weigh(&mut self) -> BTreeSet<Id> {
        let mut rows = self.rows.rows.clone();
        let mut places: BTreeMap<&str, usize> = BTreeMap::new();
        for place in self.places.values() {
            let mut named = (self.rows.named_by(&place.at, &place.words)).peekable();
            if named.peek().is_none() {
                let program = self.rows.runs_as(&place.at.resource.program);
                *places.entry(program).or_default() += 1;
            }
            for row in named {
                rows.remove(row);
            }
        }
        let by_places = |program: &str| {
            let places = places.get(program).copied().unwrap_or_default();
            places.div_ceil(PLACES_A_PAGE) + places
        };
        let mut rows_of: BTreeMap<&str, usize> = BTreeMap::new();
        for (program, _) in &rows {
            *rows_of.entry(program).or_default() += 1;
        }
        let whole: BTreeSet<String> = (rows_of.into_iter())
            .filter(|(program, rows)| *rows > by_places(program))
            .map(|(program, _)| program.to_owned())
            .collect();
        rows.retain(|(program, _)| !whole.contains(program));
        self.whole = whole;
        rows
    }

    /// Lets go of the places whose row has left and takes up those that have one now. Answers the pages
    /// to ask.
    fn lay(&mut self) -> BTreeSet<usize> {
        let answered = (self.pages.iter()).filter(|(_, page)| page.lit.ready().is_some());
        let answered: Vec<usize> = answered.map(|(at, _)| *at).collect();
        for page in answered {
            self.let_go_of_what_has_no_row(page);
        }
        self.pages.retain(|_, page| !page.places.is_empty());
        self.take_up(&BTreeSet::new())
    }

    /// Puts each place that has a row and no page yet on one. Answers the pages to ask. New code is told
    /// its places before every row is back, so one that `stood` lit is asked about with a row or without.
    fn take_up(&mut self, stood: &BTreeSet<&Address>) -> BTreeSet<usize> {
        let came: Vec<String> = (self.places.iter())
            .filter(|(_, place)| !self.page_at.contains_key(&place.at))
            .filter(|(_, place)| stood.contains(&place.at) || self.has_a_row(place))
            .map(|(conversation, _)| conversation.clone())
            .collect();
        came.into_iter().map(|place| self.put(place)).collect()
    }

    /// Puts a place on the first page with room.
    fn put(&mut self, conversation: String) -> usize {
        let after_the_last = (self.pages.last_key_value()).map_or(0, |(last, _)| last + 1);
        let at = (self.pages.iter())
            .find(|(_, page)| page.places.len() < PLACES_A_PAGE)
            .map_or(after_the_last, |(at, _)| *at);
        if let Some(place) = self.places.get(&conversation) {
            self.page_at.insert(place.at.clone(), at);
        }
        let page = self.page(at);
        page.places.insert(conversation);
        page.needs_origins = true;
        page.origins = None;
        at
    }

    fn let_go_of_what_has_no_row(&mut self, page: usize) {
        let places = self
            .pages
            .get(&page)
            .into_iter()
            .flat_map(|page| &page.places);
        let left: Vec<(String, Address)> = places
            .filter_map(|conversation| Some((conversation, self.places.get(conversation)?)))
            .filter(|(_, place)| !self.has_a_row(place))
            .map(|(conversation, place)| (conversation.clone(), place.at.clone()))
            .collect();
        for (conversation, at) in left {
            self.page_at.remove(&at);
            self.page(page).places.remove(&conversation);
        }
    }

    fn page(&mut self, at: usize) -> &mut Page {
        self.pages.entry(at).or_default()
    }

    /// Takes where this device began to show each place of `asked`, and says whether their page is to be
    /// asked anew. One that has gone to another page since is that page's to hear of.
    fn began(&mut self, page: usize, asked: &[String], parts: Vec<PartRead>) -> bool {
        let mut complete = parts.len() == asked.len();
        let mut changed = false;
        for (conversation, part) in asked.iter().zip(parts) {
            let Some(start) = part.display_after else {
                complete = false;
                continue;
            };
            let Some(place) = self.places.get_mut(conversation) else {
                continue;
            };
            let is_here = self.page_at.get(&place.at) == Some(&page);
            if is_here & (start > place.read.since) {
                place.read.since = start;
                changed = true;
            }
        }
        let page = self.page(page);
        if complete {
            page.origins = None;
        }
        changed | std::mem::take(&mut page.needs_origins)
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
                Some(answered) => {
                    let still_on_it = |lit: &&Lit| self.page_at.get(&lit.at) == Some(at);
                    lit.extend(answered.iter().filter(still_on_it).cloned());
                }
                None => lit.extend(stood_on.remove(at).into_iter().flatten().cloned()),
            }
        }
        lit
    }

    fn is_yet_to_tell(&self, program: &str) -> bool {
        self.following.contains_key(program) & !self.told.contains(program)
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

    /// Asks about the places that go with the rows on the screen and about no others.
    pub(crate) fn follow_rows_shown(&mut self, cx: &mut Context<Self>) {
        let rows = &self.desk.rows;
        let on_desk = (rows.open.values()).map(|row| (row.program.clone(), row.item.clone()));
        let filed = self.workspace_entries().into_iter();
        let listed =
            (self.list.things()).map(|(program, thing)| (program.clone(), thing.path.join("/")));
        let shown = (on_desk.chain(filed))
            .chain(self.entries_let_go())
            .chain(listed);
        let shown = RowsShown::of(shown, &rows.names);
        if self.involved.rows == shown {
            return;
        }
        self.involved.rows = shown;
        self.follow_links(cx);
        self.ask_what_has_a_row(cx);
    }

    fn ask_what_has_a_row(&mut self, cx: &mut Context<Self>) {
        for page in self.involved.lay() {
            self.position_moved(page, cx);
        }
        if !self.involved.told.is_empty() {
            self.light_involved(cx);
        }
    }

    /// Asks where the links lead that are worth a question.
    fn follow_links(&mut self, cx: &mut Context<Self>) {
        let to_ask = self.involved.weigh();
        let Involved {
            rows, whole, links, ..
        } = &mut self.involved;
        links.retain(|row, _| rows.rows.contains(row) & !whole.contains(&row.0));
        for row in to_ask {
            if self.involved.links.contains_key(&row) {
                continue;
            }
            let (asked, told) = (row.clone(), row.clone());
            let asking = cx.keep(
                move |_: &mut Self, reading| about(reading.host(), asked.clone()),
                move |view, about, cx| match about {
                    Ok(about) => view.link_told(&told, about, cx),
                    Err(refused) => cx.log_refused("where the link of a row leads", &refused),
                },
            );
            let link = Link {
                about: None,
                _asking: asking,
            };
            self.involved.links.insert(row, link);
        }
    }

    fn link_told(&mut self, row: &Id, about: Option<Resource>, cx: &mut Context<Self>) {
        if let Some(link) = self.involved.links.get_mut(row) {
            link.about = about;
            self.ask_what_has_a_row(cx);
        }
    }

    fn places_read(&mut self, places: ReadPlaces, cx: &mut Context<Self>) {
        let known = self.involved.places.len();
        let mut moved = BTreeSet::new();
        for place in places.places {
            let read = ReadTo {
                since: place.since,
                timeline: place.read_to,
                threads: place.threads.into_iter().collect(),
            };
            moved.extend(self.involved.read(place.conversation, read));
        }
        if self.involved.places.len() > known {
            self.follow_links(cx);
            let stood = self.desk.rows.involved.iter().map(|lit| &lit.at);
            moved.extend(self.involved.take_up(&stood.collect()));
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
        let asked: Vec<String> = page.places.iter().cloned().collect();
        let parts = asked.iter().map(|conversation| ReadPart {
            conversation: conversation.clone(),
            thread: None,
        });
        let parts = parts.collect();
        let watch = cx.follow::<WatchReadParts>(parts, move |view, answer, cx| {
            let moved = match answer {
                Ok(parts) => view.involved.began(at, &asked, parts),
                Err(refused) => {
                    if refused.code != refusal::UNKNOWN_REQUEST {
                        cx.log_refused("where this device began showing activity", &refused);
                    }
                    let page = view.involved.page(at);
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
        (page.into_iter().flat_map(|page| &page.places))
            .filter_map(|conversation| self.involved.places.get(conversation))
            .map(|place| (place.at.clone(), place.read.clone()))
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
        self.involved.let_go_of_what_has_no_row(page);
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

/// What the link of a row is about: none where its program says that nothing there is discussed.
async fn about(host: Host, (program, item): Id) -> Result<Option<Resource>, Error> {
    let tail = item.split('/').map(str::to_owned).collect();
    let described = talk::described(&host, &program, What::Link { tail }).await?;
    Ok(described.map(|described| described.at.resource))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_start_told_to_a_page_a_place_has_left_is_left_to_the_page_it_is_on() {
        let room = Address::of(Resource::new("chat", "room", "notes"));
        let conversation = messaging_trait::link::path(&room, None).join("/");
        let rows = [("chat".to_owned(), "notes".to_owned())];
        let mut involved = Involved {
            rows: RowsShown::of(rows.into_iter(), &BTreeMap::new()),
            ..Involved::default()
        };
        let read = ReadTo::default();
        assert_eq!(involved.read(conversation.clone(), read), None);
        assert_eq!(involved.take_up(&BTreeSet::new()), BTreeSet::from([0]));
        let asked = [conversation];
        let started = || {
            vec![PartRead {
                display_after: Some(8),
                ..PartRead::default()
            }]
        };
        involved.page(0).needs_origins = false;
        assert!(!involved.began(1, &asked, started()));
        assert!(involved.began(0, &asked, started()));
    }
}
