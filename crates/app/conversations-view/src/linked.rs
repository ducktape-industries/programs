//! How what the shown links name stands (`working_view::Stood`): each linked program's own word
//! (`link_standings`), the agents bound there (harness's `StandingAt`) and what their turns do; and
//! the links of each open thread, written there or linking it (`linking`), whose unfinished ones its foot lists.
use std::collections::{BTreeMap, BTreeSet};

use harness_contract::{Asking, BoundConversation};
use view::accounts::Names;
use view::faces::Faces;
use view::labels::Standings;
use view::prelude::*;
use working_view::{Doing, Hold, Line, SaysWaits, Stands, Stood, There, Turns, Waits};

use crate::{Conversation, Thread, links, place, words};

/// How what the conversation's shown links name stands: each linked program's own word, the agents
/// bound there and what their turns do, with what their lines are said by. It moves as any of them
/// does, so a card asks it for its own line (`Entity::tells`) and is drawn again when that moved.
#[derive(Default)]
pub(crate) struct Linked {
    chain: String,
    asked: Vec<String>,
    owners: Standings,
    there: Reread<There>,
    turns: Turns,
    waits: Waits,
    places: BTreeMap<String, String>,
}

/// A link's line as its card drew it, the same to its moves while the thing stands the same way.
#[derive(Clone, Debug)]
pub(crate) struct Drawn(pub(crate) Line);

impl PartialEq for Drawn {
    fn eq(&self, other: &Self) -> bool {
        self.0.stands_as(&other.0)
    }
}

impl SaysWaits for Linked {
    fn waits(&mut self) -> &mut Waits {
        &mut self.waits
    }
}

/// The first page of a listing, and whether more follows it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Walked<T> {
    pub(crate) items: Vec<T>,
    pub(crate) more: bool,
}

impl<T> Walked<T> {
    fn of(page: chat_contract::PageResponse<T>) -> Self {
        Walked {
            items: page.items,
            more: page.next.is_some(),
        }
    }
}

/// What a thread's foot knows of its links.
#[derive(Default)]
pub(crate) struct ThreadLinks {
    written: Reread<Walked<(u64, String)>>,
    limit: Option<u64>,
}

impl ThreadLinks {
    fn landed(&mut self) {
        let more = self.written.ready().is_some_and(|written| written.more);
        if more {
            self.limit = self.limit.map(|limit| limit.saturating_mul(2));
        }
    }
}

/// One linked thing not finished yet, as a thread's foot lists it.
#[derive(Clone, PartialEq)]
pub(crate) struct Unfinished {
    pub(crate) link: String,
    pub(crate) line: Line,
    /// The agent its line names, and the conversation that agent is at work in.
    pub(crate) at_work: Option<(u64, u64)>,
}

/// How several things stand in one word, and how it is read.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Together {
    pub(crate) word: String,
    is: Standing,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Standing {
    AtWork,
    Held,
    AtRest,
}

impl Together {
    pub(crate) fn at_work() -> Self {
        Together {
            word: words::WORKING.to_owned(),
            is: Standing::AtWork,
        }
    }

    pub(crate) fn held() -> Self {
        Together {
            word: words::WAITING.to_owned(),
            is: Standing::Held,
        }
    }

    fn of(stood: Stood) -> Self {
        let (word, is) = match stood.stands {
            Stands::Working { .. } => return Self::at_work(),
            Stands::Held(_) => return Self::held(),
            Stands::Stopped => (words::STOPPED.to_owned(), Standing::AtRest),
            Stands::Said { word, .. } => (word, Standing::AtRest),
        };
        Together { word, is }
    }

    pub(crate) fn colour(&self, theme: &Theme) -> Hsla {
        match self.is {
            Standing::AtWork => theme.highlight,
            Standing::Held => theme.warning,
            Standing::AtRest => theme.muted,
        }
    }
}

impl Linked {
    pub(crate) fn asked(&self) -> &[String] {
        &self.asked
    }

