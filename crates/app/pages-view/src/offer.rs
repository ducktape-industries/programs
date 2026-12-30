//! What a page nobody has written in offers under its title: jobs to ask an agent for. A press says
//! the job on the page as the reader's own comment and the agent named in it goes on from there, so
//! nothing of it is kept but that comment.
use agents_trait::{AskableAgent, PageRequest, Whom};
use pages_contract::PageId;
use resource_trait::before::Access;
use resource_trait::{Posting, Readers};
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
    pub(crate) name: Words,
    asks: Words,
}

pub(crate) static JOBS: [Job; 5] = [
    Job {
        id: "morning",
        name: crate::sentences::morning_board,
        asks: crate::sentences::keep_this_page_as_my,
    },
    Job {
        id: "release",
        name: crate::sentences::release_prep,
        asks: crate::sentences::keep_this_page_as_board,
    },
    Job {
        id: "inbox",
        name: crate::sentences::customer_inbox,
        asks: crate::sentences::keep_this_page_as_our,
    },
    Job {
        id: "review",
        name: crate::sentences::weekly_review,
        asks: crate::sentences::keep_this_page_as_our_weekly,
    },
    Job {
        id: "research",
        name: crate::sentences::research_notes,
        asks: crate::sentences::keep_this_page_as_notes,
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
    is_asked_in_words: bool,
}

fn is_blank(doc: &Doc) -> bool {
    let mut lines = doc.rows.iter().skip(1).map(|line| &line.block);
    lines.all(|line| (line.kind == Kind::Paragraph) & line.inline.text.is_empty())
}

fn is_no_block_spoken_on(talk: &Talk) -> bool {
    let parts = talk.parts.ready();
    parts.is_some_and(|parts| parts.iter().all(|part| part.shown.unwrap_or_default() == 0))
}

fn lets_anyone_in(access: &Access) -> bool {
    (access.readers == Readers::Anyone) & (access.posting == Posting::Anyone)
}

impl Pages {
    /// Blank and with no comment on a line of it, which leaves the page's own conversation to look at.
    fn may_be_untouched(&self) -> bool {
        self.doc.as_ref().is_some_and(is_blank) & is_no_block_spoken_on(&self.open_page.talk)
    }

    fn is_untouched(&self) -> bool {
        let is_unsaid = self.open_page.talk.is_page_spoken_on.ready() == Some(&false);
        self.may_be_untouched() & is_unsaid
    }

    pub(crate) fn settle_offer(&mut self, cx: Cx) {
        let Some((page, account)) = self.shown_page().zip(self.me) else {
            return;
        };
        let is_asked = self.may_be_untouched() | self.jobs_sent.contains_key(&page);
        if is_asked {
            self.read_spoken_on(page, cx);
        }
        let is_heard = self.open_page.talk.is_page_spoken_on.ready() == Some(&true);
        if is_heard {
            self.goes_on_in_discussion(page, cx);
        }
        if !self.is_untouched() {
            return;
        }
        cx.stand(
            self,
            |view| &mut view.open_page.offer.first_askable,
            agents_trait::ask::Askable {
                account,
                of: Whom::Anyone,
                page: PageRequest::first(1),
            },
            |askable| askable.items.into_iter().next(),
            |_, _| {},
        );
    }

    fn goes_on_in_discussion(&mut self, page: PageId, cx: Cx) {
        if self.jobs_sent.remove(&page).is_some() {
            self.side = Side::Discussion;
            cx.notify();
        }
    }

    pub(crate) fn offered(&self) -> Option<Offered> {
        let page = self.shown_page()?;
        let offer = &self.open_page.offer;
        let access = self.open_page.access.ready()?.as_ref()?;
        let agent = offer.first_askable.ready()?.clone()?;
        (lets_anyone_in(access) & self.is_untouched()).then_some(Offered {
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
        cx.see_out(store::say(host, page, said), move |view, ended, cx| {
            view.asked(page, &ended, cx)
        });
        cx.notify();
    }

    fn asked(&mut self, page: PageId, ended: &Ended, cx: Cx) {
        let is_here = self.shown_page() == Some(page);
        match words::not_done(ended) {
            Some(why) => {
                self.note = Some(why);
                self.jobs_sent.remove(&page);
            }
            None if is_here => {}
            None => {
                self.jobs_sent.remove(&page);
            }
        }
        cx.notify();
    }
}
