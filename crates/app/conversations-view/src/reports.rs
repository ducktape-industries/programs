//! What was reported to whoever runs the network, opened by its own link (`link::REPORTS`, or one
//! report's): the reports newest first, what the picked one is about as it stands now, and the
//! ops that answer it. It takes the room's place on the screen.
use chat_contract::Principal;
use conversations_contract::{Address, MsgRow, Op, PageRequest, ReportRow, ask, link};
use identity_contract::Standing;
use serde::{Deserialize, Serialize};
use trust_view::{Asking, Someone};
use view::prelude::*;
use view::{Paged, UniformListScrollHandle};

use crate::{Conversation, words};

#[derive(Serialize, Deserialize, Default)]
pub(crate) struct Reports {
    pub(crate) opened: bool,
    picked: Option<u64>,
    #[serde(skip)]
    pages: Option<Paged<ReportRow, Conversation>>,
    #[serde(skip)]
    about: About,
    #[serde(skip)]
    now: Option<u64>,
    #[serde(skip)]
    pub(crate) sending: bool,
    #[serde(skip)]
    pub(crate) deleting: bool,
    #[serde(skip)]
    pub(crate) problem: Option<String>,
    #[serde(skip)]
    walked: Option<u64>,
    #[serde(skip)]
    pub(crate) scroll: UniformListScrollHandle,
    #[serde(skip)]
    pub(crate) results: design::Results,
}

// What the picked report is about, as it stands now.
#[derive(Default)]
struct About {
    message: Reread<Option<MsgRow>>,
    account: Reread<Option<Standing>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Message {
    Unread,
    Stands,
    Deleted,
    // kept to its readers, whom the operator is not one of, or gone with its place
    Unseen,
}

impl Reports {
    pub(crate) fn pages(&self) -> Option<&Paged<ReportRow, Conversation>> {
        self.pages.as_ref()
    }

    pub(crate) fn shown(&self) -> Option<&ReportRow> {
        let picked = self.picked?;
        let rows = self.pages.as_ref()?.rows();
        rows.iter().find(|row| row.number == picked)
    }

    pub(crate) fn walked_to(&self) -> usize {
        let stands_on = self.walked.or(self.picked);
        let rows = self.pages.as_ref().map_or(&[][..], |pages| pages.rows());
        rows.iter()
            .position(|row| Some(row.number) == stands_on)
            .unwrap_or(0)
    }

    pub(crate) fn is_walked(&self, number: u64) -> bool {
        self.walked == Some(number)
    }

    fn listed(&self, index: usize) -> Option<u64> {
        let row = self.pages.as_ref()?.rows().get(index)?;
        Some(row.number)
    }

    pub(crate) fn message(&self) -> Message {
        let message = &self.about.message;
        match (message.ready(), message.failed()) {
            (Some(Some(row)), _) if row.deleted => Message::Deleted,
            (Some(Some(_)), _) => Message::Stands,
            (Some(None), _) | (None, Some(_)) => Message::Unseen,
            (None, None) => Message::Unread,
        }
    }

    pub(crate) fn standing(&self) -> Option<Standing> {
        *self.about.account.ready()?
    }

    pub(crate) fn ago(&self, time: u64) -> String {
        let now = self.now.unwrap_or(time);
        format!("{} ago", design::ago(now, time))
    }

    pub(crate) fn ago_in_words(&self, time: u64) -> String {
        design::ago_in_words(self.now.unwrap_or(time), time)
    }

    fn pick(&mut self, picked: Option<u64>) {
        if self.picked == picked {
            return;
        }
        self.picked = picked;
        self.about = About::default();
        self.deleting = false;
        self.problem = None;
    }
}

// Whom a report is about: who wrote the message, or the account itself.
pub(crate) fn accused(row: &ReportRow) -> Option<u64> {
    let itself = trust_view::account_of(&row.resource);
    let author = row.author.as_ref().and_then(|author| author.account());
    author.or(itself)
}

pub(crate) fn place(row: &ReportRow) -> String {
    crate::place::of_address(&Address::of(row.resource.clone()))
}

pub(crate) fn routed(route: &str) -> Option<Option<u64>> {
    let path: Vec<&str> = route.split('/').collect();
    link::reported(&path)
}

impl Conversation {
    pub(crate) fn open_reports(&mut self, picked: Option<u64>, cx: &mut Context<Self>) {
        self.unfollow_room();
        self.room = None;
        self.reports.opened = true;
        if picked.is_some() {
            self.reports.pick(picked);
        }
        cx.notify();
    }

    pub(crate) fn forget_reports(&mut self) {
        self.reports.pages = None;
        self.reports.about = About::default();
    }

    pub(crate) fn walk_to_report(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(number) = self.reports.listed(index) {
            self.reports.walked = Some(number);
            cx.notify();
        }
    }

    pub(crate) fn pick_report(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(number) = self.reports.listed(index) {
            self.reports.walked = Some(number);
            self.reports.pick(Some(number));
            cx.notify();
        }
    }

    pub(crate) fn settle_reports(&mut self, touch: bool, cx: &mut Context<Self>) {
        let reads = self.reports.opened && self.session.connected;
        if !reads {
            return;
        }
        if self.reports.pages.is_none() {
            let screenful = crate::room::screenful(cx);
            self.reports.pages = Some(Paged::new(
                move |reading, after| crate::queries::reports(reading.host(), after, screenful),
                |chat: &mut Conversation| chat.reports.pages.as_mut(),
                cx,
            ));
        }
        self.reach_the_picked(touch, cx);
        self.follow_the_picked(cx);
    }