    fn show(&mut self, chain: &str, asked: Vec<String>, cx: &mut Context<Self>) {
        let is_as_shown = (self.chain == chain) & (self.asked == asked);
        if !is_as_shown {
            self.chain = chain.to_owned();
            self.asked = asked;
            self.follow_there(cx);
            cx.notify();
        }
        let one_read_for_every_link = self.asked.len() as u64;
        self.owners.show(
            chain,
            self.asked.iter().cloned(),
            one_read_for_every_link,
            cx,
            |linked| &mut linked.owners,
        );
    }

    fn follow_there(&mut self, cx: &mut Context<Self>) {
        if self.asked.is_empty() {
            self.there = Reread::default();
            return self.follow_turns(cx);
        }
        cx.reread_then(
            self,
            |linked| &mut linked.there,
            |linked, reading| working_view::there(reading.host(), linked.asked.clone()),
            Self::follow_there,
            Self::follow_turns,
        );
    }

    fn follow_turns(&mut self, cx: &mut Context<Self>) {
        let working: Vec<u64> = self.at_work().map(|row| row.conversation).collect();
        let of: fn(&mut Self) -> &mut Turns = |linked| &mut linked.turns;
        working_view::follow(self, of, Self::doings, working, cx);
    }

    fn doings(&self) -> Vec<Doing> {
        let at_work = self.at_work();
        at_work
            .map(|row| working_view::doing(row, &self.turns))
            .collect()
    }

    fn at_work(&self) -> impl Iterator<Item = &BoundConversation> {
        let there = self.there.ready().into_iter();
        let rows = there.flat_map(|there| there.values().flatten());
        rows.filter(|row| row.asking != Asking::Idle)
    }

    fn stood(&self, link: &str) -> Option<Stood> {
        let there = self.there.ready().and_then(|there| there.get(link));
        let there: Option<Vec<&BoundConversation>> = there.map(|rows| rows.iter().collect());
        let owner = self.owners.answer(link);
        Stood::of(owner, there.as_deref(), &self.turns, &self.chain)
    }

    fn waits_on(&self, link: &str, account: u64) -> bool {
        self.stood(link)
            .is_some_and(|stood| stood.waits_on(account))
    }

    fn is_coming(&self, link: &str) -> bool {
        self.owners.is_coming(link) || self.there.is_loading()
    }

    fn holds(&self) -> impl Iterator<Item = Hold> {
        let asked = self.asked.iter();
        asked.filter_map(|link| self.stood(link)?.hold().cloned())
    }

    // `places` are what the channels waited at are called.
    fn follow_holds(
        &mut self,
        holds: Vec<Hold>,
        places: BTreeMap<String, String>,
        cx: &mut Context<Self>,
    ) {
        if self.places != places {
            self.places = places;
            cx.notify();
        }
        let chain = self.chain.clone();
        working_view::follow_waits(self, &chain, holds, cx);
    }

    fn naming<T>(&self, names: &Names, says: impl FnOnce(&mut working_view::Names) -> T) -> T {
        says(&mut working_view::Names {
            account: &mut |account| names.member(&chat_contract::Principal::Account(account)),
            place: &|channel| self.places.get(channel).cloned(),
            waits: &self.waits,
        })
    }

    fn said(&self, stood: &Stood, faces: &Faces) -> Line {
        let face = |agent| faces.of(agent);
        self.naming(faces.names(), |names| {
            Line::of(stood, names, face, Some(stood.since))
        })
    }

    fn line(&self, link: &str, faces: &Faces) -> Option<Line> {
        self.stood(link).map(|stood| self.said(&stood, faces))
    }

    /// One word for all of `links`: that of the one an agent is at work on, else of those not over yet the
    /// one that moved last, else of those over.
    pub(crate) fn together(&self, links: &[String]) -> Option<Together> {
        let stood = links.iter().filter_map(|link| {
            let owner = self.owners.answer(link);
            let is_over = owner.is_some_and(|owner| owner.stage.is_over());
            Some((is_over, self.stood(link)?))
        });
        let told = stood.max_by_key(|(is_over, stood)| {
            let is_at_work = matches!(stood.stands, Stands::Working { .. });
            (is_at_work, !is_over, stood.since)
        });
        told.map(|(_, stood)| Together::of(stood))
    }

