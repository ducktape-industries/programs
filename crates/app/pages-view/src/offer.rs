//! What a page nobody has written in offers under its title: jobs to ask an agent for. A press says
//! the job on the page as the reader's own comment and the agent named in it goes on from there, so
//! nothing of it is kept but that comment.
use conversations_contract::{Access, Posting, Readers};
use harness_contract::{AskableAgent, PageRequest};
use pages_contract::PageId;
use view::host::Ended;
use view::prelude::*;

use crate::block::Kind;
use crate::discussion::Talk;
use crate::doc::Doc;
use crate::{Cx, Pages, Side, store, words};

/// A page an agent could keep, and what the reader's comment asks for it.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Job {
    pub(crate) id: &'static str,
    pub(crate) name: &'static str,
    asks: &'static str,
}

pub(crate) static JOBS: [Job; 5] = [
    Job {
        id: "morning",
        name: "Morning board",
        asks: "Keep this page as my morning board. At the top, what waits on me and what was \
               finished for me, as lists that read the network live, so they are right whenever I \
               open the page. Under them, the few things that need me today, which you write again \
               each morning. Ask me here what to watch if you can't tell.",
    },
    Job {
        id: "release",
        name: "Release prep",
        asks: "Keep this page as the board for our next release: what is left to do, who has it \
               and what is stuck, as lists that read the network live where they can, then a \
               checklist I can tick and a draft of the release notes. Keep it current as work \
               lands. Ask me here which release it is.",
    },
    Job {
        id: "inbox",
        name: "Customer inbox",
        asks: "Keep this page as our customer inbox: what customers ask and report, each with who \
               said it, where, and what became of it, the unanswered ones first. Ask me here where \
               our customers write to us.",
    },
    Job {
        id: "review",
        name: "Weekly review",
        asks: "Keep this page as our weekly review. Each week, add a section at the top: what we \
               finished, what slipped and why, what we learned and what comes next. Ask me here \
               which day suits us and whose work it covers.",
    },
    Job {
        id: "research",
        name: "Research notes",
        asks: "Keep this page as notes on one subject: what we know with its sources, what is \
               still open, and what changed since the last time you looked, newest first. Ask me \
               here what to look into.",
    },
];

/// Whom the page offers to ask, and the job on its way to them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Offered {
    pub(crate) agent: AskableAgent,
    pub(crate) sent: Option<&'static str>,
}

#[derive(Default)]
pub(crate) struct Offer {
    first_askable: Reread<Option<AskableAgent>>,
    is_open_to_all: Reread<bool>,
    is_asked_in_words: bool,
}

fn is_blank(doc: &Doc) -> bool {
    let mut lines = doc.rows.iter().skip(1).map(|line| &line.block);
    lines.all(|line| (line.kind == Kind::Paragraph) & line.inline.text.is_empty())
}

fn is_unsaid(talk: &Talk) -> bool {
    let parts = talk.parts.ready();
    let is_no_block_spoken_on = parts.is_some_and(|parts| parts.iter().all(|part| part.count == 0));
    is_no_block_spoken_on & (talk.is_page_spoken_on.ready() == Some(&false))
}

fn lets_anyone_in(access: Option<Access>) -> bool {
    access.is_some_and(|access| {
        (access.readers == Readers::Anyone) & (access.posting == Posting::Anyone)
    })
}

impl Pages {
    fn is_untouched(&self) -> bool {
        self.doc.as_ref().is_some_and(is_blank) & is_unsaid(&self.open_page.talk)
    }

    pub(crate) fn settle_offer(&mut self, cx: Cx) {
        let Some((page, account)) = self.shown_page().zip(self.me) else {
            return;
        };
        if self.open_page.talk.is_page_spoken_on.ready() == Some(&true) {
            self.jobs_sent.remove(&page);
        }
        if !self.is_untouched() {
            return;
        }
        cx.stand(
            self,
            |view| &mut view.open_page.offer.is_open_to_all,
            pages_contract::ask::Discussable {
                kind: pages_contract::discussed::PAGE.to_owned(),
                id: page.to_string(),
            },
            lets_anyone_in,
            |_, _| {},
        );
        cx.stand(
            self,
            |view| &mut view.open_page.offer.first_askable,
            harness_contract::ask::Askable {
                account,
                page: PageRequest::first(1),
            },
            |askable| askable.items.into_iter().next(),
            |_, _| {},
        );
    }

    pub(crate) fn offered(&self) -> Option<Offered> {
        let page = self.shown_page()?;
        let offer = &self.open_page.offer;
        let is_open_to_all = offer.is_open_to_all.ready() == Some(&true);
        let agent = offer.first_askable.ready()?.clone()?;
        (is_open_to_all & self.is_untouched()).then_some(Offered {
            agent,
            sent: self.jobs_sent.get(&page).copied(),
        })
    }

    pub(crate) fn asked_in_words(&self) -> Option<AskableAgent> {
        let offered = self.offered()?;
        self.open_page
            .offer
            .is_asked_in_words
            .then_some(offered.agent)
    }

    pub(crate) fn ask_in_words(&mut self, cx: Cx) {
        self.open_page.offer.is_asked_in_words = true;
        self.side = Side::Discussion;
        cx.notify();
    }

    pub(crate) fn asks_in_words_no_more(&mut self) {
        self.open_page.offer.is_asked_in_words = false;
    }

    pub(crate) fn ask_for(&mut self, job: &'static Job, cx: Cx) {
        let free = self.offered().filter(|offered| offered.sent.is_none());
        let Some((offered, page)) = free.zip(self.shown_page()) else {
            return;
        };
        self.jobs_sent.insert(page, job.id);
        let host = cx.host();
        let said = format!("<@{}> {}", offered.agent.agent, job.asks);
        let posted = async move {
            let answer = store::say(host.clone(), page, said).await;
            host.ended(conversations_contract::PROGRAM, answer).await
        };
        cx.see_out(posted, move |view, ended, cx| view.asked(page, &ended, cx));
        cx.notify();
    }

    fn asked(&mut self, page: PageId, ended: &Ended, cx: Cx) {
        let is_here = self.shown_page() == Some(page);
        match words::not_done(ended) {
            Some(why) => {
                self.note = Some(why);
                self.jobs_sent.remove(&page);
            }
            None if is_here => self.side = Side::Discussion,
            None => {
                self.jobs_sent.remove(&page);
            }
        }
        cx.notify();
    }
}
