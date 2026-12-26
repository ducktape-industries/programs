//! How what the shown links name stands (`working_view::Stood`): each linked program's own word
//! (`link_standings`), the agents bound there (harness's `StandingAt`) and what their turns do; and
//! the links of each open thread, written there or linking it (`linking`), whose unfinished ones its foot lists.
use std::collections::BTreeSet;

use harness_contract::BoundConversation;
use view::labels::Standings;
use view::prelude::*;
use working_view::{Hold, Line, Names, SaysWaits, Stands, Stood, Turns, Waits};

use crate::{Conversation, Thread, links, place};

#[derive(Default)]
pub(crate) struct Linked {
    owners: Standings,
    there: Reread<There>,
    there_limit: Option<u64>,
    asked: Vec<String>,
    turns: Turns,
    waits: Waits,
    clock: Option<Entity<Clock>>,
    moves: design::Moves<String, Drawn>,
}

/// The block time the lines of linked things say how long ago at.
#[derive(Default)]
pub(crate) struct Clock {
    now: Option<u64>,
}

/// A link's line as its card drew it, the same to its moves while the thing stands the same way.
#[derive(Clone, Debug)]
pub(crate) struct Drawn(pub(crate) Line);

impl PartialEq for Drawn {
    fn eq(&self, other: &Self) -> bool {
        self.0.stands_as(&other.0)
    }
}

impl Linked {
    pub(crate) fn asked(&self) -> &[String] {
        &self.asked
    }

    fn now(&self) -> Option<u64> {
        self.clock.as_ref()?.get().now
    }

    fn passed(&self, time: u64, cx: &mut Context<Conversation>) {
        let Some(clock) = &self.clock else { return };
        clock.update(cx, |clock, cx| {
            clock.now = Some(time);
            cx.notify();
        });
    }
}