    fn stands_unfinished(&self, link: &str) -> Option<Stood> {
        let owner = self.owners.answer(link)?;
        (!owner.stage.is_over()).then(|| self.stood(link)).flatten()
    }

    fn unfinished(
        &self,
        links: &BTreeSet<String>,
        reader: Option<u64>,
        faces: &Faces,
    ) -> Vec<Unfinished> {
        let mut works: Vec<(bool, Stood, &String)> = (links.iter())
            .filter_map(|link| {
                let stood = self.stands_unfinished(link)?;
                let waits_on_me = reader.is_some_and(|me| stood.waits_on(me));
                Some((waits_on_me, stood, link))
            })
            .collect();
        works.sort_by_key(|(waits_on_me, stood, _)| (!waits_on_me, std::cmp::Reverse(stood.since)));
        (works.into_iter())
            .map(|(_, stood, link)| Unfinished {
                line: self.said(&stood, faces),
                link: link.clone(),
                at_work: match stood.stands {
                    Stands::Working {
                        agent,
                        conversation,
                        ..
                    } => Some((agent, conversation)),
                    Stands::Held(_) | Stands::Stopped | Stands::Said { .. } => None,
                },
            })
            .collect()
    }
}

impl Conversation {
    pub(crate) fn hold_linked(&mut self, cx: &mut Context<Self>) {
        let linked = cx.new(|_| Linked::default());
        cx.observe(&linked, |chat, _, cx| chat.linked_moved(cx))
            .detach();
        self.linked = Some(linked);
    }

    pub(crate) fn linked(&self) -> &Entity<Linked> {
        self.linked.as_ref().expect("held since the view attached")
    }

    pub(crate) fn settle_linked(&mut self, embedded: BTreeSet<String>, cx: &mut Context<Self>) {
        let roots: Vec<u64> = (self.room.iter())
            .flat_map(|room| room.threads.roots())
            .collect();
        for root in roots {
            self.follow_thread_links(root, cx);
        }
        let asked: BTreeSet<String> = (embedded.into_iter())
            .chain(self.thread_links())
            .chain(self.linking_shown())
            .filter(|link| self.names_a_thing_here(link))
            .collect();
        let (linked, chain) = (self.linked().clone(), self.session.chain_id.clone());
        linked.update(cx, |linked, cx| {
            linked.show(&chain, asked.into_iter().collect(), cx);
        });
        self.linked_moved(cx);
    }

    // What the lines wait for is followed, and which of the things want the reader's answer.
    fn linked_moved(&mut self, cx: &mut Context<Self>) {
        let linked = self.linked().clone();
        let here = self.holds_here().map(|(_, hold)| hold);
        let holds: Vec<Hold> = linked.get().holds().chain(here).collect();
        let channels: BTreeSet<String> = (holds.iter())
            .filter_map(|hold| match hold {
                Hold::Message { channel, .. } => Some(channel.clone()),
                _ => None,
            })
            .collect();
        for at in channels.iter().filter_map(|channel| waited_at(channel)) {
            self.follow_place_name(&at, cx);
        }
        let called = |channel: String| Some((channel.clone(), self.waited_place(&channel)?));
        let places = channels.into_iter().filter_map(called).collect();
        linked.update(cx, |linked, cx| linked.follow_holds(holds, places, cx));
        self.settle_offers(cx);
    }

    fn names_a_thing_here(&self, link: &str) -> bool {
        let chain = &self.session.chain_id;
        let on_this_chain = ducklink::Link::parse(link)
            .is_ok_and(|link| Some(link.chain) == chain.parse::<ducklink::ChainId>().ok());
        let a_message = links::link_target(chain, &self.stored, link).is_some_and(|at| at.1 != 0);
        on_this_chain && !a_message
    }

    pub(crate) fn thread_links(&self) -> BTreeSet<String> {
        let threads = self.room.iter().flat_map(|room| room.threads.values());
        let mut links = BTreeSet::new();
        for thread in threads {
            let written = thread.links.written.ready().into_iter();
            links
                .extend(written.flat_map(|written| written.items.iter().map(|(_, at)| at.clone())));
        }
        links
    }

