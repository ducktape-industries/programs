//! How what the shown links name stands (`working_view::Stood`): each linked program's own word
//! (`link_standings`), the agents bound there (harness's `StandingAt`) and what their turns do; and
//! the links each open thread's messages write, whose unfinished ones its foot lists.
use std::collections::BTreeSet;

use harness_contract::BoundConversation;
use view::Live;
use view::labels::Standings;
use view::prelude::*;
use working_view::{Hold, Line, Names, Stands, Stood, Turns};

use crate::room::thread_of;
use crate::{Conversation, links, place};

#[derive(Default)]
pub(crate) struct Linked {
    owners: Standings,
    there: Live<There>,
    there_limit: Option<u64>,
    asked: Vec<String>,
    turns: Turns,
    now: Option<u64>,
}

impl Linked {
    pub(crate) fn asked(&self) -> &[String] {
        &self.asked
    }
}

/// The first page of a listing, and whether more follows it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Walked<T> {
    items: Vec<T>,
    more: bool,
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
    written: Live<Walked<(u64, String)>>,
    limit: Option<u64>,
    pub(crate) unfolded: bool,
}

/// One linked thing not finished yet, as a thread's foot lists it.
pub(crate) struct Unfinished {
    pub(crate) link: String,
    pub(crate) line: Line,
}

impl Conversation {
    pub(crate) fn settle_linked(&mut self, embedded: BTreeSet<String>, cx: &mut Context<Self>) {
        let roots: Vec<u64> = (self.room.iter())
            .flat_map(|room| room.threads.keys().copied())
            .collect();
        for root in roots {
            self.stand_thread_links(root, cx);
        }
        let asked: BTreeSet<String> = (embedded.into_iter())
            .chain(self.thread_links())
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
        self.stand_there(cx);
        self.read_waited_places(cx);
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
        threads
            .filter_map(|thread| thread.links.written.ready())
            .flat_map(|written| &written.items)
            .map(|(_, link)| link.clone())
            .collect()
    }

    fn thread_links_ask(
        &mut self,
        root: u64,
        cx: &App,
    ) -> Option<conversations_contract::ask::ThreadLinks> {
        let sealed = self.sealed(&self.room.as_ref()?.id);
        let room = self.room.as_mut()?;
        let asked = &mut room.threads.get_mut(&root)?.links.limit;
        let limit = *asked.get_or_insert_with(|| crate::room::screenful(cx) as u64);
        (!sealed).then(|| conversations_contract::ask::ThreadLinks {
            at: place::in_thread(&room.id, Some(root)),
            page: chat_contract::PageRequest::first(limit),
        })
    }

    fn stand_thread_links(&mut self, root: u64, cx: &mut Context<Self>) {
        let Some(asked) = self.thread_links_ask(root, cx) else {
            return;
        };
        cx.live_then(
            self,
            move |chat| &mut thread_of(chat, root).links.written,
            asked,
            |page| Some(Walked::of(page)),
            move |chat, cx| chat.read_thread_links(root, cx),
            move |chat, cx| chat.thread_links_landed(root, cx),
        );
    }

    fn read_thread_links(&mut self, root: u64, cx: &mut Context<Self>) {
        let Some(asked) = self.thread_links_ask(root, cx) else {
            return;
        };
        cx.reread_then(
            self,
            move |chat| &mut *thread_of(chat, root).links.written,
            move |_, cx| {
                let read = cx.host().query(asked);
                async move { read.await.map(Walked::of) }
            },
            move |chat, cx| chat.read_thread_links(root, cx),
            move |chat, cx| chat.thread_links_landed(root, cx),
        );
    }

    fn thread_links_landed(&mut self, root: u64, cx: &mut Context<Self>) {
        let links = &mut thread_of(self, root).links;
        let more = links.written.ready().is_some_and(|written| written.more);
        if more {
            links.limit = links.limit.map(|limit| limit.saturating_mul(2));
            self.stand_thread_links(root, cx);
            self.read_unstood_thread_links(root, cx);
        }
    }