impl SaysWaits for Conversation {
    fn waits(&mut self) -> &mut Waits {
        &mut self.linked.waits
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

/// Who harness said is at each of the links it was asked about.
#[derive(Clone, Debug, PartialEq)]
struct There {
    links: Vec<String>,
    said: Walked<(String, BoundConversation)>,
}

impl There {
    fn at(&self, link: &str) -> Option<Vec<&BoundConversation>> {
        let all_said = !self.said.more && self.links.iter().any(|asked| asked == link);
        let rows = self.said.items.iter().filter(|(at, _)| at == link);
        all_said.then(|| rows.map(|(_, row)| row).collect())
    }
}

/// What a thread's foot knows of its links.
#[derive(Default)]
pub(crate) struct ThreadLinks {
    written: Reread<Walked<(u64, String)>>,
    limit: Option<u64>,
    pub(crate) unfolded: bool,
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
pub(crate) struct Unfinished {
    pub(crate) link: String,
    pub(crate) line: Line,
    pub(crate) agent: Option<u64>,
}

impl Conversation {
    pub(crate) fn hold_clock(&mut self, cx: &mut Context<Self>) {
        self.linked.clock = Some(cx.new(|_| Clock::default()));
    }

    pub(crate) fn clock_held(&self) -> &Entity<Clock> {
        (self.linked.clock.as_ref()).expect("held since the view attached")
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
        let chain = self.session.chain_id.clone();
        let one_read_for_every_link = asked.len() as u64;
        self.linked.owners.show(
            &chain,
            asked.iter().cloned(),
            one_read_for_every_link,
            cx,
            |chat| &mut chat.linked.owners,
        );
        self.linked.asked = asked.into_iter().collect();
        self.follow_there(cx);
        self.follow_holds(cx);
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

    /// A thread moved by itself: the links its messages write are followed, and its rows laid.
    pub(crate) fn thread_moved(&mut self, thread: &view::Entity<Thread>, cx: &mut Context<Self>) {
        let held = (self.room.as_ref()).is_some_and(|room| room.threads.hold(thread));
        if held {
            let root = thread.get().root;
            self.settle_previews(cx);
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

    fn there_ask(&mut self, cx: &App) -> Option<harness_contract::ask::StandingAt> {
        if self.linked.asked.is_empty() {
            return None;
        }
        let asked = &mut self.linked.there_limit;
        let limit = *asked.get_or_insert_with(|| crate::room::screenful(cx) as u64);
        Some(harness_contract::ask::StandingAt {
            links: self.linked.asked.clone(),
            page: harness_contract::PageRequest::first(limit),
        })
    }

    fn follow_there(&mut self, cx: &mut Context<Self>) {
        let Some(asked) = self.there_ask(cx) else {
            self.linked.there = Reread::default();
            self.linked.there_limit = None;
            return self.follow_linked_turns(cx);
        };
        let links = asked.links.clone();
        cx.stand(
            self,
            |chat| &mut chat.linked.there,
            asked,
            move |page| There {
                links: links.clone(),
                said: Walked::of(page),
            },
            Self::there_landed,
        );
    }

    fn there_landed(&mut self, cx: &mut Context<Self>) {
        let more = (self.linked.there.ready()).is_some_and(|there| there.said.more);
        if more {
            let limit = self.linked.there_limit;
            self.linked.there_limit = limit.map(|limit| limit.saturating_mul(2));
            self.follow_there(cx);
        }
        self.follow_linked_turns(cx);
    }

    fn follow_linked_turns(&mut self, cx: &mut Context<Self>) {
        let working: Vec<u64> = (self.there())
            .filter(|(_, row)| row.asking != harness_contract::Asking::Idle)
            .map(|(_, row)| row.conversation)
            .collect();
        working_view::follow(
            self,
            |chat| &mut chat.linked.turns,
            Self::linked_doings,
            working,
            cx,
        );
    }

    fn linked_doings(&self) -> Vec<String> {
        (self.there())
            .filter(|(_, row)| row.asking != harness_contract::Asking::Idle)
            .map(|(_, row)| working_view::doing(row, &self.linked.turns))
            .collect()
    }

    fn there(&self) -> impl Iterator<Item = &(String, BoundConversation)> {
        let there = self.linked.there.ready().into_iter();
        there.flat_map(|there| &there.said.items)
    }

    fn stood(&self, link: &str) -> Option<Stood> {
        let there = (self.linked.there.ready()).and_then(|there| there.at(link));
        let owner = self.linked.owners.answer(link);
        let chain = &self.session.chain_id;
        Stood::of(owner, there.as_deref(), &self.linked.turns, chain)
    }

    fn naming<T>(&self, says: impl FnOnce(&mut Names) -> T) -> T {
        let mut names = Names {
            account: &mut |account| {
                crate::ui::answering::name(self, &chat_contract::Principal::Account(account))
            },
            place: &|channel| self.waited_place(channel),
            waits: &self.linked.waits,
        };
        says(&mut names)
    }

    fn line(&self, stood: &Stood) -> Line {
        let face = |agent| self.faces().of(agent);
        self.naming(|names| Line::of(stood, names, face, self.linked.now()))
    }

    pub(crate) fn hold_said(&self, hold: &Hold) -> String {
        self.naming(|names| hold.said(names))
    }

    pub(crate) fn waits_on(&self, link: &str, account: u64) -> bool {
        self.stood(link)
            .is_some_and(|stood| stood.waits_on(account))
    }

    pub(crate) fn standing_is_coming(&self, link: &str) -> bool {
        self.linked.owners.is_coming(link) || self.linked.there.is_loading()
    }

    pub(crate) fn linked_line(&self, link: &str) -> Option<Line> {
        self.stood(link).map(|stood| self.line(&stood))
    }

    pub(crate) fn linked_move(
        &self,
        link: &str,
        cx: &mut Context<Self>,
    ) -> Option<design::Moved<Drawn>> {
        let line = self.linked_line(link)?;
        self.linked.moves.row(link.to_owned(), Drawn(line), cx)
    }

    fn waited_place(&self, channel: &str) -> Option<String> {
        let named = self.place_name(&waited_at(channel)?)?;
        let a_chat_room = !channel.starts_with('/');
        Some(match a_chat_room {
            true => format!("#{}", named.title),
            false => named.title.clone(),
        })
    }

    fn follow_holds(&mut self, cx: &mut Context<Self>) {
        let holds: Vec<Hold> = (self.linked.asked.iter())
            .filter_map(|link| self.stood(link)?.hold().cloned())
            .chain(self.holds_here().map(|(_, hold)| hold))
            .collect();
        let places: Vec<String> = (holds.iter())
            .filter_map(|hold| match hold {
                Hold::Message { channel, .. } => waited_at(channel),
                _ => None,
            })
            .collect();
        for at in places {
            self.follow_place_name(&at, cx);
        }
        let chain = self.session.chain_id.clone();
        working_view::follow_waits(self, &chain, holds, cx);
    }

    pub(crate) fn unfinished(&self, root: u64) -> Vec<Unfinished> {
        let thread = self.thread(root);
        let written = thread
            .as_ref()
            .and_then(|thread| thread.links.written.ready());
        let links: BTreeSet<&String> = (written.into_iter())
            .flat_map(|written| &written.items)
            .map(|(_, link)| link)
            .chain(self.linking_thread(root))
            .collect();
        let me = self.my_account();
        let mut works: Vec<(bool, Stood, String)> = (links.into_iter())
            .filter(|link| {
                let owner = self.linked.owners.answer(link);
                owner.is_some_and(|owner| !owner.stage.is_over())
            })
            .filter_map(|link| {
                let stood = self.stood(link)?;
                let waits_on_me = me.is_some_and(|me| stood.waits_on(me));
                Some((waits_on_me, stood, link.clone()))
            })
            .collect();
        works.sort_by_key(|(waits_on_me, stood, _)| (!waits_on_me, std::cmp::Reverse(stood.since)));
        (works.into_iter())
            .map(|(_, stood, link)| Unfinished {
                line: self.line(&stood),
                link,
                agent: match stood.stands {
                    Stands::Working { agent, .. } => Some(agent),
                    Stands::Held(_) | Stands::Stopped | Stands::Said { .. } => None,
                },
            })
            .collect()
    }

    pub(crate) fn waits_ticked(&mut self, height: u64, time: u64, cx: &mut Context<Self>) {
        if self.linked.waits.ticked(height, time) {
            self.linked.passed(time, cx);
            cx.notify();
        }
    }

    pub(crate) fn linked_ticked(&mut self, time: u64, cx: &mut Context<Self>) {
        let drawn = self.linked.now();
        let reads_otherwise = drawn.is_none_or(|drawn| {
            let mut stood = (self.linked.asked.iter()).filter_map(|link| self.stood(link));
            stood.any(|stood| design::ago(drawn, stood.since) != design::ago(time, stood.since))
        });
        if reads_otherwise {
            self.linked.passed(time, cx);
        }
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
