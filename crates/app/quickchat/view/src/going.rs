//! The talk a person has going with an agent. The network keeps which one that is, so every device of
//! theirs opens on the same: they open it to write, even before they have said anything. After a
//! renewal they write in another, and can find the earlier one in their history.
use quickchat_contract::{Op, QuickchatId};
use view::design::Ladder;
use view::prelude::*;
use view::{Div, Ended, Stateful};

use crate::Quickchats;
use crate::circle::Front;

/// The talk going on with an agent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Goes {
    pub(crate) id: QuickchatId,
    pub(crate) agent: u64,
}

#[derive(Default)]
pub(crate) struct Going {
    agent: Option<u64>,
    read: Reread<Option<Goes>>,
    opening: Opening,
    /// The talk whose renewal went out, for good once the network took it.
    renewing: Option<QuickchatId>,
}

/// One request for a place to write, checked against Going even if the receipt was lost.
#[derive(Default)]
enum Opening {
    #[default]
    Idle,
    Sent {
        _pending: Task<()>,
    },
    Checking,
    Stopped(String),
}

impl Going {
    pub(crate) fn with(&self, agent: u64) -> Option<Front> {
        if self.agent != Some(agent) {
            return None;
        }
        match self.read.ready() {
            Some(Some(going)) => Some(Front::Talk(going.id)),
            Some(None) => Some(Front::Question),
            None => self.stopped().map(|_| Front::Question),
        }
    }

    fn stopped(&self) -> Option<String> {
        if let Opening::Stopped(why) = &self.opening {
            return Some(why.clone());
        }
        self.read
            .failed()
            .or(self.read.refused())
            .map(design::sentence)
    }

    pub(crate) fn talk(&self, quickchat: QuickchatId) -> Option<Goes> {
        self.read.ready()?.filter(|going| going.id == quickchat)
    }

    pub(crate) fn is_renewing(&self, quickchat: QuickchatId) -> bool {
        self.renewing == Some(quickchat)
    }
}

impl Quickchats {
    pub(crate) fn follow_going(&mut self, agent: Option<u64>, cx: &mut Context<Self>) {
        if self.going.agent != agent {
            self.going = Going {
                agent,
                ..Going::default()
            };
        }
        let Some((account, agent)) = self.account.zip(agent) else {
            return;
        };
        cx.stand(
            self,
            |view| &mut view.going.read,
            quickchat_contract::ask::Going { account, agent },
            |going| {
                going.map(|row| Goes {
                    id: row.id,
                    agent: row.agent,
                })
            },
            |view, _| {
                let going = &mut view.going;
                match going.read.ready() {
                    Some(Some(_)) => going.opening = Opening::Idle,
                    Some(None) if matches!(going.opening, Opening::Checking) => {
                        going.opening = Opening::Stopped(say!(no_current_quickchat).to_owned());
                    }
                    _ => {}
                }
            },
        );
    }

    pub(crate) fn prepare_to_write(&mut self, agent: u64, cx: &mut Context<Self>) {
        if self.going.with(agent) != Some(Front::Question) {
            return;
        }
        if !matches!(self.going.opening, Opening::Idle) | self.going.stopped().is_some() {
            return;
        }
        if self.nobody().is_some() | self.holds_a_question() | self.in_a_card {
            return;
        }
        let host = cx.host().unfelt();
        let open = async move {
            let op = Op::GoOn { agent };
            let answer = host.ask::<Submit<quickchat_contract::Contract>>(op).await;
            host.ended(quickchat_contract::PROGRAM, answer).await
        };
        let pending = cx.hear(open, |view, ended, cx| {
            let going = &mut view.going;
            going.opening = match design::ended(&ended) {
                Some(why) => Opening::Stopped(why),
                None => Opening::Checking,
            };
            going.read = Reread::default();
            cx.notify();
        });
        self.going.opening = Opening::Sent { _pending: pending };
    }

    pub(crate) fn open_from_history(&mut self, cx: &mut Context<Self>) {
        if self.opened.is_some() | self.in_a_card | self.holds_a_question() {
            return;
        }
        self.to_ask = self.chosen();
        self.try_opening(cx);
    }