    fn read_unstood_thread_links(&mut self, root: u64, cx: &mut Context<Self>) {
        if !thread_of(self, root).links.written.stands() {
            self.read_thread_links(root, cx);
        }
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

    fn stand_there(&mut self, cx: &mut Context<Self>) {
        let Some(asked) = self.there_ask(cx) else {
            self.linked.there = Live::default();
            self.linked.there_limit = None;
            return self.follow_linked_turns(cx);
        };
        let links = asked.links.clone();
        cx.live_then(
            self,
            |chat| &mut chat.linked.there,
            asked,
            move |page| {
                Some(There {
                    links: links.clone(),
                    said: Walked::of(page),
                })
            },
            Self::read_there,
            Self::there_landed,
        );
    }

    fn read_there(&mut self, cx: &mut Context<Self>) {
        let Some(asked) = self.there_ask(cx) else {
            return;
        };
        cx.reread_then(
            self,
            |chat| &mut *chat.linked.there,
            move |_, cx| {
                let links = asked.links.clone();
                let read = cx.host().query(asked);
                async move {
                    let said = Walked::of(read.await?);
                    Ok(There { links, said })
                }
            },
            Self::read_there,
            Self::there_landed,
        );
    }

    fn there_landed(&mut self, cx: &mut Context<Self>) {
        let more = (self.linked.there.ready()).is_some_and(|there| there.said.more);
        if more {
            let limit = self.linked.there_limit;
            self.linked.there_limit = limit.map(|limit| limit.saturating_mul(2));
            self.stand_there(cx);
            if !self.linked.there.stands() {
                self.read_there(cx);
            }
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
        Stood::of(owner, there.as_deref(), &self.linked.turns)
    }

    fn line(&self, stood: &Stood) -> Line {
        let mut names = Names {
            account: &mut |account| {
                crate::ui::answering::name(self, &chat_contract::Principal::Account(account))
            },
            place: &|channel| self.waited_place(channel),
        };
        Line::of(stood, &mut names, self.linked.now)
    }

    pub(crate) fn waits_on(&self, link: &str, account: u64) -> bool {
        self.stood(link)
            .is_some_and(|stood| stood.waits_on(account))
    }

    pub(crate) fn linked_line(&self, link: &str) -> Option<Line> {
        self.stood(link).map(|stood| self.line(&stood))
    }

    fn waited_place(&self, channel: &str) -> Option<String> {
        let named = self.place_name(&waited_at(channel)?)?;
        let a_chat_room = !channel.starts_with('/');
        Some(match a_chat_room {
            true => format!("#{}", named.title),
            false => named.title.clone(),
        })
    }

    fn read_waited_places(&mut self, cx: &mut Context<Self>) {
        let waited: Vec<String> = (self.linked.asked.iter())
            .filter_map(|link| match self.stood(link)?.stands {
                Stands::Held(Hold::Message { channel, .. }) => waited_at(&channel),
                _ => None,
            })
            .collect();
        for at in waited {
            self.read_place_name(&at, cx);
        }
    }

    pub(crate) fn unfinished(&self, root: u64) -> Vec<Unfinished> {
        let thread = self.room.as_ref().and_then(|room| room.threads.get(&root));
        let written = thread.and_then(|thread| thread.links.written.ready());
        let links: BTreeSet<&String> = (written.into_iter())
            .flat_map(|written| &written.items)
            .map(|(_, link)| link)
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
            })
            .collect()
    }

    pub(crate) fn linked_ticked(&mut self, time: u64, cx: &mut Context<Self>) {
        let drawn = self.linked.now;
        let reads_otherwise = drawn.is_none_or(|drawn| {
            let mut stood = (self.linked.asked.iter()).filter_map(|link| self.stood(link));
            stood.any(|stood| design::ago(drawn, stood.since) != design::ago(time, stood.since))
        });
        if reads_otherwise {
            self.linked.now = Some(time);
            cx.notify();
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