    // A report opened by its link is read down to. Beside the list one is always picked, and it
    // stays picked as newer ones arrive over it.
    fn reach_the_picked(&mut self, touch: bool, cx: &mut Context<Self>) {
        if self.reports.shown().is_some() {
            return;
        }
        let picked = self.reports.picked.is_some();
        let Some(pages) = &mut self.reports.pages else {
            return;
        };
        let stopped = pages.failed().is_some() || pages.refused().is_some();
        if stopped || pages.is_loading() {
            return;
        }
        if picked && pages.goes_on() {
            pages.more(cx);
            return;
        }
        let first = pages.rows().first().map(|row| row.number);
        self.reports.pick(first.filter(|_| !touch));
    }

    fn follow_the_picked(&mut self, cx: &mut Context<Self>) {
        let Some(row) = self.reports.shown().cloned() else {
            return;
        };
        if let Some(seq) = row.seq {
            self.follow_place_title(&place(&row), cx);
            let question = ask::Quotes {
                sources: vec![(row.resource.clone(), seq)],
                page: PageRequest::first(1),
            };
            cx.stand(
                self,
                |chat| &mut chat.reports.about.message,
                question,
                |page| page.items.into_iter().next().and_then(|(_, row)| row),
                |_, _| {},
            );
        }
        if let Some(account) = accused(&row) {
            let question = identity_contract::ask::Standings {
                accounts: vec![account],
            };
            cx.stand(
                self,
                |chat| &mut chat.reports.about.account,
                question,
                |standings| standings.into_iter().next().flatten(),
                |_, _| {},
            );
        }
    }

    pub(crate) fn show_reports(&self, rows: std::ops::Range<usize>) {
        if let Some(pages) = &self.reports.pages {
            pages.show(rows);
        }
    }

    pub(crate) fn read_reports_again(&mut self, cx: &mut Context<Self>) {
        if let Some(pages) = &mut self.reports.pages {
            pages.reread(cx);
        }
        cx.notify();
    }

    pub(crate) fn reports_ticked(&mut self, time: u64, cx: &mut Context<Self>) {
        let Some(pages) = &self.reports.pages else {
            return;
        };
        let told = |row: &ReportRow| [Some(row.time), row.settled.as_ref().map(|by| by.time)];
        let moved = self.reports.now.is_none_or(|now| {
            let mut times = pages.rows().iter().flat_map(told).flatten();
            times.any(|then| design::ago(now, then) != design::ago(time, then))
        });
        if moved {
            self.reports.now = Some(time);
            cx.notify();
        }
    }

    // Lets go of what is on top: a dialog, then the report over the list.
    pub(crate) fn reports_back(&mut self, cx: &mut Context<Self>) {
        let is_asking = self.trust_held().get().is_open();
        match (is_asking, self.reports.deleting) {
            (true, _) => self.trust_held().update(cx, trust_view::Trust::close),
            (false, true) => self.reports.deleting = self.reports.sending,
            (false, false) => self.reports.pick(None),
        }
        cx.notify();
    }

    pub(crate) fn open_reported(&mut self, cx: &mut Context<Self>) {
        let Some(row) = self.reports.shown() else {
            return;
        };
        let Some(seq) = row.seq else { return };
        let link = crate::links::message_link(&self.session.chain_id, &place(row), seq);
        if let Some(link) = link {
            self.open_link(link, cx);
        }
    }

    pub(crate) fn suspend_reported(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(account) = self.reports.shown().and_then(accused) else {
            return;
        };
        let name = self.called(account);
        let asking = Asking::Suspend(Someone { account, name });
        self.trust_held()
            .update(cx, |trust, cx| trust.ask(asking, window, cx));
    }

    pub(crate) fn resume_reported(&mut self, cx: &mut Context<Self>) {
        if let Some(account) = self.reports.shown().and_then(accused) {
            self.trust_held()
                .update(cx, |trust, cx| trust.resume(account, cx));
        }
    }

    pub(crate) fn delete_reported(&mut self, cx: &mut Context<Self>) {
        let delete = self.reports.shown().and_then(|row| {
            Some(Op::Delete {
                resource: row.resource.clone(),
                seq: row.seq?,
            })
        });
        if let Some(delete) = delete {
            self.answer_report(delete, words::REPORTED_IS_DELETED, cx);
        }
    }

    pub(crate) fn settle_report(&mut self, cx: &mut Context<Self>) {
        if let Some(number) = self.reports.shown().map(|row| row.number) {
            self.answer_report(Op::SettleReport { number }, words::SETTLED, cx);
        }
    }

    fn answer_report(&mut self, op: Op, done: &'static str, cx: &mut Context<Self>) {
        if self.reports.sending {
            return;
        }
        self.reports.sending = true;
        self.reports.problem = None;
        cx.notify();
        let of = self.reports.picked;
        let ask = (cx.host()).ask::<view::methods::Submit<conversations_contract::Contract>>(op);
        cx.land(ask, move |chat, result, cx| {
            chat.reports.sending = false;
            cx.notify();
            let problem = design::failure(&result);
            if problem.is_none() {
                chat.reports.results.say(done);
            }
            if chat.reports.picked != of {
                return;
            }
            chat.reports.problem = problem;
            if chat.reports.problem.is_none() {
                chat.reports.deleting = false;
            }
        })
        .detach();
    }

    pub(crate) fn called(&self, account: u64) -> String {
        let name = self.names().name(&Principal::Account(account));
        name.map_or_else(|| format!("#{account}"), str::to_owned)
    }
}