    fn try_opening(&mut self, cx: &mut Context<Self>) {
        if self.going.stopped().is_some() {
            self.going = Going::default();
        }
        cx.notify();
    }

    pub(crate) fn follow_the_page(&mut self, cx: &mut Context<Self>) {
        if self.opened.is_some() {
            return self.follow_going(self.shown().map(|shown| shown.agent), cx);
        }
        self.to_ask = self.to_ask.filter(|agent| Some(*agent) == self.chosen());
        self.follow_going(self.to_ask, cx);
        let Some(agent) = self.to_ask else { return };
        if self.holds_a_question() | self.nobody().is_some() {
            self.to_ask = None;
            return;
        }
        match self.going.with(agent) {
            Some(Front::Talk(id)) => {
                let known = self.history.shown(id).unwrap_or_else(|| crate::Shown {
                    id,
                    agent,
                    ..crate::Shown::default()
                });
                self.open_as(Some(id), Some(known), cx);
                self.goes_on = true;
            }
            Some(Front::Question) => self.prepare_to_write(agent, cx),
            None => {}
        }
    }

    pub(crate) fn opening_stopped(&self) -> Option<String> {
        if !self.is_the_circle() & self.to_ask.is_none() {
            return None;
        }
        self.going.stopped()
    }

    pub(crate) fn stopped_opening(
        &self,
        why: String,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let again =
            cx.listener(|view: &mut Quickchats, _: &ClickEvent, _, cx| view.try_opening(cx));
        let open = design::button(
            "quickchat-retry",
            say!(open_quickchat),
            ladder,
            theme,
            again,
        );
        design::alerted(div().id("quickchat-not-open"))
            .flex()
            .flex_wrap()
            .items_center()
            .gap(design::space::SM)
            .child(div().text_color(theme.danger).child(why))
            .child(open.small())
    }

    /// What ends the talk, where it is the one going on with its agent. One that nothing was said in yet
    /// has it too: whether anything was is the conversation's to know, and to end it loses nothing.
    pub(crate) fn renews(
        &self,
        quickchat: QuickchatId,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let talk = self.going.talk(quickchat)?;
        let renew =
            cx.listener(move |view: &mut Quickchats, _: &ClickEvent, _, cx| view.renew(talk, cx));
        let renew = design::button("quickchat-renew", say!(renew), ladder, theme, renew)
            .kind(design::Kind::Quiet)
            .small()
            .busy(self.going.is_renewing(quickchat));
        Some(div().flex_none().child(renew).into_any_element())
    }

    fn renew(&mut self, talk: Goes, cx: &mut Context<Self>) {
        self.going.renewing = Some(talk.id);
        self.circle.left_by_new = Some(talk);
        self.told = None;
        let host = cx.host();
        cx.spawn(async move |this, cx| {
            let op = Op::Renew { quickchat: talk.id };
            let answer = host.ask::<Submit<quickchat_contract::Contract>>(op).await;
            let ended = host.ended(quickchat_contract::PROGRAM, answer).await;
            let _ = this.update(cx, |view, cx| view.renewed(talk, &ended, cx));
        })
        .detach();
        cx.notify();
    }

    /// Whoever renewed asks the same agent next, whichever they asked before they came to that talk.
    fn renewed(&mut self, talk: Goes, ended: &Ended, cx: &mut Context<Self>) {
        if !self.going.is_renewing(talk.id) {
            return;
        }
        if let Some(why) = design::ended(ended) {
            self.going.renewing = None;
            self.circle.left_by_new = None;
            self.told = Some(why);
            self.holds_what_they_wrote = false;
            return cx.notify();
        }
        if self.asks_whom() != Some(talk.agent) {
            self.pick(talk.agent, cx);
        }
        if self.is_the_circle() {
            self.turns_back_from(talk.id, cx);
        } else if self.opened == Some(talk.id) {
            match self.visits.pops(1) {
                true => self.leave(cx),
                false => self.step_under(cx),
            }
        }
    }
}
