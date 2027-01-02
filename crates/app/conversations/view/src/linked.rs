//! How what the shown links name stands (`working_view::Stood`): each linked program's own word
//! (`link_standings`), the agents who work there and what their turns do; and
//! the links of each open thread, written there or linking it (`linking`), whose unfinished ones its foot lists.
use std::collections::{BTreeMap, BTreeSet};

use agents_trait::Work;
use view::accounts::Names;
use view::faces::Faces;
use view::labels::Standings;
use view::prelude::*;
use working_view::{Doing, Hold, Line, SaysWaits, Stands, Stood, Turns, Waits};

use crate::{Conversation, Thread, links, place};

/// How what the conversation's shown links name stands: each linked program's own word, the agents
/// bound there and what their turns do, with what their lines are said by. It moves as any of them
/// does, so a card asks it for its own line (`Entity::tells`) and is drawn again when that moved.
#[derive(Default)]
pub(crate) struct Linked {
    chain: String,
    owners: Standings,
    there: BTreeMap<String, Reread<Vec<Work>>>,
    turns: Turns,
    waits: Waits,
}

/// Why the card has no standing to draw under its title.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum WithoutLine {
    Reading,
    Unavailable,
    Caption,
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
    fn of(page: conversations_contract::PageResponse<T>) -> Self {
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

impl Linked {
    pub(crate) fn shows(&self, link: &str) -> bool {
        self.there.contains_key(link)
    }

    pub(crate) fn asked(&self) -> impl Iterator<Item = &String> {
        self.there.keys()
    }

    fn show(&mut self, chain: &str, asked: BTreeSet<String>, cx: &mut Context<Self>) {
        let is_as_shown = (self.chain == chain) & self.asked().eq(asked.iter());
        if !is_as_shown {
            self.chain = chain.to_owned();
            self.there.retain(|link, _| asked.contains(link));
            for link in &asked {
                if !self.shows(link) {
                    self.follow_there(link.clone(), cx);
                }
            }
            self.follow_turns(cx);
            cx.notify();
        }
        let one_read_for_every_link = asked.len() as u64;
        self.owners
            .show(chain, asked, one_read_for_every_link, cx, |linked| {
                &mut linked.owners
            });
    }

    fn follow_there(&mut self, link: String, cx: &mut Context<Self>) {
        let (key, again) = (link.clone(), link.clone());
        cx.reread_then(
            self,
            move |linked| linked.there.entry(key.clone()).or_default(),
            move |_, reading| {
                let there = working_view::there(reading.host(), [link.clone()]);
                async move {
                    Ok(there
                        .await?
                        .remove(&link)
                        .expect("one row set per link asked"))
                }
            },
            move |linked, cx| linked.follow_there(again, cx),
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

    fn at_work(&self) -> impl Iterator<Item = &Work> {
        let rows = self
            .there
            .values()
            .filter_map(|slot| slot.ready())
            .flatten();
        rows.filter(|row| row.is_at_work)
    }

    fn stood(&self, link: &str) -> Option<Stood> {
        let there = self.there.get(link).and_then(|slot| slot.ready());
        let there: Option<Vec<&Work>> = there.map(|rows| rows.iter().collect());
        let owner = self.owners.answer(link);
        Stood::of(owner, there.as_deref(), &self.turns)
    }

    fn waits_on(&self, link: &str, account: u64) -> bool {
        self.stood(link)
            .is_some_and(|stood| stood.waits_on(account))
    }

    fn holds(&self) -> impl Iterator<Item = Hold> {
        self.asked()
            .filter_map(|link| self.stood(link)?.hold().cloned())
    }

    pub(crate) fn naming<T>(
        &self,
        names: &Names,
        says: impl FnOnce(&mut working_view::Names) -> T,
    ) -> T {
        says(&mut working_view::Names {
            account: &mut |account| {
                names.member(&conversations_contract::Principal::Account(account))
            },
            waits: &self.waits,
        })
    }

    fn said(&self, stood: &Stood, faces: &Faces) -> Line {
        let face = |agent| faces.of(agent);
        self.naming(faces.names(), |names| {
            Line::of(stood, names, face, stood.since)
        })
    }

    fn line(&self, link: &str, faces: &Faces) -> Result<Line, WithoutLine> {
        let agents = self.there.get(link).is_some_and(|slot| slot.is_loading());
        let reading = self.owners.is_coming(link) || agents;
        if reading {
            return Err(WithoutLine::Reading);
        }
        match self.stood(link) {
            Some(stood) => Ok(self.said(&stood, faces)),
            None if self.owners.answer(link).is_some() => Err(WithoutLine::Unavailable),
            None => Err(WithoutLine::Caption),
        }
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
        // what has only just been found at work is read as the newest until it says when it moved
        let moved = |stood: &Stood| stood.since.unwrap_or(u64::MAX);
        works
            .sort_by_key(|(waits_on_me, stood, _)| (!waits_on_me, std::cmp::Reverse(moved(stood))));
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
            linked.show(&chain, asked, cx);
        });
        self.linked_moved(cx);
    }

    // What the lines wait for is followed, and which of the things want the reader's answer.
    fn linked_moved(&mut self, cx: &mut Context<Self>) {
        self.follow_holds_here(cx);
        self.settle_offers(cx);
    }

    pub(crate) fn follow_holds_here(&self, cx: &mut Context<Self>) {
        let linked = self.linked().clone();
        let here = self.holds_here().map(|(_, hold)| hold);
        let work = self.work().get();
        let rows = work.marks().iter().chain(work.related());
        let rows = rows.filter(|_| self.at_the_end.is_some());
        let owners = working_view::session_owners(rows.clone());
        let chain = &self.session.chain_id;
        linked.update(cx, |linked, cx| {
            working_view::follow_owners(linked, chain, owners, cx);
            let sessions =
                rows.filter_map(|row| linked.waits.session(row, &work.turns)?.hold().cloned());
            let holds = linked.holds().chain(here).chain(sessions).collect();
            working_view::follow_waits(linked, chain, holds, cx);
        });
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
        let is_sealed = self.seal_held(&room.id) == crate::seals::Seal::Sealed;
        let Some(thread) = room.threads.entity(root).filter(|_| !is_sealed) else {
            return;
        };
        let at = place::in_thread(&room.id, Some(root));
        thread.clone().update(cx, |thread: &mut Thread, cx| {
            let limit = thread.links.limit;
            let limit = limit.unwrap_or_else(|| crate::room::screenful(cx) as u64);
            thread.links.limit = Some(limit);
            let asked = conversations_contract::ask::ThreadLinks {
                at,
                page: conversations_contract::PageRequest::first(limit),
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

    pub(crate) fn linked_line(&self, link: &str) -> Result<Line, WithoutLine> {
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
}