    pub(crate) fn thread_moved(&mut self, thread: &view::Entity<Thread>, cx: &mut Context<Self>) {
        let held = (self.room.as_ref()).is_some_and(|room| room.threads.hold(thread));
        if held {
            let root = thread.get().root;
            self.settle_shown_links(cx);
            self.settle_followed(cx);
            self.lay(crate::Pane::Thread(root), cx);
        }
    }

    fn follow_thread_links(&mut self, root: u64, cx: &mut Context<Self>) {
        let Some(room) = &self.room else { return };
        let Some(thread) = room.threads.entity(root).filter(|_| !self.sealed(&room.id)) else {
            return;
        };
        let at = place::in_thread(&room.id, Some(root));
        thread.clone().update(cx, |thread: &mut Thread, cx| {
            let limit = thread.links.limit;
            let limit = limit.unwrap_or_else(|| crate::room::screenful(cx) as u64);
            thread.links.limit = Some(limit);
            let asked = conversations_contract::ask::ThreadLinks {
                at,
                page: chat_contract::PageRequest::first(limit),
            };
            cx.stand(
                thread,
                |thread| &mut thread.links.written,
                asked,
                Walked::of,
                |thread, _| thread.links.landed(),
            );
        });
    }

    pub(crate) fn hold_said(&self, hold: &Hold) -> String {
        self.linked()
            .read(|linked| linked.naming(self.names(), |names| hold.said(names)))
    }

    pub(crate) fn waits_on(&self, link: &str, account: u64) -> bool {
        self.linked().get().waits_on(link, account)
    }

    pub(crate) fn standing_is_coming(&self, link: &str) -> bool {
        let link = link.to_owned();
        self.linked().tells(move |linked| linked.is_coming(&link))
    }

    pub(crate) fn linked_line(&self, link: &str) -> Option<Line> {
        let (link, faces) = (link.to_owned(), self.faces().clone());
        self.linked()
            .tells(move |linked| linked.line(&link, &faces))
    }

    pub(crate) fn linked_move(
        &self,
        link: &str,
        line: &Line,
        cx: &App,
    ) -> Option<design::Moved<Drawn>> {
        self.stood.row(link.to_owned(), Drawn(line.clone()), cx)
    }

    fn waited_place(&self, channel: &str) -> Option<String> {
        let named = self.place_name(&waited_at(channel)?)?;
        let a_chat_room = !channel.starts_with('/');
        Some(match a_chat_room {
            true => format!("#{}", named.title),
            false => named.title.clone(),
        })
    }

    fn links_of(&self, root: u64) -> BTreeSet<String> {
        let thread = self.thread(root);
        let written = thread
            .as_ref()
            .and_then(|thread| thread.links.written.ready());
        (written.into_iter())
            .flat_map(|written| &written.items)
            .map(|(_, link)| link)
            .chain(self.linking_thread(root))
            .cloned()
            .collect()
    }

    pub(crate) fn has_unfinished(&self, root: u64) -> bool {
        let links = self.links_of(root);
        self.linked().tells(move |linked| {
            let mut links = links.iter();
            links.any(|link| linked.stands_unfinished(link).is_some())
        })
    }

    pub(crate) fn unfinished(&self, root: u64) -> Vec<Unfinished> {
        let (links, reader) = (self.links_of(root), self.my_account());
        let faces = self.faces().clone();
        self.linked()
            .tells(move |linked| linked.unfinished(&links, reader, &faces))
    }

    pub(crate) fn waits_ticked(&mut self, height: u64, time: u64, cx: &mut Context<Self>) {
        self.linked().clone().update(cx, |linked, cx| {
            if linked.waits.ticked(height, time) {
                cx.notify();
            }
        });
    }
}

fn waited_at(channel: &str) -> Option<String> {
    if channel.starts_with('/') {
        return Some(channel.to_owned());
    }
    let a_direct_room = chat_contract::dm_peers(channel).is_some();
    let room = conversations_contract::Address::of(chat_contract::room(channel));
    (!a_direct_room).then(|| place::of_address(&room))
}
